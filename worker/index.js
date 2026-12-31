// KTV-RS Worker. Static assets (the Dioxus build in ./dist) are served by Cloudflare before this script runs;
// only `/api/*` reaches it (`run_worker_first` in wrangler.jsonc). Two APIs: the phone remote's room socket, and the
// band backdrop's tip thank-you (a bank email posted by the owner's Apps Script, shown on their /tip screen).
import { MAX_NOTE_REQUEST, ROOM_ID, parse_note, room_of } from './protocol.js';
import { MAX_TIP_REQUEST, parse_bank_email, parse_summary_request, parse_tip_request } from './tip.js';

import { admin_chords, post_sheet } from './chords.js';
import { get_data } from './data.js';
import { admin_requests, post_request } from './requests.js';
import { admin_timings, post_timing } from './timings.js';
import { admin_videos, post_video_report } from './video_reports.js';

export { Room } from './room.js';

const text = (body, status) => new Response(body, { status, headers: { 'content-type': 'text/plain; charset=utf-8' } });
const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });
const ROLES = ['booth', 'phone', 'board', 'sheet'];

/** `POST /api/tip` `{key, id, subject, body}`: from a server (Google Apps Script), so no Origin; the key is the
 *  secret only the backdrop and its owner's script hold. Answers how many screens showed it. */
async function post_tip(request, env) {
    const length = Number(request.headers.get('content-length') ?? 0);
    if (length > MAX_TIP_REQUEST) return text('Too large', 413);
    const msg = parse_tip_request(await request.text());
    if (!msg) return text('Bad request', 400);
    const tip = parse_bank_email(msg.subject, msg.body);
    if (!tip) return json({ shown: 0, reason: 'not a money-received email' }, 422);
    const room = await room_of(msg.key);
    const stub = env.ROOM.get(env.ROOM.idFromName(room));
    const answer = await stub.fetch(new Request(`https://room/api/room/${room}`, {
        method: 'POST',
        body: JSON.stringify({ t: 'tip', id: msg.id, amount: tip.amount, from: tip.from }),
    }));
    return json(await answer.json());
}

/** `POST /api/tip_summary` `{key}`: the band's tip summary (worker/room.js), for the Apps Script's nightly email.
 *  Same rule as `/api/tip`: only the screen key's holder gets it. */
async function post_summary(request, env) {
    if (Number(request.headers.get('content-length') ?? 0) > MAX_TIP_REQUEST) return text('Too large', 413);
    const msg = parse_summary_request(await request.text());
    if (!msg) return text('Bad request', 400);
    const room = await room_of(msg.key);
    return env.ROOM.get(env.ROOM.idFromName(room)).fetch(new Request(`https://room/api/room/${room}`, { method: 'POST', body: '{"t":"summary"}' }));
}

/** `POST /api/tip_note` `{room, name, message, amount}` from the payer's page (public/tipnote.html) on this site:
 *  the screens show the name when a tip of that amount arrives. Anyone with the screen's QR may post, so it is
 *  cleaned, capped and rate-limited (worker/room.js `note`). */
async function post_note(request, env) {
    if (request.headers.get('Origin') !== new URL(request.url).origin) return text('Forbidden', 403);
    if (Number(request.headers.get('content-length') ?? 0) > MAX_NOTE_REQUEST) return text('Too large', 413);
    const note = parse_note(await request.text());
    if (!note) return text('Bad request', 400);
    const stub = env.ROOM.get(env.ROOM.idFromName(note.room));
    const answer = await stub.fetch(new Request(`https://room/api/room/${note.room}`, {
        method: 'POST',
        headers: { 'x-ktv-from': request.headers.get('CF-Connecting-IP') ?? '' },
        body: JSON.stringify({ t: 'note', name: note.name, message: note.message, cents: note.cents, replaces: note.replaces }),
    }));
    return new Response(answer.body, { status: answer.status, headers: { 'content-type': 'application/json' } });
}

const CLAIM_ID = /^[a-z0-9]{6,24}$/;

/** `GET /api/tip_note?room=<room>&claim=<id>`: the payer's page asks whether their name is on the screen yet. */
function get_note_status(url, env) {
    const room = url.searchParams.get('room') ?? '';
    const claim = url.searchParams.get('claim') ?? '';
    if (!ROOM_ID.test(room) || !CLAIM_ID.test(claim)) return text('Bad request', 400);
    return env.ROOM.get(env.ROOM.idFromName(room)).fetch(new Request(`https://room/api/room/${room}?claim=${claim}`));
}

export default {
    /** `GET /api/room/<room>?role=booth|phone|board|sheet` with `Upgrade: websocket`, from a page on this site; `POST /api/tip`. */
    fetch(request, env) {
        const url = new URL(request.url);
        if (url.pathname === '/api/tip') return request.method === 'POST' ? post_tip(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/tip_summary') return request.method === 'POST' ? post_summary(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/tip_note') {
            if (request.method === 'POST') return post_note(request, env);
            return request.method === 'GET' ? get_note_status(url, env) : text('Use POST or GET', 405);
        }
        if (url.pathname === '/api/song_request') return request.method === 'POST' ? post_request(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/admin/requests') return admin_requests(request, env);
        if (url.pathname === '/api/timing_report') return request.method === 'POST' ? post_timing(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/admin/timings') return admin_timings(request, env);
        if (url.pathname === '/api/video_report') return request.method === 'POST' ? post_video_report(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/admin/videos') return admin_videos(request, env);
        if (url.pathname === '/api/chord_sheet') return request.method === 'POST' ? post_sheet(request, env) : text('Use POST', 405);
        if (url.pathname === '/api/admin/chords') return admin_chords(request, env);
        const data = url.pathname.match(/^\/api\/data\/([a-z_.]+)$/)?.[1];
        if (data) return get_data(request, env, data);
        const room = url.pathname.match(/^\/api\/room\/([^/]+)$/)?.[1];
        if (!room || !ROOM_ID.test(room)) return text('Not found', 404);
        if (request.headers.get('Upgrade') !== 'websocket') return text('Expected a WebSocket', 426);
        // Another site's page cannot drive a room from a guest's browser
        if (request.headers.get('Origin') !== url.origin) return text('Forbidden', 403);
        if (!ROLES.includes(url.searchParams.get('role'))) return text('Bad role', 400);
        return env.ROOM.get(env.ROOM.idFromName(room)).fetch(request);
    },
};

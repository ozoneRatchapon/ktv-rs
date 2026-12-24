// KTV-RS Worker. Static assets (the Dioxus build in ./dist) are served by Cloudflare before this script runs;
// only `/api/*` reaches it (`run_worker_first` in wrangler.jsonc). Two APIs: the phone remote's room socket, and the
// band backdrop's tip thank-you (a bank email posted by the owner's Apps Script, shown on their /tip screen).
import { ROOM_ID, room_of } from './protocol.js';
import { MAX_TIP_REQUEST, parse_bank_email, parse_tip_request } from './tip.js';

export { Room } from './room.js';

const text = (body, status) => new Response(body, { status, headers: { 'content-type': 'text/plain; charset=utf-8' } });
const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });
const ROLES = ['booth', 'phone', 'board'];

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

export default {
    /** `GET /api/room/<room>?role=booth|phone|board` with `Upgrade: websocket`, from a page on this site; `POST /api/tip`. */
    fetch(request, env) {
        const url = new URL(request.url);
        if (url.pathname === '/api/tip') return request.method === 'POST' ? post_tip(request, env) : text('Use POST', 405);
        const room = url.pathname.match(/^\/api\/room\/([^/]+)$/)?.[1];
        if (!room || !ROOM_ID.test(room)) return text('Not found', 404);
        if (request.headers.get('Upgrade') !== 'websocket') return text('Expected a WebSocket', 426);
        // Another site's page cannot drive a room from a guest's browser
        if (request.headers.get('Origin') !== url.origin) return text('Forbidden', 403);
        if (!ROLES.includes(url.searchParams.get('role'))) return text('Bad role', 400);
        return env.ROOM.get(env.ROOM.idFromName(room)).fetch(request);
    },
};

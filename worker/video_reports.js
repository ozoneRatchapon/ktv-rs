// "Report video" (plan 008): a booth says a songbook video is a rights problem, broken or the wrong song; the owner
// looks at it on /approve and hides it from every screen, or dismisses the report. No deploy.
//
// R2 objects this Worker owns (deploys never write them):
// - `video_reports.json`: `{pending: [{id, code, title, artist, reasons: {rights?, broken?, wrong?, karaoke?}, at}]}`, one per video
// - `hidden.json`: `{songs: {"<video id>": {code, title, artist}}}`, read by the app and the phone pages
// `karaoke` (plan 009) is a wish, not a problem: the song has only its MV and someone wants to sing it.
// Nothing about the person who reports is kept: only the video, the reason and how often.
import { VIDEO_ID, body_of, clean, is_owner, json, read, update } from './requests.js';

export const MAX_VIDEO_REPORTS = 200;
/** The same names as `Reason` in src/video_report.rs. */
export const REASONS = ['rights', 'broken', 'wrong', 'karaoke'];
/** Only asked for, nothing reported: wishes have their own share of the list, so they never crowd out a problem. */
const only_wished = (report) => Object.keys(report.reasons).every((reason) => reason === 'karaoke');
const CODE = /^\d{1,6}$/;

const REPORTS = ['video_reports.json', () => ({ pending: [] })];
const HIDDEN = ['hidden.json', () => ({ songs: {} })];

/** `{id, code, title, artist, reason}` as stored, or null when a field is missing or unknown. */
export function parse_video_report(msg) {
    const { id, code, reason } = msg ?? {};
    if (typeof id !== 'string' || !VIDEO_ID.test(id) || !REASONS.includes(reason)) return null;
    if (typeof code !== 'string' || !CODE.test(code)) return null;
    return { id, code, title: clean(msg.title), artist: clean(msg.artist), reason };
}

/** `POST /api/video_report` from a page on this site. Reports of one video add up in one entry. */
export async function post_video_report(request, env) {
    if (request.headers.get('Origin') !== new URL(request.url).origin) return json({ error: 'forbidden' }, 403);
    if (!env.DATA) return json({ error: 'not_set_up' }, 503);
    const report = parse_video_report(await body_of(request));
    if (!report) return json({ error: 'bad_request' }, 400);
    const { reason, ...video } = report;
    return update(env.DATA, [REPORTS, HIDDEN], ([reports, hidden]) => {
        const done = json({ state: 'pending' });
        if (Object.hasOwn(hidden.songs, video.id)) return { result: done };
        const known = reports.pending.find((p) => p.id === video.id);
        if (known) known.reasons[reason] = (known.reasons[reason] ?? 0) + 1;
        else if (reports.pending.filter((p) => only_wished(p) === (reason === 'karaoke')).length >= MAX_VIDEO_REPORTS) return { result: json({ error: 'full' }, 429) };
        else reports.pending.push({ ...video, reasons: { [reason]: 1 }, at: Date.now() });
        return { write: [REPORTS[0]], result: done };
    });
}

/** `GET /api/admin/videos`: `{pending, hidden}`; `POST {action: 'hide' | 'dismiss' | 'show', id}`. */
export async function admin_videos(request, env) {
    if (!env.DATA || !env.ADMIN_KEY) return json({ error: 'not_set_up' }, 503);
    if (!(await is_owner(request, env))) return json({ error: 'key' }, 401);
    if (request.method === 'GET') {
        const [{ value: reports }, { value: hidden }] = await Promise.all([read(env.DATA, ...REPORTS), read(env.DATA, ...HIDDEN)]);
        return json({ pending: reports.pending, hidden: Object.entries(hidden.songs).map(([id, song]) => ({ id, ...song })) });
    }
    if (request.method !== 'POST') return json({ error: 'method' }, 405);
    const msg = await body_of(request);
    if (!msg || typeof msg.id !== 'string' || !VIDEO_ID.test(msg.id)) return json({ error: 'bad_request' }, 400);
    switch (msg.action) {
        case 'hide':
            // Hidden is written first: a retry after a half-done save finds the report still waiting
            return update(env.DATA, [HIDDEN, REPORTS], ([hidden, reports]) => {
                const report = reports.pending.find((p) => p.id === msg.id);
                if (!report) return { result: json({ error: 'not_pending' }, 400) };
                hidden.songs[report.id] = { code: report.code, title: report.title, artist: report.artist };
                reports.pending = reports.pending.filter((p) => p !== report);
                return { write: [HIDDEN[0], REPORTS[0]], result: json({ ok: true }) };
            });
        case 'dismiss':
            return update(env.DATA, [REPORTS], ([reports]) => {
                const before = reports.pending.length;
                reports.pending = reports.pending.filter((p) => p.id !== msg.id);
                return { write: reports.pending.length !== before ? [REPORTS[0]] : [], result: json({ ok: true }) };
            });
        case 'show':
            return update(env.DATA, [HIDDEN], ([hidden]) => {
                const had = Object.hasOwn(hidden.songs, msg.id);
                delete hidden.songs[msg.id];
                return { write: had ? [HIDDEN[0]] : [], result: json({ ok: true }) };
            });
        default:
            return json({ error: 'bad_request' }, 400);
    }
}

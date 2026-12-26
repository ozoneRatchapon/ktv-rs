// Vocal timing fixes (plan 007): a booth that nudged a library song's Vocal until it lined up sends the timing; the
// owner checks it on /approve. Approved timings are served to every booth over mv_guides.json, with no deploy.
//
// R2 objects this Worker owns (deploys never write them):
// - `timing_reports.json`: `{pending: [{id, guide, offset_secs, rate, title, artist, at}]}`, one per song
// - `timings.json`: `{"<karaoke video id>": {video_id, offset_secs, rate}}`, the layout of mv_guides.json
// The app never sends audio: only two video ids and two numbers.
import { VIDEO_ID, body_of, clean, is_owner, json, read, update } from './requests.js';

export const MAX_REPORTS = 100;
/** The same bounds the app's Guide Timing Tools keep (src/timing/fit.rs RATE_RANGE), and a sane intro length. */
const RATE = { min: 0.9, max: 1.1 };
const MAX_OFFSET = 600;

const REPORTS = ['timing_reports.json', () => ({ pending: [] })];
const TIMINGS = ['timings.json', () => ({})];

/** A report as stored, or null when a field is missing or out of range. */
export function parse_report(msg) {
    const { id, guide, offset_secs, rate } = msg ?? {};
    if (![id, guide].every((v) => typeof v === 'string' && VIDEO_ID.test(v))) return null;
    if (!Number.isFinite(offset_secs) || Math.abs(offset_secs) > MAX_OFFSET) return null;
    if (!Number.isFinite(rate) || rate < RATE.min || rate > RATE.max) return null;
    const round = (n, step) => Math.round(n * step) / step;
    return { id, guide, offset_secs: round(offset_secs, 100), rate: round(rate, 10000), title: clean(msg.title), artist: clean(msg.artist) };
}

/** `POST /api/timing_report` from a page on this site. A newer report for a song replaces the waiting one. */
export async function post_timing(request, env) {
    if (request.headers.get('Origin') !== new URL(request.url).origin) return json({ error: 'forbidden' }, 403);
    if (!env.DATA) return json({ error: 'not_set_up' }, 503);
    const report = parse_report(await body_of(request));
    if (!report) return json({ error: 'bad_request' }, 400);
    return update(env.DATA, [REPORTS], ([reports]) => {
        const rest = reports.pending.filter((p) => p.id !== report.id);
        if (rest.length >= MAX_REPORTS) return { result: json({ error: 'full' }, 429) };
        reports.pending = [...rest, { ...report, at: Date.now() }];
        return { write: [REPORTS[0]], result: json({ state: 'pending' }) };
    });
}

/** `GET /api/admin/timings`: `{pending, approved}`; `POST {action: 'approve' | 'reject' | 'remove', id}`. */
export async function admin_timings(request, env) {
    if (!env.DATA || !env.ADMIN_KEY) return json({ error: 'not_set_up' }, 503);
    if (!(await is_owner(request, env))) return json({ error: 'key' }, 401);
    if (request.method === 'GET') {
        const [{ value: reports }, { value: timings }] = await Promise.all([read(env.DATA, ...REPORTS), read(env.DATA, ...TIMINGS)]);
        const approved = Object.entries(timings).map(([id, t]) => ({ id, guide: t.video_id, offset_secs: t.offset_secs, rate: t.rate }));
        return json({ pending: reports.pending, approved });
    }
    if (request.method !== 'POST') return json({ error: 'method' }, 405);
    const msg = await body_of(request);
    if (!msg || typeof msg.id !== 'string' || !VIDEO_ID.test(msg.id)) return json({ error: 'bad_request' }, 400);
    switch (msg.action) {
        case 'approve':
            // Timings are written first: a retry after a half-done save finds the report still waiting
            return update(env.DATA, [TIMINGS, REPORTS], ([timings, reports]) => {
                const report = reports.pending.find((p) => p.id === msg.id);
                if (!report) return { result: json({ error: 'not_pending' }, 400) };
                timings[report.id] = { video_id: report.guide, offset_secs: report.offset_secs, rate: report.rate };
                reports.pending = reports.pending.filter((p) => p !== report);
                return { write: [TIMINGS[0], REPORTS[0]], result: json({ ok: true }) };
            });
        case 'reject':
            return update(env.DATA, [REPORTS], ([reports]) => {
                const before = reports.pending.length;
                reports.pending = reports.pending.filter((p) => p.id !== msg.id);
                return { write: reports.pending.length !== before ? [REPORTS[0]] : [], result: json({ ok: true }) };
            });
        case 'remove':
            return update(env.DATA, [TIMINGS], ([timings]) => {
                const had = Object.hasOwn(timings, msg.id);
                delete timings[msg.id];
                return { write: had ? [TIMINGS[0]] : [], result: json({ ok: true }) };
            });
        default:
            return json({ error: 'bad_request' }, 400);
    }
}

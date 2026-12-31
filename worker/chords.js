// Chord sheets (plan 010): a musician writes a song's key, tempo and chords on /chords and sends them; the owner
// approves on /approve (or publishes straight from /chords with the owner key). Approved sheets reach every screen
// with no deploy.
//
// R2 objects this Worker owns (deploys never write them):
// - `chord_reports.json`: `{pending: [{code, ...sheet, title, artist, at}]}`, one per song
// - `chords.json`: `{"<keypad code>": {key, bpm, beats, start_secs, text, title, artist, theme?}}`
// By code, not video id: a song keeps its code when its label uploads the video again.
// Only chord names and section names are taken: a line with any other word is refused, so no lyrics get in.
import { body_of, clean, is_owner, json, read, update } from './requests.js';

export const MAX_REPORTS = 100;
/** The bounds of chordsheet/src/sheet.rs and src/chords/sheets.rs. */
const MAX_TEXT = 4000;
const BPM = { min: 40, max: 240 };
const BEATS = [3, 4, 6];
const MAX_START = 600;
/** A sheet of MAX_TEXT characters with Thai section names, and the song's names. */
const MAX_BODY = 16384;
/** Songbook codes; 90001 and up are songs added on one device. */
const CODE = /^[1-8]\d{4}$/;
/** src/chords/theme.rs */
const THEMES = ['crush', 'love', 'longing', 'unrequited', 'heartbreak', 'comfort', 'fun'];
const KEY = /^[A-G][#b]?m?$/;
const SECTION = /^\[[^[\]]{0,24}\]\s*(?:[x×]?\s*\d{1,2})?$/iu;
const WORD = /^(?:%|\.|-|N\.C\.|NC|[A-G][#b♯♭]?(?:maj|min|m|M|sus|add|dim|aug|b5|[°+\d])*(?:\/[A-G][#b♯♭]?)?)$/i;

const REPORTS = ['chord_reports.json', () => ({ pending: [] })];
const CHORDS = ['chords.json', () => ({})];

/** Every line is a `[Section]` or chords and bar signs only. */
export function is_sheet_text(text) {
    if (typeof text !== 'string' || text.length > MAX_TEXT) return false;
    return text.split('\n').map((line) => line.trim()).filter(Boolean)
        .every((line) => SECTION.test(line) || line.split(/[\s|]+/).filter(Boolean).every((word) => word.length <= 12 && WORD.test(word)));
}

/** A sheet as stored (with its `code`), or null when a field is out of range or it says nothing at all. */
export function parse_sheet(msg) {
    const { code, key = null, bpm = null, beats = 4, start_secs = null, text = '', theme } = msg ?? {};
    if (typeof code !== 'string' || !CODE.test(code)) return null;
    if (key !== null && !(typeof key === 'string' && KEY.test(key))) return null;
    if (bpm !== null && !(Number.isFinite(bpm) && bpm >= BPM.min && bpm <= BPM.max)) return null;
    if (!BEATS.includes(beats)) return null;
    if (start_secs !== null && !(Number.isFinite(start_secs) && start_secs >= 0 && start_secs <= MAX_START)) return null;
    if (theme !== undefined && theme !== null && !THEMES.includes(theme)) return null;
    if (!is_sheet_text(text)) return null;
    if (key === null && bpm === null && !text.trim()) return null;
    const round = (n, step) => (n === null ? null : Math.round(n * step) / step);
    return { code, key, bpm: round(bpm, 10), beats, start_secs: round(start_secs, 100), text: text.trim(), title: clean(msg.title), artist: clean(msg.artist), ...(theme === undefined ? {} : { theme }) };
}

/** `sheet` over the one there: a page from before themes says nothing about one, so it stays. */
const over = (before, sheet) => (before?.theme && sheet.theme === undefined ? { ...sheet, theme: before.theme } : sheet);

/** `POST /api/chord_sheet` from a page on this site: waits for the owner (`pending`). A newer one for a song replaces
 *  the waiting one. */
export async function post_sheet(request, env) {
    if (request.headers.get('Origin') !== new URL(request.url).origin) return json({ error: 'forbidden' }, 403);
    if (!env.DATA) return json({ error: 'not_set_up' }, 503);
    const sheet = parse_sheet(await body_of(request, MAX_BODY));
    if (!sheet) return json({ error: 'bad_request' }, 400);
    return update(env.DATA, [REPORTS], ([reports]) => {
        const rest = reports.pending.filter((p) => p.code !== sheet.code);
        if (rest.length >= MAX_REPORTS) return { result: json({ error: 'full' }, 429) };
        reports.pending = [...rest, { ...sheet, at: Date.now() }];
        return { write: [REPORTS[0]], result: json({ state: 'pending' }) };
    });
}

/** `GET /api/admin/chords`: `{pending, approved}`; `POST {action: 'approve' | 'reject' | 'remove', code}`, or
 *  `{action: 'publish', ...sheet}` for the owner's own sheet. */
export async function admin_chords(request, env) {
    if (!env.DATA || !env.ADMIN_KEY) return json({ error: 'not_set_up' }, 503);
    if (!(await is_owner(request, env))) return json({ error: 'key' }, 401);
    if (request.method === 'GET') {
        const [{ value: reports }, { value: chords }] = await Promise.all([read(env.DATA, ...REPORTS), read(env.DATA, ...CHORDS)]);
        return json({ pending: reports.pending, approved: Object.entries(chords).map(([code, sheet]) => ({ code, ...sheet })) });
    }
    if (request.method !== 'POST') return json({ error: 'method' }, 405);
    const msg = await body_of(request, MAX_BODY);
    if (!msg || typeof msg.code !== 'string' || !CODE.test(msg.code)) return json({ error: 'bad_request' }, 400);
    switch (msg.action) {
        case 'publish': {
            const parsed = parse_sheet(msg);
            if (!parsed) return json({ error: 'bad_request' }, 400);
            const { code, ...sheet } = parsed;
            return update(env.DATA, [CHORDS], ([chords]) => {
                chords[code] = over(chords[code], sheet);
                return { write: [CHORDS[0]], result: json({ state: 'published' }) };
            });
        }
        case 'approve':
            // Chords are written first: a retry after a half-done save finds the report still waiting
            return update(env.DATA, [CHORDS, REPORTS], ([chords, reports]) => {
                const report = reports.pending.find((p) => p.code === msg.code);
                if (!report) return { result: json({ error: 'not_pending' }, 400) };
                const { code, at: _, ...sheet } = report;
                chords[code] = over(chords[code], sheet);
                reports.pending = reports.pending.filter((p) => p !== report);
                return { write: [CHORDS[0], REPORTS[0]], result: json({ ok: true }) };
            });
        case 'reject':
            return update(env.DATA, [REPORTS], ([reports]) => {
                const before = reports.pending.length;
                reports.pending = reports.pending.filter((p) => p.code !== msg.code);
                return { write: reports.pending.length !== before ? [REPORTS[0]] : [], result: json({ ok: true }) };
            });
        case 'remove':
            return update(env.DATA, [CHORDS], ([chords]) => {
                const had = Object.hasOwn(chords, msg.code);
                delete chords[msg.code];
                return { write: had ? [CHORDS[0]] : [], result: json({ ok: true }) };
            });
        default:
            return json({ error: 'bad_request' }, 400);
    }
}

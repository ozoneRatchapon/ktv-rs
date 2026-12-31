// Songbook data served from R2 (bucket `ktv-data`, binding DATA), so a song added goes live in about a minute
// without an app deploy (plan 006 D1). The app asks here first and falls back to the copy bundled in its build, so a
// missing or unreadable object never empties the songbook. Written by tools/publish_data.sh and by every deploy.

/** The objects the app may read: name → content type. Anything else is not found. */
export const DATA_FILES = {
    'library.json': 'application/json',
    'mv_guides.json': 'application/json',
    'mv_songs.json': 'application/json',
    'popularity.json': 'application/json',
    'songs.txt': 'text/plain; charset=utf-8',
    // Songs the owner approved from requests (worker/requests.js): written by the Worker, never by a deploy
    'extras.json': 'application/json',
    // Vocal timings the owner approved (worker/timings.js): written by the Worker, never by a deploy
    'timings.json': 'application/json',
    // Songs the owner took off every screen (worker/video_reports.js): written by the Worker, never by a deploy
    'hidden.json': 'application/json',
    // Chord sheets the owner approved (worker/chords.js): written by the Worker, never by a deploy
    'chords.json': 'application/json',
};
/** Browsers recheck after a minute (a 304 when nothing changed), and may show the old copy meanwhile. */
export const DATA_CACHE = 'public, max-age=60, stale-while-revalidate=600';
/** The approved requests are small and the owner expects a reload to show one at once: recheck every time. */
export const FRESH_CACHE = 'no-cache';
const FRESH = new Set(['extras.json', 'timings.json', 'hidden.json', 'chords.json']);

/** `GET /api/data/<name>` from R2: 200 with an ETag, 304 when the browser's copy is current, 404 otherwise. */
export async function get_data(request, env, name) {
    const type = DATA_FILES[name];
    if (!type || !env.DATA) return new Response('Not found', { status: 404 });
    if (request.method !== 'GET' && request.method !== 'HEAD') return new Response('Use GET', { status: 405 });
    const object = await env.DATA.get(name, { onlyIf: request.headers });
    if (!object) return new Response('Not found', { status: 404 });
    const headers = { 'content-type': type, 'cache-control': FRESH.has(name) ? FRESH_CACHE : DATA_CACHE, etag: object.httpEtag };
    // `onlyIf` matched the browser's ETag: R2 sent no body
    if (!('body' in object) || object.body === null) return new Response(null, { status: 304, headers });
    return new Response(request.method === 'HEAD' ? null : object.body, { headers });
}

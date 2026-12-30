// Song requests (plan 006 D4): a singer sends a YouTube link from the booth's "Not in the songbook?" box; the owner
// approves it on /approve (phone-sized, key-protected) and it joins the songbook at once, with no deploy.
//
// R2 holds two objects this Worker owns (deploys never write them):
// - `requests.json`: `{pending: [{id, title, channel, at}]}`, links waiting for the owner (at most MAX_PENDING)
// - `extras.json`: the approved songs, in the library's own format (`{channels: [...]}`), read by the app next to
//   library.json (worker/data.js serves it). Codes come from EXTRA_CODES. A song that later joins library.json (a
//   harvest pick) is dropped from extras by the app, so it never shows twice.
// Writes are read-modify-write with the object's ETag as a precondition, retried, so two at once never lose one.

export const MAX_PENDING = 100;
export const EXTRA_CODES = { first: 85001, last: 89999 };
export const EXTRA_CHANNELS = { official: 'Requested', unofficial: 'Requested (unofficial)' };
const MAX_REQUEST = 2048;
const MAX_TEXT = 120;
export const VIDEO_ID = /^[A-Za-z0-9_-]{11}$/;
const JSON_HEADERS = { 'content-type': 'application/json' };

export const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: JSON_HEADERS });

/** The video id in a YouTube link (watch, youtu.be, shorts, embed, live, music) or a bare id; null otherwise. */
export function video_id_of(text) {
    if (typeof text !== 'string') return null;
    const input = text.trim();
    if (VIDEO_ID.test(input)) return input;
    let url;
    try {
        url = new URL(input);
    } catch {
        return null;
    }
    const host = url.hostname.replace(/^(www|m|music)\./, '');
    let id = null;
    if (host === 'youtu.be') id = url.pathname.slice(1).split('/')[0];
    else if (host === 'youtube.com' || host === 'youtube-nocookie.com') {
        id = url.searchParams.get('v') ?? url.pathname.match(/^\/(?:shorts|embed|live)\/([^/]+)/)?.[1] ?? null;
    }
    return id && VIDEO_ID.test(id) ? id : null;
}

/** Plain text for a title or artist: no control characters, single spaces, capped. */
export function clean(text) {
    return String(text ?? '').replace(/[\p{Cc}\p{Cf}]/gu, ' ').replace(/\s+/g, ' ').trim().slice(0, MAX_TEXT);
}

/** A first guess at title and artist from a karaoke upload's title ("ชื่อ - ศิลปิน คาราโอเกะ"): the owner edits it. */
export function guess_names(video_title) {
    const text = clean(video_title)
        .replace(/[[(【「]\s*[^\])】」]*(karaoke|คาราโอเกะ|official|lyrics?|เนื้อเพลง|mv)[^\])】」]*[\])】」]/giu, ' ')
        .replace(/\s*\|.*$/, '')
        .replace(/\s+(karaoke|คาราโอเกะ)\s*$/i, '')
        .replace(/\s+/g, ' ')
        .trim();
    const [title, ...rest] = text.split(/\s+-\s+/);
    return { title: clean(title), artist: clean(rest.join(' - ')) };
}

/** The next free code for an approved song, or null when the range is full. */
export function next_code(extras) {
    const taken = new Set(extras.channels.flatMap((c) => c.songs.map((row) => row[1])));
    for (let code = EXTRA_CODES.first; code <= EXTRA_CODES.last; code += 1) if (!taken.has(code)) return code;
    return null;
}

export const empty_extras = () => ({
    channels: [
        { name: EXTRA_CHANNELS.official, intro_skip_secs: 0, songs: [] },
        { name: EXTRA_CHANNELS.unofficial, intro_skip_secs: 0, unofficial: true, songs: [] },
    ],
});

/** Every approved song's video id. */
const extra_ids = (extras) => new Set(extras.channels.flatMap((c) => c.songs.map((row) => row[0])));

/** Approve `pending` entry `id` with the owner's names into `extras` (mutated): the new row, or an error code. */
export function approve(requests, extras, { id, title, artist, unofficial }, duration_secs = 0) {
    const i = requests.pending.findIndex((p) => p.id === id);
    if (i < 0) return { error: 'not_pending' };
    const name = clean(title);
    if (!name) return { error: 'no_title' };
    if (extra_ids(extras).has(id)) {
        requests.pending.splice(i, 1);
        return { error: 'already' };
    }
    const code = next_code(extras);
    if (code === null) return { error: 'full' };
    const channel = extras.channels.find((c) => c.name === (unofficial ? EXTRA_CHANNELS.unofficial : EXTRA_CHANNELS.official));
    const row = [id, code, duration_secs, name, clean(artist), ''];
    channel.songs.push(row);
    requests.pending.splice(i, 1);
    return { row };
}

/** Take an approved song out again (`id`), e.g. a mistake: true when it was there. */
export function remove_extra(extras, id) {
    let removed = false;
    for (const channel of extras.channels) {
        const before = channel.songs.length;
        channel.songs = channel.songs.filter((row) => row[0] !== id);
        removed ||= channel.songs.length !== before;
    }
    return removed;
}

/** Read an R2 JSON object: `{value, etag}` (`make()` and no etag when absent or unreadable). */
export async function read(bucket, name, make) {
    const object = await bucket.get(name);
    if (!object) return { value: make(), etag: null };
    try {
        return { value: await object.json(), etag: object.etag };
    } catch {
        return { value: make(), etag: object.etag };
    }
}

/** Change R2 objects together: `change(values)` mutates them and answers `{result, write}` (`write`: the names
 *  to save, in order, or none). Each is saved only if no one else wrote it in between (ETag precondition), else
 *  everything is read again and retried; order the writes so a retry after a half-done one still ends right. */
export async function update(bucket, files, change) {
    for (let attempt = 0; attempt < 4; attempt += 1) {
        const docs = await Promise.all(files.map(([name, make]) => read(bucket, name, make)));
        const answer = change(docs.map((d) => d.value));
        if (!answer.write?.length) return answer.result;
        let clash = false;
        for (const name of answer.write) {
            const i = files.findIndex(([n]) => n === name);
            const options = { httpMetadata: { contentType: 'application/json' }, ...(docs[i].etag ? { onlyIf: { etagMatches: docs[i].etag } } : {}) };
            const put = await bucket.put(name, JSON.stringify(docs[i].value), options);
            if (put === null) {
                clash = true;
                break;
            }
        }
        if (!clash) return answer.result;
    }
    return json({ error: 'busy' }, 503);
}

const REQUESTS = ['requests.json', () => ({ pending: [] })];
const EXTRAS = ['extras.json', empty_extras];

/** YouTube's oEmbed for the video: `{title, channel}` when it is public and may be embedded, else null. */
async function oembed(id) {
    const url = `https://www.youtube.com/oembed?format=json&url=${encodeURIComponent(`https://www.youtube.com/watch?v=${id}`)}`;
    const response = await fetch(url).catch(() => null);
    if (!response?.ok) return null;
    const data = await response.json().catch(() => null);
    return data ? { title: clean(data.title), channel: clean(data.author_name) } : null;
}

/** The request's JSON object, or null when it is not one or longer than `max`. */
export async function body_of(request, max = MAX_REQUEST) {
    if (Number(request.headers.get('content-length') ?? 0) > max) return null;
    const text = await request.text();
    if (text.length > max) return null;
    try {
        const value = JSON.parse(text);
        return value && typeof value === 'object' && !Array.isArray(value) ? value : null;
    } catch {
        return null;
    }
}

/** `POST /api/song_request {url}` from a page on this site: `{state: 'pending' | 'approved', title}`. */
export async function post_request(request, env) {
    if (request.headers.get('Origin') !== new URL(request.url).origin) return json({ error: 'forbidden' }, 403);
    if (!env.DATA) return json({ error: 'not_set_up' }, 503);
    const id = video_id_of((await body_of(request))?.url);
    if (!id) return json({ error: 'bad_link' }, 400);
    const video = await oembed(id);
    if (!video) return json({ error: 'not_embeddable' }, 422);
    return update(env.DATA, [REQUESTS, EXTRAS], ([requests, extras]) => {
        if (extra_ids(extras).has(id)) return { result: json({ state: 'approved', title: video.title }) };
        if (requests.pending.some((p) => p.id === id)) return { result: json({ state: 'pending', title: video.title }) };
        if (requests.pending.length >= MAX_PENDING) return { result: json({ error: 'full' }, 429) };
        requests.pending.push({ id, title: video.title, channel: video.channel, at: Date.now() });
        return { write: [REQUESTS[0]], result: json({ state: 'pending', title: video.title }) };
    });
}

/** The owner's key (`Authorization: Bearer <ADMIN_KEY>`), compared in constant time. */
export async function is_owner(request, env) {
    const given = (request.headers.get('authorization') ?? '').replace(/^Bearer\s+/i, '');
    if (!env.ADMIN_KEY || !given) return false;
    const digest = async (text) => new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)));
    const [a, b] = await Promise.all([digest(given), digest(env.ADMIN_KEY)]);
    return crypto.subtle.timingSafeEqual ? crypto.subtle.timingSafeEqual(a, b) : a.every((x, i) => x === b[i]);
}

/** `GET /api/admin/requests`: `{pending, approved}`; `POST {action: 'approve' | 'reject' | 'remove', id, ...}`. */
export async function admin_requests(request, env) {
    if (!env.DATA || !env.ADMIN_KEY) return json({ error: 'not_set_up' }, 503);
    if (!(await is_owner(request, env))) return json({ error: 'key' }, 401);
    if (request.method === 'GET') {
        const [{ value: requests }, { value: extras }] = await Promise.all([read(env.DATA, ...REQUESTS), read(env.DATA, ...EXTRAS)]);
        const pending = requests.pending.map((p) => ({ ...p, guess: guess_names(p.title) }));
        const approved = extras.channels.flatMap((c) => c.songs.map(([id, code, , title, artist]) => ({ id, code, title, artist, unofficial: !!c.unofficial })));
        return json({ pending, approved });
    }
    if (request.method !== 'POST') return json({ error: 'method' }, 405);
    const msg = await body_of(request);
    if (!msg || typeof msg.id !== 'string' || !VIDEO_ID.test(msg.id)) return json({ error: 'bad_request' }, 400);
    switch (msg.action) {
        case 'approve':
            return update(env.DATA, [REQUESTS, EXTRAS], ([requests, extras]) => {
                const done = approve(requests, extras, { id: msg.id, title: msg.title, artist: msg.artist, unofficial: msg.unofficial !== false });
                // A retry after the extras were saved but not the queue finds it approved: drop it from the queue
                if (done.error === 'already') return { write: [REQUESTS[0]], result: json({ error: 'already' }, 409) };
                if (done.error) return { result: json({ error: done.error }, done.error === 'full' ? 507 : 400) };
                return { write: [EXTRAS[0], REQUESTS[0]], result: json({ code: done.row[1] }) };
            });
        case 'reject':
            return update(env.DATA, [REQUESTS], ([requests]) => {
                const before = requests.pending.length;
                requests.pending = requests.pending.filter((p) => p.id !== msg.id);
                return { write: requests.pending.length !== before ? [REQUESTS[0]] : [], result: json({ ok: true }) };
            });
        case 'remove':
            return update(env.DATA, [EXTRAS], ([extras]) => ({ write: remove_extra(extras, msg.id) ? [EXTRAS[0]] : [], result: json({ ok: true }) }));
        default:
            return json({ error: 'bad_request' }, 400);
    }
}

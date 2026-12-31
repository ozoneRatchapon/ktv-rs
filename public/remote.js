// Phone remote (roadmap Phase 3): a guest scans the booth's QR, sees what is on and next, and queues songs; skip /
// pause / replay work only if the host allows them. Talks to the room's Durable Object (worker/room.js) over a
// WebSocket; the room id rides in the `#r=` fragment. Plain script (no wasm) so it loads fast on a phone.
'use strict';

const { attach_search } = typeof module !== 'undefined' ? require('./song_search.js') : KtvSongSearch;

const ROOM_ID = /^[A-Za-z0-9_-]{22}$/;
const SONG_CODE = /^[0-9]{5}$/;
/** worker/protocol.js `CLOSE`: codes after which reconnecting cannot help. */
const CLOSED_FOR_GOOD = { 4004: 'The booth made a new code. Scan the QR on the booth again.' };
const MIN_BACKOFF_MS = 1000;
const MAX_BACKOFF_MS = 30000;

const STORE = 'ktv.phone.v1';
/** `MAX_SINGER_NAME` in worker/protocol.js. */
const MAX_NAME = 24;
const MAX_FAVOURITES = 200;
/** `CHEER_REFILL_MS` and `MAX_CHEERS` in worker/protocol.js. */
const CHEER_EVERY_MS = 1000;
const MAX_CHEERS = 10;
const PHONE_SECRET = /^[A-Za-z0-9_-]{22}$/;

const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

/** What stands for this phone in the room, or '' where the browser cannot compute it (a plain http page). Must match
 *  `owner_tag` in worker/protocol.js. */
async function owner_tag(room, me) {
    if (!globalThis.crypto?.subtle) return '';
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${room}:${me}`));
    return base64url(new Uint8Array(digest)).slice(0, 16);
}

/** What this phone remembers: `{ me, name, favourites }`; anything unreadable starts over. */
function read_phone(text) {
    let saved = null;
    try {
        saved = JSON.parse(text);
    } catch { /* starts over */ }
    const is_song = (s) => SONG_CODE.test(s?.code ?? '') && typeof s.title === 'string';
    return {
        me: PHONE_SECRET.test(saved?.me ?? '') ? saved.me : base64url(crypto.getRandomValues(new Uint8Array(16))),
        name: typeof saved?.name === 'string' ? saved.name.slice(0, MAX_NAME) : '',
        favourites: (Array.isArray(saved?.favourites) ? saved.favourites : []).filter(is_song)
            .map(({ code, title, artist }) => ({ code, title, artist: String(artist ?? '') })).slice(0, MAX_FAVOURITES),
    };
}

/** This phone's waiting songs in a state message, in the order they go on. */
function my_songs(state, tag) {
    const list = Array.isArray(state?.owned) ? state.owned : [];
    return tag ? list.filter((s) => s?.owner === tag && Number.isInteger(s.id) && typeof s.title === 'string') : [];
}

/** How long until a waiting song: "You are next" or how many go before it. */
function place_text(ahead) {
    if (ahead === 0) return 'You are next';
    return ahead === 1 ? '1 song before yours' : `${ahead} songs before yours`;
}

/** The room from `#r=<room>`, or null. */
function parse_room(hash) {
    const room = new URLSearchParams(hash.replace(/^#/, '')).get('r');
    return ROOM_ID.test(room ?? '') ? room : null;
}

/** `wss://host/api/room/<room>?role=phone` (`ws://` on a local http page). */
function socket_url(location, room) {
    const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
    return `${scheme}://${location.host}/api/room/${room}?role=phone`;
}

/** Taps gathered into messages: `tap(kind)` sends the first at once and the rest once per `CHEER_EVERY_MS`. */
function cheer_sender(send, later = setTimeout) {
    let waiting = {};
    let resting = false;
    const flush = () => {
        resting = Object.keys(waiting).length > 0;
        if (!resting) return;
        send({ t: 'cheer', ...waiting });
        waiting = {};
        later(flush, CHEER_EVERY_MS);
    };
    return (kind) => {
        waiting[kind] = Math.min((waiting[kind] ?? 0) + 1, MAX_CHEERS);
        if (!resting) flush();
    };
}

/** Next reconnect wait: doubles up to the cap. */
function next_backoff(ms) {
    return Math.min(ms * 2, MAX_BACKOFF_MS);
}

/** What the page shows for a server message: `{ state, online }`, `{ online }` or `{ reply }`; null if unknown. */
function read_message(text) {
    let msg;
    try {
        msg = JSON.parse(text);
    } catch {
        return null;
    }
    switch (msg?.t) {
        case 'state':
            return { state: msg.state ?? null, online: msg.online === true };
        case 'online':
            return { online: msg.online === true };
        case 'reply':
            return { reply: { ok: msg.ok === true, text: String(msg.text ?? '') } };
        default:
            return null;
    }
}

/** The booth's saved medleys in a state message (titles and part counts), keeping only well-formed entries. */
function state_medleys(state) {
    const list = Array.isArray(state?.medleys) ? state.medleys : [];
    return list.filter((m) => typeof m?.title === 'string' && m.title !== '' && Number.isInteger(m.parts));
}

function main() {
    const room = parse_room(location.hash);
    const $ = (id) => document.getElementById(id);
    if (!room) {
        $('error').hidden = false;
        return;
    }
    $('app').hidden = false;
    const code = $('code');
    const queue = $('queue');
    const status = $('status');
    const reply = $('reply');
    let ws = null;
    let online = false;
    let playback = false;
    let backoff = MIN_BACKOFF_MS;
    let retry = null;
    let closed_for_good = false;
    const load = () => {
        try {
            return localStorage.getItem(STORE);
        } catch {
            return null;
        }
    };
    let mine = read_phone(load());
    let tag = '';
    let state = null;
    let chosen = null; // the song picked from the search or the favourites
    let swapping = null; // { id, title }: the next pick takes this waiting song's place

    const save = () => {
        try {
            localStorage.setItem(STORE, JSON.stringify(mine));
        } catch { /* private browsing: remembered until the page closes */ }
    };
    const element = (tag_name, props, ...children) => {
        const node = Object.assign(document.createElement(tag_name), props);
        node.append(...children);
        return node;
    };
    const is_favourite = (code_) => mine.favourites.some((s) => s.code === code_);
    const pick = (song) => {
        chosen = song;
        code.value = song.code;
        render();
        queue.focus();
    };
    const stop_swapping = () => {
        swapping = null;
        render();
    };
    const render_mine = () => {
        const songs = my_songs(state, tag);
        // It went on stage, or the host removed it, while its replacement was being chosen
        if (swapping && !songs.some((s) => s.id === swapping.id)) swapping = null;
        const on_stage = tag !== '' && state?.now?.owner === tag;
        $('mine').replaceChildren(
            ...(on_stage ? [element('li', { lang: 'th' }, element('span', { className: 'title', textContent: state.now.title }), element('span', { className: 'place', textContent: '🎤 You are on now' }))] : []),
            ...songs.map((song) => {
                const change = element('button', { type: 'button', textContent: 'Change', hidden: song.medley === true });
                change.setAttribute('aria-label', `Change ${song.title}`);
                change.addEventListener('click', () => {
                    swapping = { id: song.id, title: song.title };
                    render();
                    $('song_search').focus();
                });
                const remove = element('button', { type: 'button', textContent: 'Remove' });
                remove.setAttribute('aria-label', `Remove ${song.title}`);
                remove.addEventListener('click', () => send({ t: 'remove', id: song.id, me: mine.me }));
                return element('li', { lang: 'th' }, element('span', { className: 'title', textContent: song.title }),
                    element('span', { className: 'place', textContent: place_text(song.ahead) }), change, remove);
            }));
        $('mine_section').hidden = !on_stage && songs.length === 0;
    };
    const render_favourites = () => {
        $('favourites').replaceChildren(...mine.favourites.map((song) => {
            const use = element('button', { type: 'button', className: 'title' }, element('span', { className: 'code', textContent: song.code }), song.title,
                element('span', { className: 'artist', textContent: song.artist }));
            use.addEventListener('click', () => pick(song));
            const drop = element('button', { type: 'button', textContent: '★' });
            drop.setAttribute('aria-label', `Remove ${song.title} from favourites`);
            drop.addEventListener('click', () => toggle_favourite(song));
            return element('li', { lang: 'th' }, use, drop);
        }));
        $('favourites_section').hidden = mine.favourites.length === 0;
        $('forget').hidden = mine.favourites.length === 0 && mine.name === '';
    };
    const toggle_favourite = (song) => {
        const { code: song_code, title, artist } = song;
        mine.favourites = is_favourite(song_code)
            ? mine.favourites.filter((s) => s.code !== song_code)
            : [{ code: song_code, title, artist }, ...mine.favourites].slice(0, MAX_FAVOURITES);
        save();
        render_favourites();
        render();
    };

    const song_line = (song) => {
        const item = document.createElement('li');
        const code_span = Object.assign(document.createElement('span'), { className: 'code', textContent: song.code });
        const artist_span = Object.assign(document.createElement('span'), { className: 'artist', textContent: song.artist });
        item.lang = 'th';
        item.append(code_span, song.title, artist_span);
        if (song.requester === '★ TIP' || song.requester === '📱 Phone') {
            item.append(Object.assign(document.createElement('span'), { className: 'tag', textContent: song.requester }));
        }
        if (song.singer) item.append(element('span', { className: 'singer', textContent: ` 🎤 ${song.singer}` }));
        return item;
    };
    const medley_line = (medley) => {
        const item = document.createElement('li');
        const title = Object.assign(document.createElement('span'), { className: 'title', textContent: medley.title });
        title.append(Object.assign(document.createElement('span'), { className: 'artist', textContent: ` · ${medley.parts} parts` }));
        const button = Object.assign(document.createElement('button'), { type: 'button', textContent: 'Queue' });
        button.setAttribute('aria-label', `Queue the medley ${medley.title}`);
        button.addEventListener('click', () => send({ t: 'queue_medley', title: medley.title, ...asked_by() }));
        item.lang = 'th';
        item.append(title, button);
        return item;
    };
    const asked_by = () => ({ me: mine.me, ...(mine.name ? { name: mine.name } : {}) });
    const render_state = (latest) => {
        state = latest;
        $('room').textContent = state?.room ?? '';
        const now = state?.now;
        $('now_title').textContent = now ? now.title : 'Nothing on stage';
        $('now_artist').textContent = now ? now.artist : '';
        $('now_singer').textContent = now?.singer ? `🎤 ${now.singer}` : '';
        const next = state?.next ?? [];
        $('next').replaceChildren(...next.map(song_line));
        const more = (state?.waiting ?? 0) - next.length;
        $('more').textContent = more > 0 ? `+${more} more waiting` : next.length ? '' : 'The queue is empty';
        playback = state?.playback === true;
        $('volume').textContent = Number.isInteger(state?.volume) ? `Vol ${state.volume}` : '';
        const medleys = state_medleys(state);
        $('medleys').replaceChildren(...medleys.map(medley_line));
        $('medleys_section').hidden = medleys.length === 0;
    };
    // This phone's taps for the song on stage
    let cheered = { song: '', taps: {} };
    const render_cheers = () => {
        const song = state?.now ? `${state.now.code} ${state.now.singer ?? ''}` : '';
        if (cheered.song !== song) cheered = { song, taps: {} };
        $('cheers').hidden = !(state?.cheers === true && song);
        for (const button of $('cheers').querySelectorAll('button')) {
            button.disabled = !online;
            button.querySelector('span').textContent = cheered.taps[button.dataset.cheer] ?? '';
        }
    };
    const render = () => {
        const open = ws?.readyState === WebSocket.OPEN;
        status.textContent = closed_for_good || (online ? 'Connected to the booth' : open ? 'The booth is offline' : 'Connecting…');
        status.dataset.online = String(online);
        $('controls').hidden = !(online && playback);
        const ready = online && SONG_CODE.test(code.value);
        queue.disabled = !ready;
        render_mine();
        render_cheers();
        queue.textContent = swapping ? 'Sing this instead' : 'Add to the queue';
        $('swapping').hidden = !swapping;
        $('swapping_text').textContent = swapping ? `Instead of ${swapping.title}` : '';
        $('star').hidden = !chosen;
        if (chosen) $('star').textContent = is_favourite(chosen.code) ? '★ In your favourites' : '☆ Keep in favourites';
        for (const button of $('mine').querySelectorAll('button')) button.disabled = !online;
        for (const button of $('medleys').querySelectorAll('button')) button.disabled = !online;
    };
    const show_reply = ({ ok, text }) => {
        reply.textContent = text;
        reply.dataset.ok = String(ok);
    };
    const send = (msg) => {
        if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
    };

    const connect = () => {
        clearTimeout(retry);
        if (closed_for_good || document.hidden) return;
        const socket = new WebSocket(socket_url(location, room));
        ws = socket;
        socket.addEventListener('open', () => {
            backoff = MIN_BACKOFF_MS;
            render();
        });
        socket.addEventListener('message', (event) => {
            const msg = read_message(event.data);
            if (!msg) return;
            if ('state' in msg) render_state(msg.state);
            if ('online' in msg) online = msg.online;
            if (msg.reply) show_reply(msg.reply);
            render();
        });
        socket.addEventListener('close', (event) => {
            if (ws !== socket) return;
            ws = null;
            online = false;
            closed_for_good = CLOSED_FOR_GOOD[event.code] ?? false;
            render();
            if (!closed_for_good && !document.hidden) {
                retry = setTimeout(connect, backoff);
                backoff = next_backoff(backoff);
            }
        });
        render();
    };
    // A phone in a pocket holds no connection: close when hidden, reconnect when shown again
    document.addEventListener('visibilitychange', () => {
        if (document.hidden) {
            const socket = ws;
            ws = null;
            socket?.close(1000);
        } else if (!ws) {
            backoff = MIN_BACKOFF_MS;
            connect();
        }
    });

    code.addEventListener('input', () => {
        code.value = code.value.replace(/\D/g, '').slice(0, 5);
        if (chosen?.code !== code.value) chosen = null;
        render();
    });
    $('form').addEventListener('submit', (e) => {
        e.preventDefault();
        if (!SONG_CODE.test(code.value)) return;
        send(swapping ? { t: 'swap', id: swapping.id, code: code.value, me: mine.me } : { t: 'queue', code: code.value, ...asked_by() });
        swapping = null;
        chosen = null;
        code.value = '';
        $('song_search').value = '';
        render();
    });
    for (const button of document.querySelectorAll('#controls button')) {
        button.addEventListener('click', () => send({ t: button.dataset.cmd }));
    }
    const cheer = cheer_sender((msg) => send(msg));
    for (const button of $('cheers').querySelectorAll('button')) {
        button.addEventListener('click', () => {
            const { taps } = cheered;
            taps[button.dataset.cheer] = (taps[button.dataset.cheer] ?? 0) + 1;
            cheer(button.dataset.cheer);
            render_cheers();
        });
    }
    attach_search($('song_search'), $('results'), pick, $('hits'));
    $('singer').value = mine.name;
    $('singer').addEventListener('input', () => {
        mine.name = [...$('singer').value.trim()].slice(0, MAX_NAME).join('');
        save();
        render_favourites();
    });
    $('star').addEventListener('click', () => chosen && toggle_favourite(chosen));
    $('cancel_swap').addEventListener('click', stop_swapping);
    // The phone's secret stays: songs already waiting are still its own
    $('forget').addEventListener('click', () => {
        mine = { ...mine, name: '', favourites: [] };
        $('singer').value = '';
        save();
        render_favourites();
        render();
    });
    save();
    render_favourites();
    owner_tag(room, mine.me).then((found) => {
        tag = found;
        render();
    });
    connect();
}

if (typeof module !== 'undefined') {
    module.exports = { CHEER_EVERY_MS, CLOSED_FOR_GOOD, cheer_sender, my_songs, next_backoff, owner_tag, parse_room, place_text, read_phone, read_message, socket_url, state_medleys };
} else {
    main();
}

// Phone remote wire protocol (roadmap Phase 3), shared by the Worker and its tests. Pure: no Workers APIs.
// Booth and phones talk to one Durable Object per room over WebSockets; every message is small JSON with a `t` tag.
// The booth side lives in src/room (Rust); phones in public/remote.js.

/** 22 base64url chars (132 bits): the first part of SHA-256 of the booth's secret key (see `room_of`). */
export const ROOM_ID = /^[A-Za-z0-9_-]{22}$/;
const SONG_CODE = /^[0-9]{5}$/;
/** Longest medley title the booth keeps (`MAX_TITLE_CHARS` in src/medley/plan.rs), in characters. */
export const MAX_MEDLEY_TITLE = 60;
const ROOM_KEY = /^[A-Za-z0-9_-]{43}$/;

export const MAX_PHONES = 32;
/** Chord screens (/chords#r=…) in one room: they hear the state and where the song is, and send nothing. */
export const MAX_SHEETS = 8;
/** Longest position in a song a booth may send, in seconds. */
const MAX_STAGE_SECS = 36_000;
/** Band backdrop screens (/tip) listening for tips in one room. */
export const MAX_BOARDS = 4;
/** Booth sockets that have not sent a valid `hello` yet (the real booth sends it as soon as it connects). */
export const MAX_PENDING_BOOTHS = 4;
export const MAX_PHONE_MESSAGE = 512;
export const MAX_BOOTH_MESSAGE = 16384;
/** `MAX_NAME_CHARS` in src/score/party.rs. */
export const MAX_SINGER_NAME = 24;
/** A phone's own secret (16 random bytes, kept on that phone): proves which waiting songs are its own. */
const PHONE_SECRET = /^[A-Za-z0-9_-]{22}$/;
export const MAX_REPLY_TEXT = 200;
/** Phone commands: a burst of `BUCKET_SIZE`, then one per `REFILL_MS` (a group queues a few songs, not a flood). */
export const BUCKET_SIZE = 5;
export const REFILL_MS = 10_000;
/** Cheers have their own bucket, so clapping never uses up a guest's song requests. The phone page gathers taps and
 *  sends at most one message a second. */
export const CHEER_BUCKET_SIZE = 5;
export const CHEER_REFILL_MS = 1000;
/** Most taps of one kind in one message. */
export const MAX_CHEERS = 10;
/** Room state is kept this long after the booth was last heard from, then deleted. */
export const IDLE_MS = 24 * 60 * 60 * 1000;

/** Close codes a phone page explains to the guest. */
export const CLOSE = { replaced: 4001, bad_key: 4003, room_closed: 4004, full: 4029 };

const parse = (text, max) => {
    if (typeof text !== 'string' || text.length > max) return null;
    try {
        const msg = JSON.parse(text);
        return msg && typeof msg === 'object' && !Array.isArray(msg) ? msg : null;
    } catch {
        return null;
    }
};

const medley_title = (title) =>
    typeof title === 'string' && title.trim() === title && title !== '' && [...title].length <= MAX_MEDLEY_TITLE;

/** Who asks: the phone's secret (`me`) and the singer's name, each only when well-formed. */
const asked_by = (msg) => {
    const name = clean_text(msg.name, MAX_SINGER_NAME);
    return { ...(name ? { name } : {}), ...(is_secret(msg.me) ? { me: msg.me } : {}) };
};
const is_secret = (me) => typeof me === 'string' && PHONE_SECRET.test(me);
const cheers = (n) => (Number.isInteger(n) && n > 0 ? Math.min(n, MAX_CHEERS) : 0);
const is_queue_id = (id) => Number.isSafeInteger(id) && id >= 0;

/** A phone's command, or null: `queue` a 5-digit code, `queue_medley` one of the booth's saved medleys by title,
 *  `remove` or `swap` its own waiting song (the room turns `me` into an `owner_tag` first), `cheer` for the song on stage, or `skip` / `pause` / `replay` / `volume_up` / `volume_down` (the booth decides if allowed). */
export function parse_phone(text) {
    const msg = parse(text, MAX_PHONE_MESSAGE);
    switch (msg?.t) {
        case 'queue':
            return typeof msg.code === 'string' && SONG_CODE.test(msg.code) ? { cmd: 'queue', code: msg.code, ...asked_by(msg) } : null;
        case 'queue_medley':
            return medley_title(msg.title) ? { cmd: 'queue_medley', title: msg.title, ...asked_by(msg) } : null;
        case 'remove':
            return is_queue_id(msg.id) && is_secret(msg.me) ? { cmd: 'remove', id: msg.id, me: msg.me } : null;
        case 'swap':
            return is_queue_id(msg.id) && is_secret(msg.me) && typeof msg.code === 'string' && SONG_CODE.test(msg.code)
                ? { cmd: 'swap', id: msg.id, code: msg.code, me: msg.me }
                : null;
        case 'cheer': {
            const [clap, heart, fire] = [msg.clap, msg.heart, msg.fire].map(cheers);
            return clap + heart + fire > 0 ? { cmd: 'cheer', clap, heart, fire } : null;
        }
        case 'skip':
        case 'pause':
        case 'replay':
        case 'volume_up':
        case 'volume_down':
            return { cmd: msg.t };
        default:
            return null;
    }
}

/** A booth message, or null: `hello` (proves the key), `state` (relayed to phones), `reply` (to one phone),
 *  `at` (where the song on stage is, for chord screens; never stored),
 *  `close_room` (the booth made a new link; phones on this one are told to scan again). */
export function parse_booth(text) {
    const msg = parse(text, MAX_BOOTH_MESSAGE);
    switch (msg?.t) {
        case 'hello':
            return typeof msg.key === 'string' && ROOM_KEY.test(msg.key) ? { t: 'hello', key: msg.key } : null;
        case 'state':
            return msg.state && typeof msg.state === 'object' ? { t: 'state', state: msg.state } : null;
        case 'reply':
            return Number.isInteger(msg.to) && typeof msg.ok === 'boolean' && typeof msg.text === 'string'
                ? { t: 'reply', to: msg.to, ok: msg.ok, text: msg.text.slice(0, MAX_REPLY_TEXT) }
                : null;
        case 'at':
            return typeof msg.code === 'string' && SONG_CODE.test(msg.code) && Number.isFinite(msg.secs) && msg.secs >= 0 && msg.secs <= MAX_STAGE_SECS && typeof msg.moving === 'boolean'
                ? { t: 'at', code: msg.code, secs: msg.secs, moving: msg.moving }
                : null;
        case 'close_room':
            return { t: 'close_room' };
        default:
            return null;
    }
}

const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

/** The room a booth key opens: base64url(SHA-256(key)), first 22 chars. Only the key's holder can be the booth,
 *  and the Worker stores no key. Must match `room_of` in src/room/link.rs. */
export async function room_of(key) {
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
    return base64url(new Uint8Array(digest)).slice(0, 22);
}

/** What stands for a phone in one room: every phone in the room sees it, and nobody can get the secret back from it
 *  or use it to change someone else's song. Must match `owner_tag` in public/remote.js. */
export async function owner_tag(room, me) {
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${room}:${me}`));
    return base64url(new Uint8Array(digest)).slice(0, 16);
}

/** Token bucket: `[allowed, next_bucket]`. A new phone starts full. */
export function take_token(bucket, now, size = BUCKET_SIZE, refill_ms = REFILL_MS) {
    const { tokens, at } = bucket ?? { tokens: size, at: now };
    const refilled = Math.min(size, tokens + Math.max(0, now - at) / refill_ms);
    return refilled >= 1 ? [true, { tokens: refilled - 1, at: now }] : [false, { tokens: refilled, at: now }];
}

/** A backdrop screen's only message: `hello` with the tip key, so only its holder hears the tips (the room id is
 *  public: it is in the "leave your name" QR on the screen). */
export function parse_board(text) {
    const msg = parse(text, MAX_PHONE_MESSAGE);
    // "Clear test tips" on the setup page (only from a screen that already proved the key)
    if (msg?.t === 'clear') return { t: 'clear' };
    // "Tips tonight": the band's summary (same rule)
    if (msg?.t === 'summary') return { t: 'summary' };
    return msg?.t === 'hello' && typeof msg.key === 'string' && ROOM_KEY.test(msg.key) ? { t: 'hello', key: msg.key } : null;
}

/** Payer's note for the band backdrop (public/tipnote.js): a name, a short message and the amount they paid. */
export const MAX_NOTE_REQUEST = 1024;
export const MAX_NOTE_NAME = 40;
export const MAX_NOTE_MESSAGE = 100;
/** Largest amount a note may claim, in satang (1,000,000 baht). */
const MAX_NOTE_CENTS = 100_000_000;
const AMOUNT = /^[0-9]{1,7}(?:\.[0-9]{1,2})?$/;

/** Text for a big screen: no control or invisible format characters (bidi overrides, zero-width), spaces collapsed,
 *  at most `max` characters. */
export function clean_text(value, max) {
    if (typeof value !== 'string') return '';
    const plain = value.replace(/[\p{Cc}\p{Cf}\p{Co}\p{Cn}]/gu, ' ').replace(/\s+/g, ' ').trim();
    return [...plain].slice(0, max).join('').trim();
}

/** "1,000.50" or "100" → satang (100050, 10000); null when it is not an amount. */
export function cents_of(amount) {
    const text = String(amount ?? '').replace(/,/g, '').trim();
    if (!AMOUNT.test(text)) return null;
    const [whole, part = ''] = text.split('.');
    const cents = Number(whole) * 100 + Number(part.padEnd(2, '0'));
    return cents > 0 && cents <= MAX_NOTE_CENTS ? cents : null;
}

const CLAIM_ID = /^[a-z0-9]{6,24}$/;

/** `POST /api/tip_note` `{room, name, message, amount, replaces?}` → `{room, name, message, cents, replaces}`, or
 *  null. A name is needed. `replaces`: the payer went back to fix their name or amount; that earlier one is dropped. */
export function parse_note(text) {
    const msg = parse(text, MAX_NOTE_REQUEST);
    if (!msg || typeof msg.room !== 'string' || !ROOM_ID.test(msg.room)) return null;
    const name = clean_text(msg.name, MAX_NOTE_NAME);
    const cents = cents_of(msg.amount);
    if (!name || cents === null) return null;
    const replaces = typeof msg.replaces === 'string' && CLAIM_ID.test(msg.replaces) ? msg.replaces : '';
    return { room: msg.room, name, message: clean_text(msg.message, MAX_NOTE_MESSAGE), cents, replaces };
}

/** Names one room takes: a burst of `NOTE_BURST`, then one per `NOTE_REFILL_MS` (a crowd tipping after a song, not a
 *  flood). One address gets `NOTE_ADDRESS_BURST`, then one per `NOTE_ADDRESS_REFILL_MS`: a venue's Wi-Fi puts many
 *  guests behind one address, so this only stops one client flooding, not a table of friends. */
export const NOTE_BURST = 20;
export const NOTE_REFILL_MS = 3000;
export const NOTE_ADDRESS_BURST = 4;
export const NOTE_ADDRESS_REFILL_MS = 10_000;

// One karaoke room: relays phone commands to the booth and the booth's state (now playing, up next) to phones.
// WebSocket Hibernation API: the object sleeps between messages, so an idle room costs nothing. Per-socket data
// lives in attachments (they survive hibernation); the only stored value is the last booth state, deleted by an
// alarm a day after the booth was last heard from: with the names of singers still in the queue, no history. A band backdrop room (/tip) also keeps
// its payers' names for 15 minutes to pair them with tips (worker/tip_pairs.js), deleted by the same alarm, and the
// band's tip summary (amount, bank, name, message per tip) for 3 days (LOG_MS), which only key holders can read.
import { DurableObject } from 'cloudflare:workers';
import {
    CHEER_BUCKET_SIZE, CHEER_REFILL_MS, CLOSE, IDLE_MS, MAX_BOARDS, MAX_PENDING_BOOTHS, MAX_PHONES, MAX_SHEETS, NOTE_ADDRESS_BURST, NOTE_ADDRESS_REFILL_MS, NOTE_BURST, NOTE_REFILL_MS, parse_board, parse_booth, parse_phone,
    cents_of, owner_tag, room_of, take_token,
} from './protocol.js';
import { LOG_MS, LOG_PREFIX, claim_status, new_tip_state, on_claim, on_tip, tip_summary } from './tip_pairs.js';

const STATE_KEY = 'state';
const TIPS_KEY = 'tips';
const JSON_HEADERS = { 'content-type': 'application/json' };
const OPEN = 1;
/** Roles that see the booth's state: phones, and chord screens (which send nothing). */
const GUESTS = ['phone', 'sheet'];
/** Keys per storage `put` / `delete` call (the Durable Object limit). */
const STORAGE_BATCH = 128;

/** `items` in runs of STORAGE_BATCH. */
const batches = (items) => Array.from({ length: Math.ceil(items.length / STORAGE_BATCH) }, (_, i) => items.slice(i * STORAGE_BATCH, (i + 1) * STORAGE_BATCH));

/** Send if the socket is still open: `getWebSockets()` also lists sockets that are closing, and sending to one throws. */
function send(ws, text) {
    if (ws.readyState !== OPEN) return;
    try {
        ws.send(text);
    } catch { /* closed between the check and the send */ }
}

export class Room extends DurableObject {
    /** Upgrade to a WebSocket (the Worker has checked the path, `role` and Origin), or, for the band backdrop's
     *  screens, a tip from `POST /api/tip` (key checked there) or a payer's note from `POST /api/tip_note`. */
    async fetch(request) {
        const url = new URL(request.url);
        if (request.method === 'POST') {
            const msg = await request.json();
            if (msg.t === 'summary') return new Response(JSON.stringify(await this.summary()), { headers: JSON_HEADERS });
            return msg.t === 'note' ? this.note(msg, request.headers.get('x-ktv-from') ?? '') : this.tip(msg);
        }
        if (url.searchParams.has('claim')) return this.claim_status(url.searchParams.get('claim'));
        const role = url.searchParams.get('role');
        const room = url.pathname.split('/').pop();
        if (role === 'phone' && this.ctx.getWebSockets('phone').length >= MAX_PHONES) {
            return new Response('Room full', { status: 429 });
        }
        if (role === 'sheet' && this.ctx.getWebSockets('sheet').length >= MAX_SHEETS) {
            return new Response('Too many chord screens', { status: 429 });
        }
        if (role === 'board' && this.boards().length >= MAX_BOARDS) {
            return new Response('Too many screens', { status: 429 });
        }
        if (role === 'booth' || role === 'board') {
            // A guest knows the room id (it is in the QR) but not the key: unproven sockets never pile up
            const pending = this.ctx.getWebSockets(role).filter((b) => !b.deserializeAttachment().authed);
            for (const stale of pending.slice(0, Math.max(0, pending.length - MAX_PENDING_BOOTHS + 1))) {
                stale.close(CLOSE.bad_key, 'no room key');
            }
        }
        const [client, server] = Object.values(new WebSocketPair());
        this.ctx.acceptWebSocket(server, [role]);
        const id = crypto.getRandomValues(new Uint32Array(1))[0] >>> 1;
        server.serializeAttachment({ role, room, id, authed: false, bucket: null });
        if (GUESTS.includes(role)) {
            const state = (await this.ctx.storage.get(STATE_KEY)) ?? null;
            send(server, JSON.stringify({ t: 'state', state, online: this.booth() !== null }));
            this.send_phone_count();
        }
        return new Response(null, { status: 101, webSocket: client });
    }

    webSocketMessage(ws, message) {
        const meta = ws.deserializeAttachment();
        if (meta.role === 'booth') return this.from_booth(ws, meta, message);
        if (meta.role === 'phone') return this.from_phone(ws, meta, message);
        if (meta.role === 'board') return this.from_board(ws, meta, message);
    }

    /** A backdrop screen proves it holds the tip key, then listens (and may clear the test tips). */
    async from_board(ws, meta, text) {
        const msg = parse_board(text);
        if (meta.authed) {
            if (msg?.t === 'clear') return this.clear_tips();
            if (msg?.t === 'summary') return this.send_summary(ws);
            return;
        }
        if (msg?.t !== 'hello' || (await room_of(msg.key)) !== meta.room) return ws.close(CLOSE.bad_key, 'wrong tip key');
        if (this.boards().length >= MAX_BOARDS) return ws.close(CLOSE.full, 'too many screens');
        ws.serializeAttachment({ ...meta, authed: true });
        const { wall } = await this.tips();
        send(ws, JSON.stringify({ t: 'wall', names: wall }));
    }

    /** Forget every name, waiting claim, thank-you and the summary (a sound check before the show): screens empty theirs. */
    async clear_tips() {
        for (const keys of batches([...(await this.logs()).keys()])) await this.ctx.storage.delete(keys);
        await this.save_tips(new_tip_state());
        const empty = JSON.stringify({ t: 'summary', ...tip_summary([], Date.now(), cents_of) });
        for (const screen of this.boards()) send(screen, empty);
        const text = JSON.stringify({ t: 'wall', names: [] });
        for (const screen of this.boards()) send(screen, text);
    }

    /** The band's tip summary entries (`log:<email id>` → `{at, amount, from, name, message}`). */
    logs() {
        return this.ctx.storage.list({ prefix: LOG_PREFIX });
    }

    /** "Tips tonight" on the setup page: every tip of the last 3 days, with names and messages, and the total. */
    async send_summary(ws) {
        send(ws, JSON.stringify({ t: 'summary', ...(await this.summary()) }));
    }

    /** `{tips, total}`: every tip of the last 3 days, newest first (for a screen or the nightly email). */
    async summary() {
        return tip_summary([...(await this.logs()).values()], Date.now(), cents_of);
    }

    async tips() {
        return (await this.ctx.storage.get(TIPS_KEY)) ?? new_tip_state();
    }

    async save_tips(state) {
        await this.ctx.storage.put(TIPS_KEY, state);
        await this.ctx.storage.setAlarm(Date.now() + IDLE_MS);
    }

    /** Show a thank-you on every backdrop screen; answers how many got it. */
    show(id, thanks) {
        const screens = this.boards();
        const text = JSON.stringify({ t: 'tip', id, ...thanks });
        for (const screen of screens) send(screen, text);
        return screens.length;
    }

    /** Open backdrop screens that proved the key. */
    boards() {
        return this.ctx.getWebSockets('board').filter((b) => b.readyState === OPEN && b.deserializeAttachment().authed);
    }

    /** A bank tip from `POST /api/tip` (`{id, amount, from}`): thanked on the screens, with the name of the payer who
     *  asked to pay exactly that amount. */
    async tip(msg) {
        const now = Date.now();
        const log = LOG_PREFIX + msg.id;
        // The same bank email posted twice (a second copy of the script) counts once in the summary
        const again = (await this.ctx.storage.get(log)) !== undefined;
        const state = await this.tips();
        const thanks = on_tip(state, { amount: msg.amount, from: msg.from, cents: cents_of(msg.amount), log }, now);
        if (!again) await this.ctx.storage.put(log, { at: now, amount: thanks.amount, from: thanks.from, name: thanks.name, message: thanks.message });
        await this.save_tips(state);
        return new Response(JSON.stringify({ shown: this.show(msg.id, thanks) }), { headers: JSON_HEADERS });
    }

    /** The payer's page asks whether their name is on the screen yet. */
    async claim_status(id) {
        return new Response(JSON.stringify(claim_status(await this.tips(), id, Date.now())), { headers: JSON_HEADERS });
    }

    /** A payer's name (`POST /api/tip_note`): answers `{id, cents, state}`, the amount to pay. Rate-limited per room
     *  and per address, in memory only (a woken object starts fresh, which is fine). */
    async note(msg, from) {
        const now = Date.now();
        this.note_addresses ??= new Map();
        for (const [address, b] of this.note_addresses) if (now - b.at > NOTE_ADDRESS_BURST * NOTE_ADDRESS_REFILL_MS) this.note_addresses.delete(address);
        const [mine, my_bucket] = take_token(this.note_addresses.get(from), now, NOTE_ADDRESS_BURST, NOTE_ADDRESS_REFILL_MS);
        const [allowed, bucket] = take_token(this.note_bucket, now, NOTE_BURST, NOTE_REFILL_MS);
        if (!mine || !allowed) {
            return new Response(JSON.stringify({ reason: 'busy' }), { status: 429, headers: JSON_HEADERS });
        }
        this.note_bucket = bucket;
        this.note_addresses.set(from, my_bucket);
        // 96 random bits: the payer's page polls with it, nobody else can guess it
        const id = [...crypto.getRandomValues(new Uint32Array(3))].map((n) => n.toString(36)).join('');
        const state = await this.tips();
        const { claim, show, log } = on_claim(state, { id, name: msg.name, message: msg.message, want: msg.cents, replaces: msg.replaces }, now);
        if (!claim) return new Response(JSON.stringify({ reason: 'busy' }), { status: 429, headers: JSON_HEADERS });
        await this.save_tips(state);
        if (show) this.show(`n${id}`, show);
        const entry = log ? await this.ctx.storage.get(log) : undefined;
        if (entry) await this.ctx.storage.put(log, { ...entry, name: msg.name, message: msg.message });
        return new Response(JSON.stringify({ id, cents: claim.cents, state: claim.state }), { headers: JSON_HEADERS });
    }

    async from_booth(ws, meta, text) {
        const msg = parse_booth(text);
        if (!msg) return;
        if (!meta.authed) {
            if (msg.t !== 'hello' || (await room_of(msg.key)) !== meta.room) {
                ws.close(CLOSE.bad_key, 'wrong room key');
                return;
            }
            // One booth per room: a second tab (or a reconnect) takes over
            for (const other of this.ctx.getWebSockets('booth')) {
                if (other !== ws && other.deserializeAttachment().authed) other.close(CLOSE.replaced, 'another booth tab took over');
            }
            ws.serializeAttachment({ ...meta, authed: true });
            this.broadcast({ t: 'online', online: true });
            this.send_phone_count();
            return;
        }
        switch (msg.t) {
            case 'state': {
                const state = JSON.stringify(msg.state);
                await this.ctx.storage.put(STATE_KEY, msg.state);
                await this.ctx.storage.setAlarm(Date.now() + IDLE_MS);
                this.broadcast(`{"t":"state","online":true,"state":${state}}`);
                break;
            }
            case 'at': {
                const at = JSON.stringify(msg);
                for (const sheet of this.ctx.getWebSockets('sheet')) send(sheet, at);
                break;
            }
            case 'reply': {
                const phone = this.ctx.getWebSockets('phone').find((p) => p.deserializeAttachment().id === msg.to);
                if (phone) send(phone, JSON.stringify({ t: 'reply', ok: msg.ok, text: msg.text }));
                break;
            }
            case 'close_room':
                for (const guest of this.guests()) guest.close(CLOSE.room_closed, 'the booth made a new link');
                await this.ctx.storage.deleteAll();
                break;
        }
    }

    async from_phone(ws, meta, text) {
        const cmd = parse_phone(text);
        if (!cmd) return;
        // Too fast, or no booth: dropped without a word (nobody waits for an answer to a clap)
        if (cmd.cmd === 'cheer') {
            const [heard, cheers] = take_token(meta.cheers, Date.now(), CHEER_BUCKET_SIZE, CHEER_REFILL_MS);
            ws.serializeAttachment({ ...meta, cheers });
            const stage = this.booth();
            if (heard && stage) send(stage, JSON.stringify({ t: 'cmd', from: meta.id, ...cmd }));
            return;
        }
        const [allowed, bucket] = take_token(meta.bucket, Date.now());
        ws.serializeAttachment({ ...meta, bucket });
        // The booth and the other phones get the tag, never the phone's secret
        const { me, ...asked } = cmd;
        if (me) asked.owner = await owner_tag(meta.room, me);
        const booth = this.booth();
        if (!allowed) return send(ws, JSON.stringify({ t: 'reply', ok: false, text: 'Too many requests: wait a few seconds' }));
        if (!booth) return send(ws, JSON.stringify({ t: 'reply', ok: false, text: 'The booth is offline' }));
        send(booth, JSON.stringify({ t: 'cmd', from: meta.id, ...asked }));
    }

    webSocketClose(ws, code) {
        const meta = ws.deserializeAttachment();
        // Finish the close handshake (a no-op where the runtime already answered). 1005/1006 may not be sent.
        try {
            ws.close(code === 1005 || code === 1006 ? 1000 : code, 'closed');
        } catch { /* already closed */ }
        if (GUESTS.includes(meta.role)) this.send_phone_count(ws);
        else if (meta.authed && !this.booth(ws)) this.broadcast({ t: 'online', online: false });
    }

    webSocketError(ws) {
        this.webSocketClose(ws, 1011);
    }

    /** Idle for a day: forget the room's state (phones reconnecting later see an empty room until the booth is back). */
    async alarm() {
        if (this.ctx.getWebSockets().length > 0) {
            await this.ctx.storage.setAlarm(Date.now() + IDLE_MS);
            return;
        }
        // The band's summary outlives the rest by up to 3 days: keep the entries still within LOG_MS
        const now = Date.now();
        const kept = [...(await this.logs())].filter(([, e]) => now - e.at <= LOG_MS);
        await this.ctx.storage.deleteAll();
        if (kept.length === 0) return;
        for (const run of batches(kept)) await this.ctx.storage.put(Object.fromEntries(run));
        await this.ctx.storage.setAlarm(Math.min(...kept.map(([, e]) => e.at)) + LOG_MS + 1000);
    }

    /** The authenticated, open booth socket, ignoring `closing` (a socket that is closing is still listed). */
    booth(closing) {
        return this.ctx.getWebSockets('booth').find((b) => b !== closing && b.readyState === OPEN && b.deserializeAttachment().authed) ?? null;
    }

    /** Every phone and chord screen. */
    guests() {
        return GUESTS.flatMap((role) => this.ctx.getWebSockets(role));
    }

    send_phone_count(closing) {
        const [n, sheets] = GUESTS.map((role) => this.ctx.getWebSockets(role).filter((p) => p !== closing && p.readyState === OPEN).length);
        const booth = this.booth();
        if (booth) send(booth, JSON.stringify({ t: 'phones', n, sheets }));
    }

    broadcast(msg) {
        const text = typeof msg === 'string' ? msg : JSON.stringify(msg);
        for (const guest of this.guests()) send(guest, text);
    }
}

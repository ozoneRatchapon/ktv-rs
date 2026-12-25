// One karaoke room: relays phone commands to the booth and the booth's state (now playing, up next) to phones.
// WebSocket Hibernation API: the object sleeps between messages, so an idle room costs nothing. Per-socket data
// lives in attachments (they survive hibernation); the only stored value is the last booth state, deleted by an
// alarm a day after the booth was last heard from. No names, no history. A band backdrop room (/tip) also keeps
// its payers' names for 15 minutes to pair them with tips (worker/tip_pairs.js), deleted by the same alarm.
import { DurableObject } from 'cloudflare:workers';
import {
    CLOSE, IDLE_MS, MAX_BOARDS, MAX_PENDING_BOOTHS, MAX_PHONES, NOTE_ADDRESS_BURST, NOTE_ADDRESS_REFILL_MS, NOTE_BURST, NOTE_REFILL_MS, parse_board, parse_booth, parse_phone,
    cents_of, room_of, take_token,
} from './protocol.js';
import { claim_status, new_tip_state, on_claim, on_tip } from './tip_pairs.js';

const STATE_KEY = 'state';
const TIPS_KEY = 'tips';
const JSON_HEADERS = { 'content-type': 'application/json' };
const OPEN = 1;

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
            return msg.t === 'note' ? this.note(msg, request.headers.get('x-ktv-from') ?? '') : this.tip(msg);
        }
        if (url.searchParams.has('claim')) return this.claim_status(url.searchParams.get('claim'));
        const role = url.searchParams.get('role');
        const room = url.pathname.split('/').pop();
        if (role === 'phone' && this.ctx.getWebSockets('phone').length >= MAX_PHONES) {
            return new Response('Room full', { status: 429 });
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
        if (role === 'phone') {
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
        if (meta.authed) return msg?.t === 'clear' ? this.clear_tips() : undefined;
        if (msg?.t !== 'hello' || (await room_of(msg.key)) !== meta.room) return ws.close(CLOSE.bad_key, 'wrong tip key');
        if (this.boards().length >= MAX_BOARDS) return ws.close(CLOSE.full, 'too many screens');
        ws.serializeAttachment({ ...meta, authed: true });
        const { wall } = await this.tips();
        send(ws, JSON.stringify({ t: 'wall', names: wall }));
    }

    /** Forget every name, waiting claim and thank-you (a sound check before the show): screens empty their wall. */
    async clear_tips() {
        await this.save_tips(new_tip_state());
        const text = JSON.stringify({ t: 'wall', names: [] });
        for (const screen of this.boards()) send(screen, text);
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
        const state = await this.tips();
        const thanks = on_tip(state, { amount: msg.amount, from: msg.from, cents: cents_of(msg.amount) }, Date.now());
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
        const { claim, show } = on_claim(state, { id, name: msg.name, message: msg.message, want: msg.cents, replaces: msg.replaces }, now);
        if (!claim) return new Response(JSON.stringify({ reason: 'busy' }), { status: 429, headers: JSON_HEADERS });
        await this.save_tips(state);
        if (show) this.show(`n${id}`, show);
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
            case 'reply': {
                const phone = this.ctx.getWebSockets('phone').find((p) => p.deserializeAttachment().id === msg.to);
                if (phone) send(phone, JSON.stringify({ t: 'reply', ok: msg.ok, text: msg.text }));
                break;
            }
            case 'close_room':
                for (const phone of this.ctx.getWebSockets('phone')) phone.close(CLOSE.room_closed, 'the booth made a new link');
                await this.ctx.storage.deleteAll();
                break;
        }
    }

    from_phone(ws, meta, text) {
        const cmd = parse_phone(text);
        if (!cmd) return;
        const [allowed, bucket] = take_token(meta.bucket, Date.now());
        ws.serializeAttachment({ ...meta, bucket });
        const booth = this.booth();
        if (!allowed) return send(ws, JSON.stringify({ t: 'reply', ok: false, text: 'Too many requests: wait a few seconds' }));
        if (!booth) return send(ws, JSON.stringify({ t: 'reply', ok: false, text: 'The booth is offline' }));
        send(booth, JSON.stringify({ t: 'cmd', from: meta.id, ...cmd }));
    }

    webSocketClose(ws, code) {
        const meta = ws.deserializeAttachment();
        // Finish the close handshake (a no-op where the runtime already answered). 1005/1006 may not be sent.
        try {
            ws.close(code === 1005 || code === 1006 ? 1000 : code, 'closed');
        } catch { /* already closed */ }
        if (meta.role === 'phone') this.send_phone_count(ws);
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
        await this.ctx.storage.deleteAll();
    }

    /** The authenticated, open booth socket, ignoring `closing` (a socket that is closing is still listed). */
    booth(closing) {
        return this.ctx.getWebSockets('booth').find((b) => b !== closing && b.readyState === OPEN && b.deserializeAttachment().authed) ?? null;
    }

    send_phone_count(closing) {
        const n = this.ctx.getWebSockets('phone').filter((p) => p !== closing && p.readyState === OPEN).length;
        const booth = this.booth();
        if (booth) send(booth, JSON.stringify({ t: 'phones', n }));
    }

    broadcast(msg) {
        const text = typeof msg === 'string' ? msg : JSON.stringify(msg);
        for (const phone of this.ctx.getWebSockets('phone')) send(phone, text);
    }
}

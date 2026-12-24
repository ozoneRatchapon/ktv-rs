// One karaoke room: relays phone commands to the booth and the booth's state (now playing, up next) to phones.
// WebSocket Hibernation API: the object sleeps between messages, so an idle room costs nothing. Per-socket data
// lives in attachments (they survive hibernation); the only stored value is the last booth state, deleted by an
// alarm a day after the booth was last heard from. No names, no history.
import { DurableObject } from 'cloudflare:workers';
import {
    CLOSE, IDLE_MS, MAX_BOARDS, MAX_PENDING_BOOTHS, MAX_PHONES, NOTE_BURST, NOTE_GAP_MS, NOTE_REFILL_MS, parse_board, parse_booth, parse_phone,
    room_of, take_token,
} from './protocol.js';

const STATE_KEY = 'state';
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
        if (request.method === 'POST') {
            const msg = await request.json();
            return msg.t === 'note' ? this.note(msg, request.headers.get('x-ktv-from') ?? '') : this.tip(JSON.stringify(msg));
        }
        const url = new URL(request.url);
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

    /** A backdrop screen proves it holds the tip key, then only listens. */
    async from_board(ws, meta, text) {
        if (meta.authed) return;
        const msg = parse_board(text);
        if (!msg || (await room_of(msg.key)) !== meta.room) return ws.close(CLOSE.bad_key, 'wrong tip key');
        if (this.boards().length >= MAX_BOARDS) return ws.close(CLOSE.full, 'too many screens');
        ws.serializeAttachment({ ...meta, authed: true });
    }

    /** Open backdrop screens that proved the key. */
    boards() {
        return this.ctx.getWebSockets('board').filter((b) => b.readyState === OPEN && b.deserializeAttachment().authed);
    }

    /** Show a tip on every backdrop screen in this room; answers how many got it. Not stored. */
    tip(text) {
        const screens = this.boards();
        for (const screen of screens) send(screen, text);
        return new Response(JSON.stringify({ shown: screens.length }), { headers: { 'content-type': 'application/json' } });
    }

    /** A payer's name for the screens to pair with their tip (by amount). Rate-limited per room and per address, in
     *  memory only (a woken object starts fresh, which is fine); nothing stored. */
    note(msg, from) {
        const now = Date.now();
        this.note_gaps ??= new Map();
        for (const [address, at] of this.note_gaps) if (now - at > NOTE_GAP_MS) this.note_gaps.delete(address);
        const [allowed, bucket] = take_token(this.note_bucket, now, NOTE_BURST, NOTE_REFILL_MS);
        if (this.note_gaps.has(from) || !allowed) {
            return new Response(JSON.stringify({ shown: 0, reason: 'busy' }), { status: 429, headers: { 'content-type': 'application/json' } });
        }
        this.note_bucket = bucket;
        this.note_gaps.set(from, now);
        const id = `n${crypto.getRandomValues(new Uint32Array(1))[0].toString(36)}${now.toString(36)}`;
        return this.tip(JSON.stringify({ t: 'note', id, name: msg.name, message: msg.message, cents: msg.cents }));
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

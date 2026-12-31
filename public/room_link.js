// A guest page's connection to the booth's room (worker/room.js), shared by the phone remote (/remote) and the chord
// screen (/chords#r=…). The room id rides in the `#r=` fragment.
'use strict';

const KtvRoomLink = (() => {
    const ROOM_ID = /^[A-Za-z0-9_-]{22}$/;
    /** worker/protocol.js `CLOSE`: codes after which reconnecting cannot help. */
    const CLOSED_FOR_GOOD = { 4004: 'The booth made a new code. Scan the QR on the booth again.' };
    const MIN_BACKOFF_MS = 1000;
    const MAX_BACKOFF_MS = 30000;

    /** The room from `#r=<room>`, or null. */
    function parse_room(hash) {
        const room = new URLSearchParams(hash.replace(/^#/, '')).get('r');
        return ROOM_ID.test(room ?? '') ? room : null;
    }

    /** `wss://host/api/room/<room>?role=phone` (`ws://` on a local http page). */
    function socket_url(location, room, role = 'phone') {
        const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
        return `${scheme}://${location.host}/api/room/${room}?role=${role}`;
    }

    /** Next reconnect wait: doubles up to the cap. */
    function next_backoff(ms) {
        return Math.min(ms * 2, MAX_BACKOFF_MS);
    }

    /** Stay connected while the page is shown. `on_text(text)` gets each message, `on_change()` runs when the link opens
     *  or closes. Returns `{ send(msg), is_open(), closed_for_good() }`. */
    function open_room(room, role, on_text, on_change) {
        let ws = null;
        let backoff = MIN_BACKOFF_MS;
        let retry = null;
        let ended = false;
        const connect = () => {
            clearTimeout(retry);
            if (ended || document.hidden) return;
            const socket = new WebSocket(socket_url(location, room, role));
            ws = socket;
            socket.addEventListener('open', () => {
                backoff = MIN_BACKOFF_MS;
                on_change();
            });
            socket.addEventListener('message', (event) => {
                if (ws === socket) on_text(event.data);
            });
            socket.addEventListener('close', (event) => {
                if (ws !== socket) return;
                ws = null;
                ended = CLOSED_FOR_GOOD[event.code] ?? false;
                on_change();
                if (!ended && !document.hidden) {
                    retry = setTimeout(connect, backoff);
                    backoff = next_backoff(backoff);
                }
            });
            on_change();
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
        connect();
        return {
            send: (msg) => {
                if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
            },
            is_open: () => ws?.readyState === WebSocket.OPEN,
            closed_for_good: () => ended,
        };
    }

    return { CLOSED_FOR_GOOD, next_backoff, open_room, parse_room, socket_url };
})();

if (typeof module !== 'undefined') module.exports = KtvRoomLink;

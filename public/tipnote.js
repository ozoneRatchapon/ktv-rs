// Payer's page for the band backdrop (/tipnote#r=<room>, from the small QR on /tip): name, amount and a message go
// to /api/tip_note; the band's screen shows the name when a bank tip of that amount arrives (public/tip.js
// `pair_tip`). Plain script, like the other static pages.
'use strict';

const ROOM = /^[A-Za-z0-9_-]{22}$/;

/** The room from `#r=<room>`, or ''. */
function room_from(hash) {
    const room = new URLSearchParams(String(hash ?? '').replace(/^#/, '')).get('r') ?? '';
    return ROOM.test(room) ? room : '';
}

/** What a refused note means for the payer. */
function problem(status) {
    switch (status) {
        case 429: return 'มีคนส่งเยอะ ลองใหม่ในอีกสักครู่ · Busy: try again in a moment.';
        case 400: return 'ใส่ชื่อและยอดเงินให้ถูกต้อง · Check the name and the amount.';
        default: return 'ส่งไม่สำเร็จ ลองใหม่ · Could not send: try again.';
    }
}

function main() {
    const $ = (id) => document.getElementById(id);
    const room = room_from(location.hash);
    if (!room) {
        $('error').textContent = 'ลิงก์ไม่ครบ สแกน QR บนจออีกครั้ง · Scan the QR on the screen again.';
        $('send').disabled = true;
        return;
    }
    $('note_form').addEventListener('submit', async (event) => {
        event.preventDefault();
        $('send').disabled = true;
        $('error').textContent = '';
        const body = JSON.stringify({ room, name: $('name').value, amount: $('amount').value, message: $('message').value });
        const answer = await fetch('/api/tip_note', { method: 'POST', headers: { 'content-type': 'application/json' }, body }).catch(() => null);
        $('send').disabled = false;
        if (!answer?.ok) {
            $('error').textContent = problem(answer?.status ?? 0);
            return;
        }
        $('note_form').hidden = true;
        $('done').hidden = false;
    });
}

if (typeof module !== 'undefined') {
    module.exports = { problem, room_from };
} else {
    main();
}

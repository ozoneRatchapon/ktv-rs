// Payer's page for the band backdrop (/tipnote#r=<room>&n=<PromptPay number>&b=<band>, from the small QR on /tip).
// The payer types a name and a tip; the room (worker/tip_pairs.js) answers the exact amount to pay (a few satang are
// added only when someone else is paying the same amount right then). The page shows that amount and a PromptPay QR
// with it filled in, then waits until the band's screen has thanked them by name. The QR glue is public/tip.js.
'use strict';

const ROOM = /^[A-Za-z0-9_-]{22}$/;
/** How often the page asks whether the name is on the screen, and for how long (the room forgets after 15 min). */
const POLL_MS = 4000;
const POLL_FOR_MS = 16 * 60 * 1000;

/** `{room, number, band}` from the QR link's fragment; `room` '' when the link is broken. */
function link_params(hash) {
    const params = new URLSearchParams(String(hash ?? '').replace(/^#/, ''));
    const room = params.get('r') ?? '';
    return { room: ROOM.test(room) ? room : '', number: (params.get('n') ?? '').replace(/\D/g, ''), band: (params.get('b') ?? '').slice(0, 60) };
}

/** 10000 → "฿100", 10037 → "฿100.37". */
function baht_of(cents) {
    const whole = Math.floor(cents / 100).toLocaleString('en-US');
    const part = cents % 100;
    return part ? `฿${whole}.${String(part).padStart(2, '0')}` : `฿${whole}`;
}

/** Why the amount has satang, when the room added some; '' when it is what they typed. */
function extra_text(want, cents) {
    const added = cents - want;
    if (added <= 0) return '';
    return `อีกคนกำลังโอน ${baht_of(want)} พอดี จึงเพิ่ม ${added} สตางค์ ให้รู้ว่ายอดไหนเป็นของคุณ (เข้าวงทั้งหมด) · ` +
        `Someone else is paying ${baht_of(want)} right now, so ${added} satang tell your tip apart.`;
}

/** What a refused name means for the payer. */
function problem(status) {
    switch (status) {
        case 429: return 'มีคนส่งเยอะ ลองใหม่ในอีกสักครู่ · Busy: try again in a moment.';
        case 400: return 'ใส่ชื่อและยอดเงินให้ถูกต้อง · Check the name and the amount.';
        default: return 'ส่งไม่สำเร็จ ลองใหม่ · Could not send: try again.';
    }
}

/** "100" or "100.5" → satang, as the Worker reads it (`cents_of` in worker/protocol.js); null when not an amount. */
function cents_typed(text) {
    const plain = String(text ?? '').replace(/,/g, '').trim();
    if (!/^[0-9]{1,7}(?:\.[0-9]{1,2})?$/.test(plain)) return null;
    const [whole, part = ''] = plain.split('.');
    const cents = Number(whole) * 100 + Number(part.padEnd(2, '0'));
    return cents > 0 ? cents : null;
}

/** The QR `<svg>` as a PNG data URL (a picture a bank app can open from the photos), with the amount under it. */
function svg_to_png(svg, caption) {
    return new Promise((resolve, reject) => {
        const image = new Image();
        image.onload = () => {
            const canvas = document.createElement('canvas');
            canvas.width = 600;
            canvas.height = 680;
            const g = canvas.getContext('2d');
            g.fillStyle = '#fff';
            g.fillRect(0, 0, canvas.width, canvas.height);
            g.drawImage(image, 0, 0, 600, 600);
            g.fillStyle = '#0b1b3a';
            g.font = 'bold 44px sans-serif';
            g.textAlign = 'center';
            g.fillText(caption, 300, 650);
            resolve(canvas.toDataURL('image/png'));
        };
        image.onerror = reject;
        image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    });
}

function main() {
    const $ = (id) => document.getElementById(id);
    const { room, number, band } = link_params(location.hash);
    if (band) $('intro').textContent = `ทิปให้ ${band}: ${$('intro').textContent}`;
    if (!room) {
        $('error').textContent = 'ลิงก์ไม่ครบ สแกน QR บนจออีกครั้ง · Scan the QR on the screen again.';
        $('send').disabled = true;
        return;
    }
    for (const chip of document.querySelectorAll('[data-amount]')) {
        chip.addEventListener('click', () => {
            $('amount').value = chip.dataset.amount;
        });
    }
    const wasm = WebAssembly.instantiateStreaming(fetch('/tipqr.wasm')).then(({ instance }) => instance.exports).catch(() => null);

    const show_qr = async (cents) => {
        const exports = number ? await wasm : null;
        if (!exports) return;
        // `wasm_svg` is public/tip.js's
        const make = wasm_svg(exports, (input, len, out) => exports.promptpay_amount_svg(input, len, cents, out), exports.promptpay_check);
        const { svg } = make(number);
        if (!svg) return;
        const png = await svg_to_png(svg, baht_of(cents)).catch(() => '');
        if (!png) return;
        $('pay_qr').src = png;
        $('save_qr').href = png;
        $('way_qr').hidden = false;
        $('way_stage_title').textContent = 'วิธีที่ 2: สแกน QR บนจอเวที แล้วใส่ยอดนี้';
    };

    const set_status = (state) => {
        const status = $('status');
        status.classList.toggle('shown', state === 'shown');
        switch (state) {
            case 'shown':
                status.textContent = '✓ ชื่อคุณขึ้นจอแล้ว ขอบคุณมาก! · Your name is on the screen. Thank you!';
                return true;
            case 'expired':
                status.textContent = 'หมดเวลา 15 นาที ถ้าโอนแล้ว เงินเข้าวงเรียบร้อย แค่ชื่อไม่ได้ขึ้นจอ · Timed out: if you paid, the band got it.';
                return true;
            default:
                status.textContent = '⏳ รอยอดเข้า… ราว 1–2 นาทีหลังโอน · Waiting for your tip';
                return false;
        }
    };
    const watch = (id) => {
        const until = Date.now() + POLL_FOR_MS;
        const poll = async () => {
            const answer = await fetch(`/api/tip_note?room=${room}&claim=${id}`).then((r) => (r.ok ? r.json() : null)).catch(() => null);
            if (answer && set_status(answer.state)) return;
            if (Date.now() < until) setTimeout(poll, POLL_MS);
        };
        setTimeout(poll, POLL_MS);
    };

    $('note_form').addEventListener('submit', async (event) => {
        event.preventDefault();
        const want = cents_typed($('amount').value);
        if (want === null) {
            $('error').textContent = problem(400);
            return;
        }
        $('send').disabled = true;
        $('error').textContent = '';
        const body = JSON.stringify({ room, name: $('name').value, amount: $('amount').value, message: $('message').value });
        const answer = await fetch('/api/tip_note', { method: 'POST', headers: { 'content-type': 'application/json' }, body }).catch(() => null);
        $('send').disabled = false;
        const claim = answer?.ok ? await answer.json().catch(() => null) : null;
        if (!claim || !Number.isInteger(claim.cents)) {
            $('error').textContent = problem(answer?.status ?? 0);
            return;
        }
        $('note_form').hidden = true;
        $('pay').hidden = false;
        $('pay_amount').textContent = baht_of(claim.cents);
        $('pay_extra').textContent = extra_text(want, claim.cents);
        $('pay_extra').hidden = claim.cents === want;
        $('way_stage_title').textContent = 'สแกน QR บนจอเวที แล้วใส่ยอดนี้';
        // Paid before typing the name: the screen has thanked them by name already
        $('pay_steps').hidden = claim.state === 'shown';
        if (set_status(claim.state)) return;
        show_qr(claim.cents);
        watch(claim.id);
    });
}

if (typeof module !== 'undefined') {
    module.exports = { baht_of, cents_typed, extra_text, link_params, problem };
} else {
    main();
}

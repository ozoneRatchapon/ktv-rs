// Tip thank-you on the band backdrop (/tip): a bank's "money received" email, sent here by the owner's Google Apps
// Script (made by public/tip.js), becomes `{t: 'tip', ...}` for the backdrop's screen. Pure: no Workers APIs.
// Nothing from the email is stored or logged; only the amount and the payer's bank code go on.

/** Largest request body the Worker reads (an SCB email's plain text is under 1 KB). */
export const MAX_TIP_REQUEST = 8192;
/** Gmail message ids are 16 hex characters; anything short and plain will do for de-duplicating. */
const MESSAGE_ID = /^[A-Za-z0-9_-]{1,64}$/;
const ROOM_KEY = /^[A-Za-z0-9_-]{43}$/;

/** Email layouts by bank. SCB Easy: "จาก: KBANK / xxxxxx0377" and "จำนวน (บาท): 1,000.00". */
const LAYOUTS = [
    {
        bank: 'SCB',
        subject: /คุณได้รับเงิน/,
        amount: /จำนวน\s*\(บาท\)\s*:\s*([0-9][0-9,]*\.[0-9]{2})/,
        from: /จาก\s*:\s*([A-Z]{2,12})\b/,
    },
];

/** `{amount, from}` from a money-received email (`amount` as written, like "1,000.00"; `from` the payer's bank code,
 *  or '' when the email has none), or null when it is not one. */
export function parse_bank_email(subject, body) {
    if (typeof subject !== 'string' || typeof body !== 'string') return null;
    for (const layout of LAYOUTS) {
        if (!layout.subject.test(subject)) continue;
        const amount = body.match(layout.amount)?.[1];
        if (!amount || Number(amount.replace(/,/g, '')) <= 0) continue;
        return { amount, from: body.match(layout.from)?.[1] ?? '' };
    }
    return null;
}

/** The Apps Script's nightly summary request (`{key}`, plan 006 T1), or null. */
export function parse_summary_request(text) {
    if (typeof text !== 'string' || text.length > MAX_TIP_REQUEST) return null;
    try {
        const msg = JSON.parse(text);
        return msg && typeof msg.key === 'string' && ROOM_KEY.test(msg.key) ? { key: msg.key } : null;
    } catch {
        return null;
    }
}

/** The Apps Script's request (`{key, id, subject, body}`), or null. */
export function parse_tip_request(text) {
    if (typeof text !== 'string' || text.length > MAX_TIP_REQUEST) return null;
    let msg;
    try {
        msg = JSON.parse(text);
    } catch {
        return null;
    }
    if (!msg || typeof msg !== 'object' || Array.isArray(msg)) return null;
    const { key, id, subject, body } = msg;
    if (typeof key !== 'string' || !ROOM_KEY.test(key)) return null;
    if (typeof id !== 'string' || !MESSAGE_ID.test(id)) return null;
    if (typeof subject !== 'string' || typeof body !== 'string') return null;
    return { key, id, subject, body };
}

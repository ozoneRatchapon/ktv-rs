// Band tip backdrop (/tip.html): a big PromptPay QR with the band's name and a message over a slow moving background,
// for a screen behind a live band. The QR is Rust (tipqr/, built to /tipqr.wasm). The number, name and message stay
// in this browser (localStorage); nothing is sent anywhere. Optional thank-you: the owner's Google Apps Script posts
// their bank's money-received emails to /api/tip (worker/tip.js) and the Worker passes the amount to this screen.
// Plain script, like the other static pages.
'use strict';

const STORE = 'ktv.tip_board';
/** `promptpay_check` codes (tipqr/src/types.rs `RecipientError::code`). */
const ERRORS = {
    1: 'Type a PromptPay number.',
    2: 'Use only digits, spaces and dashes.',
    3: 'Use a mobile number (10 digits), a national ID (13 digits) or an e-wallet ID (15 digits).',
};
const DEFAULT_MESSAGE = 'ขอบคุณที่ร่วมสนับสนุน · Thank you for the support';
/** Controls and the cursor hide after this long without a mouse move or touch. */
const IDLE_MS = 3000;

/** `promptpay(number)` over an instantiated `tipqr.wasm`: `{svg}` (the QR's `<svg>` markup) or `{error}` (a code in ERRORS). */
function wasm_promptpay(wasm) {
    return (number) => {
        const bytes = new TextEncoder().encode(number);
        const len = Math.max(bytes.length, 1);
        const input = wasm.text_buffer(len);
        new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes);
        const size = wasm.text_buffer(4);
        try {
            const error = wasm.promptpay_check(input, bytes.length);
            if (error) return { error };
            const out = wasm.promptpay_svg(input, bytes.length, size);
            const count = new DataView(wasm.memory.buffer).getUint32(size, true);
            const svg = new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, out, count));
            wasm.release_text(out, count);
            return { svg };
        } finally {
            wasm.release_text(input, len);
            wasm.release_text(size, 4);
        }
    };
}

/** The last 4 digits, so the band can check the number on screen without showing all of it. */
function masked(number) {
    const digits = String(number).replace(/\D/g, '');
    return digits.length < 4 ? '' : `···${digits.slice(-4)}`;
}

/** Saved settings, or the empty ones when there are none or they cannot be read. */
function parse_settings(text) {
    const empty = { number: '', band: '', message: DEFAULT_MESSAGE };
    try {
        const saved = JSON.parse(text ?? 'null');
        if (!saved || typeof saved !== 'object') return empty;
        const pick = (key) => (typeof saved[key] === 'string' ? saved[key] : empty[key]);
        return { number: pick('number'), band: pick('band'), message: pick('message') };
    } catch {
        return empty;
    }
}

/** This backdrop's secret for the tip thank-you, kept apart from the settings: only it and the owner's Apps Script
 *  know it, and the Worker lets only its holder post tips to the screen. */
const KEY_STORE = 'ktv.tip_key';
const KEY = /^[A-Za-z0-9_-]{43}$/;
/** How long one thank-you stays on screen; tips that arrive meanwhile wait their turn. */
const THANKS_MS = 9000;
/** Reconnect delays for the tip socket, longest last (stage Wi-Fi comes and goes). */
const RETRY_MS = [1000, 3000, 10000, 30000];

const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

/** 32 random bytes as 43 base64url characters (the room key shape of worker/protocol.js). */
function new_key() {
    return base64url(crypto.getRandomValues(new Uint8Array(32)));
}

/** The room a key listens in: as `room_of` in worker/protocol.js. */
async function room_of(key) {
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
    return base64url(new Uint8Array(digest)).slice(0, 22);
}

/** "1,000.00" → "฿1,000"; "100.50" → "฿100.50". */
function baht(amount) {
    return `฿${String(amount).replace(/\.00$/, '')}`;
}

/** The Google Apps Script the owner pastes at script.google.com, signed in as the Gmail that gets the bank's emails:
 *  every minute it sends new money-received emails (at most 15 minutes old) to this site, which shows a thank-you
 *  on the backdrop. */
function apps_script(origin, key) {
    return `// KTV-RS tip thank-you: when SCB Easy emails "you received money" (PromptPay),
// the band backdrop at ${origin}/tip shows "thank you" with the amount.
// Setup: paste this into a new project at https://script.google.com (signed in as the Gmail that gets the
// SCB emails), choose "setup" at the top and press Run, then allow access. It checks every minute.
// The key below lets this script post to your screen: keep it private. Make a new one on the page to revoke it.
const KTV_URL = '${origin}/api/tip';
const KTV_KEY = '${key}';
const QUERY = 'from:scbeasynet@scb.co.th newer_than:1d';
const MAX_AGE_MS = 15 * 60 * 1000;

function setup() {
  for (const trigger of ScriptApp.getProjectTriggers()) {
    if (trigger.getHandlerFunction() === 'check_tips') ScriptApp.deleteTrigger(trigger);
  }
  ScriptApp.newTrigger('check_tips').timeBased().everyMinutes(1).create();
  check_tips();
}

function check_tips() {
  const props = PropertiesService.getScriptProperties();
  const seen = JSON.parse(props.getProperty('seen') || '[]');
  const now = Date.now();
  for (const thread of GmailApp.search(QUERY, 0, 20)) {
    for (const message of thread.getMessages()) {
      const id = message.getId();
      if (seen.includes(id)) continue;
      seen.push(id);
      if (now - message.getDate().getTime() > MAX_AGE_MS) continue;
      const answer = UrlFetchApp.fetch(KTV_URL, {
        method: 'post',
        contentType: 'application/json',
        muteHttpExceptions: true,
        payload: JSON.stringify({ key: KTV_KEY, id: id, subject: message.getSubject(), body: message.getPlainBody() }),
      });
      console.log(message.getSubject() + ' -> ' + answer.getResponseCode() + ' ' + answer.getContentText());
    }
  }
  props.setProperty('seen', JSON.stringify(seen.slice(-300)));
}
`;
}

function main() {
    const $ = (id) => document.getElementById(id);
    const [setup, board, form, error] = [$('setup'), $('board'), $('setup_form'), $('setup_error')];
    let promptpay = null;
    let wake = null;
    let idle_timer = 0;

    const keep_awake = async () => {
        if (board.hidden || document.visibilityState !== 'visible' || !navigator.wakeLock) return;
        try {
            wake = await navigator.wakeLock.request('screen');
        } catch {
            wake = null;
        }
    };
    const poke = () => {
        document.body.classList.remove('idle');
        clearTimeout(idle_timer);
        idle_timer = setTimeout(() => document.body.classList.add('idle'), IDLE_MS);
    };

    const show_setup = (settings) => {
        $('number').value = settings.number;
        $('band').value = settings.band;
        $('message').value = settings.message;
        board.hidden = true;
        setup.hidden = false;
        document.body.classList.remove('idle');
        wake?.release();
        wake = null;
    };
    const show_board = (settings) => {
        const { svg, error: code } = promptpay(settings.number);
        if (code) return ERRORS[code];
        $('qr').innerHTML = svg;
        $('board_band').textContent = settings.band;
        $('board_band').hidden = !settings.band;
        $('board_message').textContent = settings.message;
        $('board_message').hidden = !settings.message;
        $('board_number').textContent = masked(settings.number);
        setup.hidden = true;
        board.hidden = false;
        poke();
        keep_awake();
        return '';
    };

    form.addEventListener('submit', (event) => {
        event.preventDefault();
        if (!promptpay) return;
        const settings = { number: $('number').value.trim(), band: $('band').value.trim(), message: $('message').value.trim() };
        const problem = show_board(settings);
        error.textContent = problem;
        if (!problem) localStorage.setItem(STORE, JSON.stringify(settings));
    });
    $('edit').addEventListener('click', () => show_setup(parse_settings(localStorage.getItem(STORE))));
    $('fullscreen').addEventListener('click', () => {
        if (document.fullscreenElement) document.exitFullscreen();
        else document.documentElement.requestFullscreen?.().catch(() => {});
    });
    for (const name of ['mousemove', 'pointerdown', 'keydown']) document.addEventListener(name, () => !board.hidden && poke());
    document.addEventListener('visibilitychange', keep_awake);

    // Tip thank-you: the Apps Script posts bank emails to /api/tip with this key; the Worker sends them here
    let key = localStorage.getItem(KEY_STORE) ?? '';
    if (!KEY.test(key)) {
        key = new_key();
        localStorage.setItem(KEY_STORE, key);
    }
    const thanks = [];
    const seen = new Set();
    let thanking = false;
    const next_thanks = () => {
        if (thanking || thanks.length === 0) return;
        const tip = thanks.shift();
        thanking = true;
        $('thanks_amount').textContent = baht(tip.amount);
        $('thanks_from').textContent = tip.from ? `จาก ${tip.from}` : '';
        $('thanks').hidden = false;
        setTimeout(() => {
            $('thanks').hidden = true;
            thanking = false;
            setTimeout(next_thanks, 500);
        }, THANKS_MS);
    };
    let socket = null;
    let tries = 0;
    const connect = async () => {
        const room = await room_of(key);
        const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/room/${room}?role=board`);
        socket = ws;
        ws.addEventListener('open', () => {
            tries = 0;
            $('live').hidden = false;
        });
        ws.addEventListener('message', (event) => {
            let tip;
            try {
                tip = JSON.parse(event.data);
            } catch {
                return;
            }
            if (tip?.t !== 'tip' || typeof tip.amount !== 'string' || typeof tip.id !== 'string' || seen.has(tip.id)) return;
            seen.add(tip.id);
            thanks.push({ amount: tip.amount, from: typeof tip.from === 'string' ? tip.from : '' });
            next_thanks();
        });
        ws.addEventListener('close', () => {
            $('live').hidden = true;
            if (socket !== ws) return;
            setTimeout(connect, RETRY_MS[Math.min(tries++, RETRY_MS.length - 1)]);
        });
    };
    const show_script = () => {
        $('script').value = apps_script(location.origin, key);
    };
    $('copy_script').addEventListener('click', async () => {
        $('script').select();
        const done = await navigator.clipboard?.writeText($('script').value).then(() => true, () => false);
        $('copy_script').textContent = done ? 'Copied ✓' : 'Select all and copy';
    });
    $('new_key').addEventListener('click', () => {
        key = new_key();
        localStorage.setItem(KEY_STORE, key);
        show_script();
        $('copy_script').textContent = 'Copy the script';
        const old = socket;
        socket = null;
        old?.close();
        connect();
    });
    show_script();
    connect();

    const settings = parse_settings(localStorage.getItem(STORE));
    show_setup(settings);
    WebAssembly.instantiateStreaming(fetch('/tipqr.wasm'))
        .then(({ instance }) => {
            promptpay = wasm_promptpay(instance.exports);
            $('show').disabled = false;
            if (settings.number) show_board(settings);
        })
        .catch(() => {
            error.textContent = 'The QR maker did not load. Reload the page.';
        });
    // Offline copy (public/tip_sw.js): a reload with the venue's network down still shows the QR
    navigator.serviceWorker
        ?.register('/tip_sw.js', { scope: '/tip' })
        .then(() => navigator.serviceWorker.ready)
        .then(() => {
            $('offline').hidden = false;
        })
        .catch(() => {});
}

if (typeof module !== 'undefined') {
    module.exports = { DEFAULT_MESSAGE, ERRORS, KEY, STORE, apps_script, baht, masked, new_key, parse_settings, room_of, wasm_promptpay };
} else {
    main();
}

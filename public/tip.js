// Band tip backdrop (/tip.html): a big PromptPay QR with the band's name and a message over a slow moving background,
// for a screen behind a live band. The QR is Rust (tipqr/, built to /tipqr.wasm). The number, name and message stay
// in this browser (localStorage); nothing is sent anywhere. Plain script, like the other static pages.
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
    module.exports = { DEFAULT_MESSAGE, ERRORS, STORE, masked, parse_settings, wasm_promptpay };
} else {
    main();
}

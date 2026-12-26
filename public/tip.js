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

/** Runs `make(input, len, out_len)` of `tipqr.wasm` (`promptpay_svg` or `text_svg`) on `text`: `{svg}`, or
 *  `{error}` (a code in ERRORS, from `check` when given; 3 when the wasm made nothing). */
function wasm_svg(wasm, make, check) {
    return (text) => {
        const bytes = new TextEncoder().encode(text);
        const len = Math.max(bytes.length, 1);
        const input = wasm.text_buffer(len);
        new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes);
        const size = wasm.text_buffer(4);
        try {
            const error = check?.(input, bytes.length);
            if (error) return { error };
            const out = make(input, bytes.length, size);
            if (!out) return { error: 3 };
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

/** `promptpay(number)` over an instantiated `tipqr.wasm`: `{svg}` (the QR's `<svg>` markup) or `{error}` (a code in ERRORS). */
const wasm_promptpay = (wasm) => wasm_svg(wasm, wasm.promptpay_svg, wasm.promptpay_check);
/** `qr(text)`: any link as a QR `{svg}`. */
const wasm_text_qr = (wasm) => wasm_svg(wasm, wasm.text_svg);

/** The last 4 digits, so the band can check the number on screen without showing all of it. */
function masked(number) {
    const digits = String(number).replace(/\D/g, '');
    return digits.length < 4 ? '' : `···${digits.slice(-4)}`;
}

/** Saved settings, or the empty ones when there are none or they cannot be read. `names`: show the "leave your
 *  name" QR (on unless turned off); `voice`: say the thank-you out loud (on unless turned off). */
function parse_settings(text) {
    const empty = { number: '', band: '', message: DEFAULT_MESSAGE, names: true, messages: true, voice: true, blocked: '' };
    try {
        const saved = JSON.parse(text ?? 'null');
        if (!saved || typeof saved !== 'object') return empty;
        const pick = (key) => (typeof saved[key] === 'string' ? saved[key] : empty[key]);
        return {
            number: pick('number'), band: pick('band'), message: pick('message'), names: saved.names !== false, messages: saved.messages !== false,
            voice: saved.voice !== false, blocked: pick('blocked'),
        };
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
/** A spoken thank-you that never ends (a stuck voice) stops holding the queue after this. */
const SPEAK_MAX_MS = 30000;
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

/** Link that sets up another screen the same way, key included (so it gets the thank-yous too): `/tip#setup=…`.
 *  A fragment never reaches the server. */
function share_link(origin, settings, key) {
    const data = { n: settings.number, b: settings.band, m: settings.message, q: settings.names, w: settings.messages, v: settings.voice, x: settings.blocked, k: key };
    return `${origin}/tip#setup=${base64url(new TextEncoder().encode(JSON.stringify(data)))}`;
}

/** `{settings, key}` from a `share_link` fragment, or null. */
function parse_share(hash) {
    const code = String(hash ?? '').match(/^#setup=([A-Za-z0-9_-]+)$/)?.[1];
    if (!code) return null;
    try {
        const bytes = Uint8Array.from(atob(code.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
        const data = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
        if (!data || typeof data.n !== 'string' || typeof data.k !== 'string' || !KEY.test(data.k)) return null;
        const text = (value) => (typeof value === 'string' ? value : '');
        return { settings: { number: data.n, band: text(data.b), message: text(data.m), names: data.q !== false, messages: data.w !== false, voice: data.v !== false, blocked: text(data.x) }, key: data.k };
    } catch {
        return null;
    }
}

/** The payer's page for this screen: its room (where names go) and the PromptPay number and band name (to show
 *  the payer a QR with their amount filled in). All of it is public: the big QR has the number too. */
function note_link(origin, room, settings) {
    const params = new URLSearchParams({ r: room, n: settings.number.replace(/\D/g, '') });
    if (settings.band) params.set('b', settings.band);
    return `${origin}/tipnote#${params}`;
}

/** "ขอบคุณ คุณเอ 🎉", or the plain thank-you without a name. */
function thanks_title(name) {
    if (!name) return 'ขอบคุณสำหรับทิป 🎉';
    return `ขอบคุณ ${name.startsWith('คุณ') ? name : `คุณ${name}`} 🎉`;
}

/** "1,000.00" → "฿1,000"; "100.50" → "฿100.50". */
function baht(amount) {
    return `฿${String(amount).replace(/\.00$/, '')}`;
}

/** The tip summary (`{tips: [{at, amount, from, name, message}], total}` from the room, total in satang) as text to
 *  paste in a chat or a sheet: one tip per line, tab-separated, then the total. `time_of` formats a timestamp. */
function summary_text(summary, time_of) {
    const lines = summary.tips.map((t) => [time_of(t.at), baht(t.amount), t.name, t.message, t.from].join('\t'));
    return [...lines, `รวม · Total\t${baht_total(summary.total)}\t${summary.tips.length} tips`].join('\n');
}

/** Satang as "฿1,234.50" ("฿1,234" when whole). */
function baht_total(cents) {
    return `฿${(cents / 100).toLocaleString('en-US', { maximumFractionDigits: 2, minimumFractionDigits: cents % 100 ? 2 : 0 })}`;
}

// What a payer types goes on the stage screen and out of the PA unchecked, so the screen leaves out a name or a
// message with a swear word, a link or a phone number (the band's summary still has everything). Thai has no
// spaces, so Thai words are matched anywhere in the text (only words that are not also nicknames or parts of
// everyday words); English words must start a word ("Ashita" is fine, "shitty" is not).
const BLOCKED_TH = ['ควย', 'เหี้ย', 'เหี่ย', 'สัส', 'ไอ้สัด', 'ไอสัด', 'อีสัด', 'เย็ด', 'แตด', 'จัญไร', 'ระยำ', 'ชาติหมา', 'ส้นตีน', 'หน้าหี', 'อีดอก', 'ไอ้สัตว์', 'อีสัตว์', 'พ่อมึงตาย', 'แม่มึงตาย', 'กะหรี่', 'อีตัว', 'เงี่ยน', 'โคตรพ่อ', 'โคตรแม่'];
const BLOCKED_EN = ['fuck', 'fck', 'shit', 'bitch', 'cunt', 'asshole', 'bastard', 'slut', 'whore', 'nigger', 'nigga', 'porn'];
/** Everyday Thai words that contain a blocked one: taken out before matching. */
const INNOCENT = ['สัสดี'];
const SPAM = /https?:|www\.|\.(com|net|org|co|io|me|th|ly)\b|line\.me|@[a-z0-9_]{3,}|\d[\d\s-]{8,}\d/i;

/** Thai text as the filter reads it: compatibility forms, no spaces, punctuation, symbols or zero-width marks (so
 *  "ค ว ย" and "ค.ว.ย" are caught). */
function thai_key(text) {
    return String(text).normalize('NFKC').replace(/[\s\p{P}\p{S}\p{Cf}]+/gu, '');
}

/** True when `text` may go on the stage: no blocked word (built-in or the band's own, comma-separated
 *  `extra`, matched like the Thai list), no link, no phone number. */
function stage_ok(text, extra = '') {
    if (!text) return true;
    if (SPAM.test(text)) return false;
    let key = thai_key(text);
    for (const word of INNOCENT) key = key.replaceAll(word, ' ');
    const own = String(extra).split(/[,\n]/).map((w) => thai_key(w.trim()).toLowerCase()).filter(Boolean);
    if ([...BLOCKED_TH, ...own].some((word) => key.toLowerCase().includes(word))) return false;
    // "f.u.c.k" → "fuck": marks between letters go, then a blocked word must start a word
    const latin = String(text).normalize('NFKC').toLowerCase().replace(/(?<=\p{L})[.\-_*'’]+(?=\p{L})/gu, '');
    return !BLOCKED_EN.some((word) => new RegExp(`(^|[^a-z])${word}`).test(latin));
}

/** An amount as the bank wrote it ("1,000.00", "100.37") read out in Thai: "1000 บาท", "100 บาท 37 สตางค์". */
function spoken_amount(amount) {
    const [whole, satang = ''] = String(amount).replace(/,/g, '').split('.');
    const cents = Number(satang.padEnd(2, '0').slice(0, 2));
    return cents ? `${Number(whole)} บาท ${cents} สตางค์` : `${Number(whole)} บาท`;
}

/** What the backdrop says for a tip: the name and message when the payer left them (`with_message` off: the name
 *  only), else just the amount. */
function spoken_thanks(tip, with_message) {
    const amount = spoken_amount(tip.amount);
    if (!tip.name) return `ขอบคุณสำหรับทิป ${amount}`;
    const said = with_message && tip.message ? ` ${tip.name} บอกว่า ${tip.message}` : '';
    return `ขอบคุณ ${tip.name} สำหรับทิป ${amount}${said}`;
}

/** The Google Apps Script the owner pastes at script.google.com, signed in as the Gmail that gets the bank's emails:
 *  every minute it sends new money-received emails (at most 15 minutes old) to this site, which shows a thank-you
 *  on the backdrop; every morning at MAIL_HOUR (Bangkok) it mails the band the night's tips with names and messages
 *  (`/api/tip_summary`), when there were new ones. */
function apps_script(origin, key) {
    return `// KTV-RS tip thank-you: when SCB Easy emails "you received money" (PromptPay),
// the band backdrop at ${origin}/tip shows "thank you" with the amount.
// Setup: paste this into a new project at https://script.google.com (signed in as the Gmail that gets the
// SCB emails), choose "setup" at the top and press Run, then allow access. It checks every minute.
// Every morning at 04:00 it also emails this Gmail the night's tips (time, amount, name, message, total).
// The key below lets this script post to your screen: keep it private. Make a new one on the page to revoke it.
const KTV_URL = '${origin}/api/tip';
const KTV_SUMMARY_URL = '${origin}/api/tip_summary';
const MAIL_HOUR = 4;
const KTV_KEY = '${key}';
const QUERY = 'from:scbeasynet@scb.co.th newer_than:1d';
const MAX_AGE_MS = 15 * 60 * 1000;

function setup() {
  for (const trigger of ScriptApp.getProjectTriggers()) {
    const handler = trigger.getHandlerFunction();
    if (handler === 'check_tips' || handler === 'mail_summary') ScriptApp.deleteTrigger(trigger);
  }
  ScriptApp.newTrigger('check_tips').timeBased().everyMinutes(1).create();
  ScriptApp.newTrigger('mail_summary').timeBased().atHour(MAIL_HOUR).everyDays(1).inTimezone('Asia/Bangkok').create();
  check_tips();
}

// The tips since the last email (the site keeps 3 days of them), mailed to this Gmail. Run it by hand any time.
function mail_summary() {
  const props = PropertiesService.getScriptProperties();
  const since = Number(props.getProperty('mailed_until') || 0);
  const answer = UrlFetchApp.fetch(KTV_SUMMARY_URL, {
    method: 'post',
    contentType: 'application/json',
    muteHttpExceptions: true,
    payload: JSON.stringify({ key: KTV_KEY }),
  });
  if (answer.getResponseCode() !== 200) return console.log('summary -> ' + answer.getResponseCode());
  const tips = JSON.parse(answer.getContentText()).tips.filter(function (t) { return t.at > since; }).reverse();
  if (tips.length === 0) return console.log('no new tips');
  let total = 0;
  const lines = tips.map(function (t) {
    total += Math.round(Number(String(t.amount).replace(/,/g, '')) * 100);
    const when = Utilities.formatDate(new Date(t.at), 'Asia/Bangkok', 'd MMM HH:mm');
    return [when, '฿' + t.amount, t.name || '-', t.message ? '"' + t.message + '"' : '', t.from].join('  ');
  });
  const sum = '฿' + (total / 100).toLocaleString('en-US', { maximumFractionDigits: 2 });
  const body = 'รวม · Total ' + sum + ' (' + tips.length + ' tips)\\n\\n' + lines.join('\\n') +
    '\\n\\nFrom the SCB emails the screen got: check the total against your bank app.';
  GmailApp.sendEmail(Session.getEffectiveUser().getEmail(), 'สรุปทิป · Tips ' + sum, body);
  props.setProperty('mailed_until', String(tips[tips.length - 1].at));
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
    let text_qr = null;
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
        $('names').checked = settings.names;
        $('messages').checked = settings.messages;
        $('voice').checked = settings.voice;
        $('blocked').value = settings.blocked;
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
        $('note_card').hidden = !settings.names;
        document.body.classList.toggle('with-names', settings.names);
        if (settings.names) room_of(key).then((room) => {
            $('note_qr').innerHTML = text_qr(note_link(location.origin, room, settings)).svg ?? '';
        });
        setup.hidden = true;
        board.hidden = false;
        // Opened by a reload (no tap yet): the browser may not let it speak until someone taps
        $('sound_hint').hidden = !(settings.voice && 'speechSynthesis' in globalThis && navigator.userActivation && !navigator.userActivation.hasBeenActive);
        poke();
        keep_awake();
        return '';
    };

    const form_settings = () => ({
        number: $('number').value.trim(), band: $('band').value.trim(), message: $('message').value.trim(), names: $('names').checked,
        messages: $('messages').checked, voice: $('voice').checked, blocked: $('blocked').value.trim(),
    });
    form.addEventListener('submit', (event) => {
        event.preventDefault();
        if (!promptpay) return;
        const settings = form_settings();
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

    // A share link from another screen (`share_link`): take its settings and key, then drop it from the address bar
    const shared = parse_share(location.hash);
    if (shared) {
        localStorage.setItem(STORE, JSON.stringify(shared.settings));
        localStorage.setItem(KEY_STORE, shared.key);
    }
    if (location.hash) history.replaceState(null, '', location.pathname + location.search);

    // Tip thank-you: the Apps Script posts bank emails to /api/tip with this key; the Worker sends them here
    let key = localStorage.getItem(KEY_STORE) ?? '';
    if (!KEY.test(key)) {
        key = new_key();
        localStorage.setItem(KEY_STORE, key);
    }
    const thanks = [];
    const seen = new Set();
    // Spoken thank-you (speechSynthesis, a Thai voice when the device has one). A browser that opened the backdrop
    // without a tap (a reload) may refuse to speak until someone taps the screen: a hint says so.
    const thai_voice = () => speechSynthesis.getVoices().find((v) => v.lang.toLowerCase().replace('_', '-').startsWith('th'));
    const speak = (text) => new Promise((resolve) => {
        if (!('speechSynthesis' in globalThis)) return resolve();
        const utterance = new SpeechSynthesisUtterance(text);
        utterance.lang = 'th-TH';
        utterance.rate = 0.95;
        const voice = thai_voice();
        if (voice) utterance.voice = voice;
        const done = setTimeout(resolve, SPEAK_MAX_MS);
        utterance.onend = () => (clearTimeout(done), resolve());
        utterance.onerror = (event) => {
            if (event.error === 'not-allowed') $('sound_hint').hidden = false;
            clearTimeout(done);
            resolve();
        };
        speechSynthesis.speak(utterance);
    });
    document.addEventListener('pointerdown', () => {
        if ($('sound_hint').hidden) return;
        $('sound_hint').hidden = true;
        speechSynthesis.speak(new SpeechSynthesisUtterance(''));
    });
    let thanking = false;
    // "ขอบคุณ: เอ · บี": the last names thanked (the room keeps them, so a reloaded screen gets them back)
    const show_wall = (all) => {
        const names = all.filter((name) => stage_ok(name, parse_settings(localStorage.getItem(STORE)).blocked));
        $('wall_names').textContent = names.join(' · ');
        $('wall').hidden = names.length === 0;
    };
    let wall = [];
    // Set up with the summary panel below (the socket's messages reach it through these)
    let show_summary = () => {};
    let ask_more = () => {};
    const next_thanks = () => {
        if (thanking || thanks.length === 0) return;
        const sent = thanks.shift();
        thanking = true;
        const settings_now = parse_settings(localStorage.getItem(STORE));
        // A name or message the filter stops is left out here and in the voice: the thank-you still shows the amount
        const tip = { ...sent, name: stage_ok(sent.name, settings_now.blocked) ? sent.name : '' };
        $('thanks_title').textContent = thanks_title(tip.name);
        $('thanks_amount').textContent = baht(tip.amount);
        const message = settings_now.messages && stage_ok(tip.message, settings_now.blocked) ? tip.message : '';
        $('thanks_message').textContent = message ? `“${message}”` : '';
        $('thanks_message').hidden = !message;
        if (tip.name) {
            wall = [tip.name, ...wall.filter((n) => n !== tip.name)].slice(0, 8);
            show_wall(wall);
        }
        $('thanks_from').textContent = tip.from ? `จาก ${tip.from}` : '';
        $('thanks').hidden = false;
        // The card stays up for THANKS_MS, or until the voice has finished when it talks longer
        const spoken = settings_now.voice ? speak(spoken_thanks({ ...tip, message }, true)) : null;
        Promise.all([new Promise((resolve) => setTimeout(resolve, THANKS_MS)), spoken]).then(() => {
            $('thanks').hidden = true;
            thanking = false;
            setTimeout(next_thanks, 500);
        });
    };
    let socket = null;
    let tries = 0;
    const connect = async () => {
        const room = await room_of(key);
        const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/room/${room}?role=board`);
        socket = ws;
        ws.addEventListener('open', () => {
            tries = 0;
            // Prove the key (worker/room.js `from_board`): the room id is public in the name QR, the key is not
            ws.send(JSON.stringify({ t: 'hello', key }));
            $('live').hidden = false;
        });
        ws.addEventListener('message', (event) => {
            let msg;
            try {
                msg = JSON.parse(event.data);
            } catch {
                return;
            }
            if (msg?.t === 'wall' && Array.isArray(msg.names)) {
                wall = msg.names.filter((n) => typeof n === 'string').slice(0, 8);
                show_wall(wall);
                return;
            }
            if (msg?.t === 'summary' && Array.isArray(msg.tips) && Number.isFinite(msg.total)) {
                show_summary({ tips: msg.tips.filter((t) => t && typeof t.amount === 'string' && Number.isFinite(t.at)), total: msg.total });
                return;
            }
            if (msg?.t !== 'tip' || typeof msg.id !== 'string' || typeof msg.amount !== 'string' || seen.has(msg.id)) return;
            seen.add(msg.id);
            const text = (value) => (typeof value === 'string' ? value : '');
            // The room paired the tip with its payer's name (worker/tip_pairs.js)
            ask_more();
            thanks.push({ amount: msg.amount, from: text(msg.from), name: text(msg.name), message: text(msg.message) });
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
        if ($('share').open) show_share();
        $('copy_script').textContent = 'Copy the script';
        const old = socket;
        socket = null;
        old?.close();
        connect();
    });
    show_script();
    connect();
    // Two presses: the summary goes too, and after a show that is the band's only list of who gave what
    let clear_armed = false;
    let clear_reset = 0;
    $('clear_tips').addEventListener('click', () => {
        clearTimeout(clear_reset);
        let text = 'Press again: clears the summary too';
        if (clear_armed) {
            const open = socket?.readyState === WebSocket.OPEN;
            if (open) socket.send(JSON.stringify({ t: 'clear' }));
            text = open ? 'Cleared ✓' : 'Not connected: try again';
        }
        clear_armed = !clear_armed;
        $('clear_tips').textContent = text;
        clear_reset = setTimeout(() => {
            clear_armed = false;
            $('clear_tips').textContent = 'Clear test tips';
        }, 4000);
    });
    // "Tips (last 3 days)": asked from the room when opened, and again whenever a tip comes in while it is open
    let summary = { tips: [], total: 0 };
    const time_of = (at) => new Date(at).toLocaleString('th-TH', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
    const ask_summary = () => {
        if ($('summary').open && socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify({ t: 'summary' }));
    };
    show_summary = (next) => {
        summary = next;
        $('summary_total').textContent = `รวม · Total ${baht_total(summary.total)} (${summary.tips.length} tips)`;
        $('summary_list').replaceChildren(...summary.tips.map((t) => {
            const li = document.createElement('li');
            const part = (cls, text) => {
                const span = document.createElement('span');
                span.className = cls;
                span.textContent = text;
                return span;
            };
            li.append(part('muted', time_of(t.at)), part('amount', baht(t.amount)), part('name', t.name || '—'), part('muted', t.from));
            if (t.message) li.append(part('said', `“${t.message}”`));
            return li;
        }));
    };
    ask_more = ask_summary;
    $('summary').addEventListener('toggle', ask_summary);
    $('copy_summary').addEventListener('click', async () => {
        const text = summary_text(summary, time_of);
        const done = await navigator.clipboard?.writeText(text).then(() => true, () => false);
        $('copy_summary').textContent = done ? 'Copied ✓' : 'Copy blocked: select the list';
    });

    // "Use on another screen": the same settings and key as a link and a QR (only for the band: it holds the key)
    const show_share = () => {
        const link = share_link(location.origin, form_settings(), key);
        $('share_link').value = link;
        $('share_qr').innerHTML = text_qr?.(link).svg ?? '';
    };
    $('share').addEventListener('toggle', () => $('share').open && show_share());
    form.addEventListener('input', () => $('share').open && show_share());
    $('copy_share').addEventListener('click', async () => {
        $('share_link').select();
        const done = await navigator.clipboard?.writeText($('share_link').value).then(() => true, () => false);
        $('copy_share').textContent = done ? 'Copied ✓' : 'Select all and copy';
    });

    const settings = parse_settings(localStorage.getItem(STORE));
    show_setup(settings);
    WebAssembly.instantiateStreaming(fetch('/tipqr.wasm'))
        .then(({ instance }) => {
            promptpay = wasm_promptpay(instance.exports);
            text_qr = wasm_text_qr(instance.exports);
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
    module.exports = {
        DEFAULT_MESSAGE, ERRORS, KEY, STORE, apps_script, baht, baht_total, masked, new_key, spoken_amount, spoken_thanks, stage_ok, note_link, parse_settings, parse_share, room_of, share_link,
        summary_text, thanks_title, wasm_promptpay, wasm_svg, wasm_text_qr,
    };
} else if (document.getElementById('board')) {
    // The payer's page (public/tipnote.html) loads this file too, for the QR glue only
    main();
}

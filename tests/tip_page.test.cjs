// Tests for the band tip backdrop (public/tip.js) over the Rust WebAssembly build of `tipqr/`.
// Build it first: cargo build --release --target wasm32-unknown-unknown --manifest-path tipqr/Cargo.toml
// Run: node --test tests/tip_page.test.cjs (TIPQR_WASM=<path> to use another build)
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { DEFAULT_MESSAGE, ERRORS, masked, parse_settings, wasm_promptpay, wasm_text_qr } = require('../public/tip.js');

function wasm_path() {
    if (process.env.TIPQR_WASM) return process.env.TIPQR_WASM;
    const manifest = path.join(__dirname, '../tipqr/Cargo.toml');
    const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', manifest]));
    return path.join(meta.target_directory, 'wasm32-unknown-unknown/release/ktv_tipqr.wasm');
}

const wasm = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(wasm_path()))).exports;
const promptpay = wasm_promptpay(wasm);

test('a mobile number gives a square QR svg', () => {
    const { svg, error } = promptpay('081-234-5678');
    assert.equal(error, undefined);
    const [, size] = svg.match(/viewBox="0 0 (\d+) \1"/);
    assert.ok([37, 41].includes(Number(size)), size);
    assert.match(svg, /<path d="M4 4h1v1h-1z/);
    assert.ok(svg.endsWith('</svg>'));
});

test('the same number typed differently gives the same QR', () => {
    assert.equal(promptpay('0812345678').svg, promptpay('+66 81 234 5678').svg);
    assert.notEqual(promptpay('0812345678').svg, promptpay('0812345679').svg);
});

test('bad numbers come back as an error code the page can explain', () => {
    assert.equal(promptpay('').error, 1);
    assert.equal(promptpay('08x2345678').error, 2);
    assert.equal(promptpay('12345').error, 3);
    for (const code of [1, 2, 3]) assert.ok(ERRORS[code]);
    // Thai text is not digits
    assert.equal(promptpay('เบอร์').error, 2);
});

test('many QRs in a row do not leak or break memory', () => {
    const first = promptpay('0812345678').svg;
    for (let i = 0; i < 2000; i += 1) promptpay(`08123456${String(i % 100).padStart(2, '0')}`);
    assert.equal(promptpay('0812345678').svg, first);
    assert.ok(wasm.memory.buffer.byteLength < 4 * 1024 * 1024, `${wasm.memory.buffer.byteLength}`);
});

test('a link becomes a QR too (the name page and the share link); too long a text makes none', () => {
    const qr = wasm_text_qr(wasm);
    const { svg } = qr('https://ktv.example/tipnote#r=DwBzhbb51LfusnSGBa_hqY');
    assert.match(svg, /^<svg [^>]*viewBox="0 0 (\d+) \1"/);
    assert.equal(qr('x'.repeat(5000)).error, 3);
});

test('only the last 4 digits are shown', () => {
    assert.equal(masked('081-234-5678'), '···5678');
    assert.equal(masked('12'), '');
});

test('settings survive bad or missing storage', () => {
    const empty = { number: '', band: '', message: DEFAULT_MESSAGE, names: true, messages: true, voice: true, blocked: '' };
    assert.deepEqual(parse_settings(null), empty);
    assert.deepEqual(parse_settings('{oops'), empty);
    assert.deepEqual(parse_settings('[1]'), { ...empty });
    assert.deepEqual(parse_settings('{"number":"0812345678","band":"วง","message":"","x":1}'), { number: '0812345678', band: 'วง', message: '', names: true, messages: true, voice: true, blocked: '' });
    assert.equal(parse_settings('{"number":"1","names":false}').names, false);
    assert.deepEqual(parse_settings('{"number":5}'), empty);
});

const sw = require('../public/tip_sw.js');
const ORIGIN = 'https://ktv.example';

test('the offline copy keeps every file the backdrop loads', () => {
    const html = fs.readFileSync(path.join(__dirname, '../public/tip.html'), 'utf8');
    const loaded = [...html.matchAll(/(?:src|href)=["'(]+(\/[^"')]+)/g)].map((m) => m[1]);
    for (const file of loaded) assert.ok(sw.ASSETS.includes(file), `${file} is not kept offline`);
    for (const file of sw.ASSETS.filter((f) => f !== '/tip' && f !== '/tipqr.wasm')) {
        assert.ok(fs.existsSync(path.join(__dirname, '../public', file)), `${file} missing from public/`);
    }
    // tipqr.wasm is built into dist/ by tools/build_web.sh
    assert.match(fs.readFileSync(path.join(__dirname, '../tools/build_web.sh'), 'utf8'), /dist\/tipqr\.wasm/);
});

test('the offline copy answers only the backdrop and its files', () => {
    assert.equal(sw.cache_key(`${ORIGIN}/tip.html`, ORIGIN, 'navigate'), '/tip');
    assert.equal(sw.cache_key(`${ORIGIN}/tip?x=1`, ORIGIN, 'navigate'), '/tip');
    assert.equal(sw.cache_key(`${ORIGIN}/tipqr.wasm`, ORIGIN, 'cors'), '/tipqr.wasm');
    assert.equal(sw.cache_key(`${ORIGIN}/fonts/kanit-700-thai.woff2`, ORIGIN, 'cors'), '/fonts/kanit-700-thai.woff2');
    assert.equal(sw.cache_key(`${ORIGIN}/`, ORIGIN, 'navigate'), null);
    assert.equal(sw.cache_key(`${ORIGIN}/api/room`, ORIGIN, 'cors'), null);
    assert.equal(sw.cache_key(`https://other.example/tip.js`, ORIGIN, 'no-cors'), null);
});

test('the tip summary copies as one tab-separated line per tip, then the total', () => {
    const { baht_total, summary_text } = require('../public/tip.js');
    const summary = { tips: [{ at: 2, amount: '20.37', from: 'KBANK', name: '', message: '' }, { at: 1, amount: '100.00', from: 'SCB', name: 'เอ', message: 'สู้ๆ' }], total: 12037 };
    assert.equal(summary_text(summary, (at) => `t${at}`), 't2\t฿20.37\t\t\tKBANK\nt1\t฿100\tเอ\tสู้ๆ\tSCB\nรวม · Total\t฿120.37\t2 tips');
    assert.equal(baht_total(123400), '฿1,234');
    assert.equal(baht_total(0), '฿0');
});

test('the spoken thank-you: name and message when left, else just the amount, in baht and satang', () => {
    const { parse_settings, parse_share, share_link, spoken_amount, spoken_thanks } = require('../public/tip.js');
    assert.equal(spoken_amount('1,000.00'), '1000 บาท');
    assert.equal(spoken_amount('100.37'), '100 บาท 37 สตางค์');
    assert.equal(spoken_amount('20.5'), '20 บาท 50 สตางค์');
    assert.equal(spoken_thanks({ amount: '100.00', name: '', message: '' }, true), 'ขอบคุณสำหรับทิป 100 บาท');
    assert.equal(spoken_thanks({ amount: '100.00', name: 'คุณเอ', message: 'สู้ๆ' }, true), 'ขอบคุณ คุณเอ สำหรับทิป 100 บาท คุณเอ บอกว่า สู้ๆ');
    assert.equal(spoken_thanks({ amount: '100.00', name: 'คุณเอ', message: 'สู้ๆ' }, false), 'ขอบคุณ คุณเอ สำหรับทิป 100 บาท');
    assert.equal(parse_settings('{"number":"1"}').voice, true);
    assert.equal(parse_settings('{"number":"1","voice":false}').voice, false);
    const settings = { number: '0812345678', band: 'วง', message: '', names: true, messages: true, voice: false };
    assert.equal(parse_share(new URL(share_link('https://x.test', settings, 'A'.repeat(43))).hash).settings.voice, false);
});

test('the stage filter: swear words, links and phone numbers stay off the screen; nicknames and everyday words do not', () => {
    const { stage_ok } = require('../public/tip.js');
    for (const ok of ['', 'คุณเอ', 'สุขสันต์วันคริสต์มาส', 'เพลงเพราะมาก!', 'จิ๋ม', 'หำน้อย', 'Ashita', 'Dickson', 'Essex', 'นายสัสดี', 'โทร 5 นาที', 'ปี 2026']) assert.equal(stage_ok(ok), true, ok);
    for (const bad of ['ควย', 'ค ว ย', 'ค.ว.ย', 'ไอ้เหี้ย', 'fuck you', 'F.U.C.K', 'so shitty', 'line.me/ti/p/abc', 'https://x.example', 'www.spam', 'โทร 081-234-5678', 'follow @someone']) assert.equal(stage_ok(bad), false, bad);
    assert.equal(stage_ok('ชื่อแฟนเก่า มาด้วย', 'แฟนเก่า, คู่แข่ง'), false, "the band's own words");
    assert.equal(stage_ok('สวัสดีครับ', 'แฟนเก่า'), true);
});

// Unit tests for the payer's name on the band backdrop: the Worker's checks (worker/protocol.js), the room's pairing
// of names with bank tips (worker/tip_pairs.js) and the payer's page (public/tipnote.js).
// Run: node --test tests/tip_note.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { MAX_NOTE_MESSAGE, MAX_NOTE_NAME, cents_of, clean_text, parse_board, parse_note, take_token } from '../worker/protocol.js';
import { LOG_MS, MAX_WALL, PAIR_MS, allocate_cents, claim_status, new_tip_state, on_claim, on_tip, tip_summary } from '../worker/tip_pairs.js';

const require = createRequire(import.meta.url);
const tip = require('../public/tip.js');
const note_page = require('../public/tipnote.js');
const ROOM = 'DwBzhbb51LfusnSGBa_hqY';
const note = (fields) => JSON.stringify({ room: ROOM, name: 'คุณสมมติ', message: '', amount: '100', ...fields });

test('amounts: typed or as the bank writes them, in satang', () => {
    assert.equal(cents_of('100'), 10000);
    assert.equal(cents_of('1,000.00'), 100000);
    assert.equal(cents_of('20.5'), 2050);
    assert.equal(cents_of(' 99.99 '), 9999);
    for (const bad of ['', '0', '0.00', '-5', '1e3', '12.345', 'abc', '99999999', null, undefined]) assert.equal(cents_of(bad), null, String(bad));
    for (const a of ['100', '1,000.00', '20.5', '0', 'abc', '12.345']) assert.equal(note_page.cents_typed(a), cents_of(a), `the payer page reads ${a} the same`);
});

test('a note needs a room, a name and an amount; text is cleaned for a big screen', () => {
    assert.deepEqual(parse_note(note({ message: '  เพลงเพราะ  มาก ' })), { room: ROOM, name: 'คุณสมมติ', message: 'เพลงเพราะ มาก', cents: 10000, replaces: '' });
    assert.equal(parse_note(note({ replaces: 'abc123def' })).replaces, 'abc123def');
    assert.equal(parse_note(note({ replaces: '../x' })).replaces, '');
    assert.equal(parse_note(note({ room: 'x' })), null);
    assert.equal(parse_note(note({ name: '   ' })), null);
    assert.equal(parse_note(note({ name: '\u202e\u200b' })), null, 'invisible only');
    assert.equal(parse_note(note({ amount: '0' })), null);
    assert.equal(parse_note(note({ name: 5 })), null);
    assert.equal(parse_note('[1]'), null);
    assert.equal(parse_note('x'.repeat(2000)), null);
    assert.equal(clean_text('a\u202eb\nc\u0000d', 10), 'a b c d');
    assert.equal([...parse_note(note({ name: 'ก'.repeat(90), message: 'ข'.repeat(300) })).name].length, MAX_NOTE_NAME);
    assert.equal([...parse_note(note({ message: 'ข'.repeat(300) })).message].length, MAX_NOTE_MESSAGE);
});

test('a screen joins only with a key-shaped key', () => {
    assert.deepEqual(parse_board(JSON.stringify({ t: 'hello', key: 'A'.repeat(43) })), { t: 'hello', key: 'A'.repeat(43) });
    assert.equal(parse_board(JSON.stringify({ t: 'hello', key: 'short' })), null);
    assert.equal(parse_board(JSON.stringify({ t: 'state' })), null);
    assert.deepEqual(parse_board(JSON.stringify({ t: 'clear', key: 'x' })), { t: 'clear' });
    assert.deepEqual(parse_board(JSON.stringify({ t: 'summary' })), { t: 'summary' });
});

test('the note rate limit takes its own bucket size', () => {
    let bucket = null;
    for (let i = 0; i < 10; i += 1) [, bucket] = take_token(bucket, 0, 10, 6000);
    assert.equal(take_token(bucket, 0, 10, 6000)[0], false);
    assert.equal(take_token(bucket, 6000, 10, 6000)[0], true);
});

test('thank-you title: "คุณ" once, or the plain one', () => {
    assert.equal(tip.thanks_title('เอ'), 'ขอบคุณ คุณเอ 🎉');
    assert.equal(tip.thanks_title('คุณเอ'), 'ขอบคุณ คุณเอ 🎉');
    assert.equal(tip.thanks_title('Alice'), 'ขอบคุณ คุณAlice 🎉');
    assert.equal(tip.thanks_title(''), 'ขอบคุณสำหรับทิป 🎉');
});

test('share link: another screen gets the settings and the key, nothing else', () => {
    const settings = { number: '0812345678', band: 'วงสมมติ', message: 'ขอบคุณ', names: false, messages: false, voice: false, blocked: 'คำ' };
    const link = tip.share_link('https://ktv.example', settings, 'A'.repeat(43));
    assert.ok(link.startsWith('https://ktv.example/tip#setup='), link);
    assert.deepEqual(tip.parse_share(new URL(link).hash), { settings, key: 'A'.repeat(43) });
    for (const bad of ['', '#', '#setup=', '#setup=!!!', '#other=1', `#setup=${btoa('{"n":5}')}`]) assert.equal(tip.parse_share(bad), null, bad);
    const no_key = tip.share_link('https://ktv.example', settings, 'short');
    assert.equal(tip.parse_share(new URL(no_key).hash), null);
});

test('payer page: room, number and band from the QR link; amounts in baht; why satang were added', () => {
    const link = tip.note_link('https://ktv.example', ROOM, { number: '081-234-5678', band: 'วง & เพื่อน' });
    assert.deepEqual(note_page.link_params(new URL(link).hash), { room: ROOM, number: '0812345678', band: 'วง & เพื่อน' });
    assert.equal(note_page.link_params('#r=short').room, '');
    assert.equal(note_page.baht_of(10000), '฿100');
    assert.equal(note_page.baht_of(100037), '฿1,000.37');
    assert.equal(note_page.baht_of(2005), '฿20.05');
    assert.equal(note_page.extra_text(10000, 10000), '');
    assert.match(note_page.extra_text(10000, 10037), /37 สตางค์/);
    assert.match(note_page.problem(429), /Busy/);
});

test('allocate: the typed amount when free, else a few satang more that nobody holds', () => {
    assert.equal(allocate_cents(10000, new Set()), 10000);
    assert.equal(allocate_cents(10000, new Set([10000]), () => 0), 10001);
    assert.equal(allocate_cents(10000, new Set([10000, 10001]), () => 0), 10002);
    const all = new Set([10000, ...Array.from({ length: 99 }, (_, i) => 10001 + i)]);
    assert.equal(allocate_cents(10000, all), null);
});

test('name first: the payer pays the amount handed back, and the tip of exactly that amount is thanked by name', () => {
    const state = new_tip_state();
    const a = on_claim(state, { id: 'a', name: 'เอ', message: 'สู้ๆ', want: 10000 }, 0, () => 0);
    assert.deepEqual([a.claim.cents, a.claim.state, a.show], [10000, 'waiting', null]);
    // A second payer typing the same amount gets satang added
    const b = on_claim(state, { id: 'b', name: 'บี', message: '', want: 10000 }, 1000, () => 0.37);
    assert.equal(b.claim.cents, 10037);
    assert.deepEqual(claim_status(state, 'b', 2000), { state: 'waiting', cents: 10037 });
    // B pays first: only B is named
    assert.deepEqual(on_tip(state, { amount: '100.37', from: 'KBANK', cents: 10037 }, 60_000), { amount: '100.37', from: 'KBANK', name: 'บี', message: '' });
    assert.deepEqual(on_tip(state, { amount: '100.00', from: 'SCB', cents: 10000 }, 70_000), { amount: '100.00', from: 'SCB', name: 'เอ', message: 'สู้ๆ' });
    assert.deepEqual(claim_status(state, 'a', 80_000), { state: 'shown', cents: 10000 });
    assert.deepEqual(state.wall, ['เอ', 'บี']);
    // Someone who never named themselves: thanked without a name
    assert.equal(on_tip(state, { amount: '100.00', from: '', cents: 10000 }, 90_000).name, '');
});

test('going back to fix the amount frees the earlier one: no satang for the same payer', () => {
    const state = new_tip_state();
    on_claim(state, { id: 'first', name: 'เอ', message: '', want: 5000 }, 0);
    const fixed = on_claim(state, { id: 'second', name: 'เอ', message: '', want: 5000, replaces: 'first' }, 1000);
    assert.equal(fixed.claim.cents, 5000);
    assert.equal(claim_status(state, 'first', 2000).state, 'expired');
});

test('paid first: a name for that amount within 15 minutes names the tip; a name alone never shows', () => {
    const state = new_tip_state();
    assert.equal(on_tip(state, { amount: '50.00', from: 'BBL', cents: 5000 }, 0).name, '');
    const late = on_claim(state, { id: 'c', name: 'ซี', message: 'เพลงเพราะ', want: 5000 }, 5 * 60_000);
    assert.equal(late.claim.state, 'shown');
    assert.deepEqual(late.show, { amount: '50.00', from: 'BBL', name: 'ซี', message: 'เพลงเพราะ' });
    // Too late: the tip is forgotten, the name waits for a payment of its own
    on_tip(state, { amount: '20.00', from: '', cents: 2000 }, 0);
    const old = on_claim(state, { id: 'd', name: 'ดี', message: '', want: 2000 }, PAIR_MS + 1);
    assert.deepEqual([old.claim.state, old.show], ['waiting', null]);
    assert.deepEqual(claim_status(state, 'd', 2 * PAIR_MS + 2), { state: 'expired', cents: 2000 });
    assert.deepEqual(claim_status(state, 'nobody', 0), { state: 'expired', cents: 0 });
});

test('the thank-you strip keeps the last names, newest first, once each', () => {
    const state = new_tip_state();
    for (let i = 0; i < MAX_WALL + 3; i += 1) {
        on_claim(state, { id: `x${i}`, name: `n${i % (MAX_WALL + 1)}`, message: '', want: 100 + i }, i);
        on_tip(state, { amount: '1.00', from: '', cents: 100 + i }, i);
    }
    assert.equal(state.wall.length, MAX_WALL);
    assert.equal(state.wall[0], 'n1');
    assert.equal(new Set(state.wall).size, MAX_WALL);
});

test('paid first, named later: the summary entry of that tip gets the name', () => {
    const state = new_tip_state();
    on_tip(state, { amount: '50.00', from: 'BBL', cents: 5000, log: 'log:m1' }, 0);
    assert.equal(on_claim(state, { id: 'c', name: 'ซี', message: '', want: 5000 }, 1000).log, 'log:m1');
    assert.equal(on_claim(state, { id: 'd', name: 'ดี', message: '', want: 5000 }, 2000).log, undefined, 'nothing left to name');
});

test('the band summary: newest first, the last 3 days only, with the total in satang', () => {
    const entries = [
        { at: 1000, amount: '100.00', from: 'SCB', name: 'เอ', message: 'สู้ๆ' },
        { at: 3000, amount: '20.37', from: 'KBANK', name: '', message: '' },
        { at: 2000, amount: '1,000.00', from: '', name: 'บี', message: '' },
    ];
    const summary = tip_summary(entries, 4000, cents_of);
    assert.deepEqual(summary.tips.map((t) => t.at), [3000, 2000, 1000]);
    assert.equal(summary.total, 112037);
    assert.deepEqual(tip_summary(entries, 1000 + LOG_MS + 1, cents_of).tips.map((t) => t.at), [3000, 2000]);
});

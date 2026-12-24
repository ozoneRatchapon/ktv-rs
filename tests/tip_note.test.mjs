// Unit tests for the payer's note on the band backdrop: the Worker's checks (worker/protocol.js) and the screen's
// pairing of a note with a bank tip by amount (public/tip.js). Run: node --test tests/tip_note.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { MAX_NOTE_MESSAGE, MAX_NOTE_NAME, cents_of, clean_text, parse_board, parse_note, take_token } from '../worker/protocol.js';

const require = createRequire(import.meta.url);
const tip = require('../public/tip.js');
const ROOM = 'DwBzhbb51LfusnSGBa_hqY';
const note = (fields) => JSON.stringify({ room: ROOM, name: 'คุณสมมติ', message: '', amount: '100', ...fields });

test('amounts: typed or as the bank writes them, in satang', () => {
    assert.equal(cents_of('100'), 10000);
    assert.equal(cents_of('1,000.00'), 100000);
    assert.equal(cents_of('20.5'), 2050);
    assert.equal(cents_of(' 99.99 '), 9999);
    for (const bad of ['', '0', '0.00', '-5', '1e3', '12.345', 'abc', '99999999', null, undefined]) assert.equal(cents_of(bad), null, String(bad));
    for (const a of ['100', '1,000.00', '20.5', '0', 'abc', '12.345']) assert.equal(tip.cents_of(a), cents_of(a), `the screen reads ${a} the same`);
});

test('a note needs a room, a name and an amount; text is cleaned for a big screen', () => {
    assert.deepEqual(parse_note(note({ message: '  เพลงเพราะ  มาก ' })), { room: ROOM, name: 'คุณสมมติ', message: 'เพลงเพราะ มาก', cents: 10000 });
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
});

test('the note rate limit takes its own bucket size', () => {
    let bucket = null;
    for (let i = 0; i < 10; i += 1) [, bucket] = take_token(bucket, 0, 10, 6000);
    assert.equal(take_token(bucket, 0, 10, 6000)[0], false);
    assert.equal(take_token(bucket, 6000, 10, 6000)[0], true);
});

test('pairing: a note waits for its tip, or names a tip that came first; other amounts stay apart', () => {
    const pairs = tip.new_pairs();
    // Note first, tip later
    assert.equal(tip.pair_note(pairs, { id: 'n1', name: 'เอ', message: 'สู้ๆ', cents: 10000 }, 0), null);
    assert.deepEqual(tip.pair_tip(pairs, { amount: '100.00', from: 'KBANK' }, 60_000), { amount: '100.00', from: 'KBANK', name: 'เอ', message: 'สู้ๆ' });
    // Tip first (shown without a name), note later: the note gives the name
    assert.deepEqual(tip.pair_tip(pairs, { amount: '50.00', from: 'BBL' }, 70_000), { amount: '50.00', from: 'BBL', name: '', message: '' });
    assert.deepEqual(tip.pair_note(pairs, { id: 'n2', name: 'บี', message: '', cents: 5000 }, 100_000), { amount: '50.00', from: 'BBL', name: 'บี', message: '' });
    // Each note and each tip pairs once
    assert.equal(tip.pair_note(pairs, { id: 'n3', name: 'ซี', message: '', cents: 5000 }, 110_000), null);
    assert.equal(tip.pair_tip(pairs, { amount: '20.00', from: '' }, 120_000).name, '');
    assert.equal(tip.pair_tip(pairs, { amount: '50.00', from: '' }, 130_000).name, 'ซี');
});

test('pairing: old notes and tips are forgotten, the oldest match goes first', () => {
    const pairs = tip.new_pairs();
    tip.pair_note(pairs, { id: 'a', name: 'old', message: '', cents: 10000 }, 0);
    assert.equal(tip.pair_tip(pairs, { amount: '100.00', from: '' }, tip.PAIR_MS + 1).name, '', 'too old');
    tip.pair_note(pairs, { id: 'b', name: 'first', message: '', cents: 2000 }, 0);
    tip.pair_note(pairs, { id: 'c', name: 'second', message: '', cents: 2000 }, 1000);
    assert.equal(tip.pair_tip(pairs, { amount: '20.00', from: '' }, 2000).name, 'first');
});

test('thank-you title: "คุณ" once, or the plain one', () => {
    assert.equal(tip.thanks_title('เอ'), 'ขอบคุณ คุณเอ 🎉');
    assert.equal(tip.thanks_title('คุณเอ'), 'ขอบคุณ คุณเอ 🎉');
    assert.equal(tip.thanks_title('Alice'), 'ขอบคุณ คุณAlice 🎉');
    assert.equal(tip.thanks_title(''), 'ขอบคุณสำหรับทิป 🎉');
});

test('share link: another screen gets the settings and the key, nothing else', () => {
    const settings = { number: '0812345678', band: 'วงสมมติ', message: 'ขอบคุณ', names: false };
    const link = tip.share_link('https://ktv.example', settings, 'A'.repeat(43));
    assert.ok(link.startsWith('https://ktv.example/tip#setup='), link);
    assert.deepEqual(tip.parse_share(new URL(link).hash), { settings, key: 'A'.repeat(43) });
    for (const bad of ['', '#', '#setup=', '#setup=!!!', '#other=1', `#setup=${btoa('{"n":5}')}`]) assert.equal(tip.parse_share(bad), null, bad);
    const no_key = tip.share_link('https://ktv.example', settings, 'short');
    assert.equal(tip.parse_share(new URL(no_key).hash), null);
});

const note_page = require('../public/tipnote.js');

test('payer page: the room comes from the QR link fragment', () => {
    assert.equal(note_page.room_from(`#r=${ROOM}`), ROOM);
    assert.equal(note_page.room_from('#r=short'), '');
    assert.equal(note_page.room_from(''), '');
    assert.match(note_page.problem(429), /Busy/);
});

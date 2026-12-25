// Unit tests for the tip thank-you: the Worker's bank email reader (worker/tip.js) and the backdrop's helpers
// (public/tip.js). Run: node --test tests/tip_email.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { MAX_TIP_REQUEST, parse_bank_email, parse_summary_request, parse_tip_request } from '../worker/tip.js';
import { room_of as worker_room_of } from '../worker/protocol.js';

const require = createRequire(import.meta.url);
const page = require('../public/tip.js');

// The layout of SCB Easy's PromptPay receipt (made-up name and accounts)
const SUBJECT = 'SCB Easy App: คุณได้รับเงินผ่านรายการพร้อมเพย์';
const body = (amount, from = 'KBANK') => `เรียน คุณสมมติ ทดสอบ

คุณได้รับเงินผ่านรายการพร้อมเพย์ โดยมีรายละเอียด ดังนี้

จาก: ${from} / xxxxxx1234
จำนวน (บาท): ${amount}
เข้าบัญชี: xxxxxx5678
วัน/เวลา: 24 ธ.ค. 2569 - 21:21

ขอแสดงความนับถือ
ธนาคารไทยพาณิชย์ จำกัด (มหาชน)`;

test('an SCB PromptPay receipt gives the amount and the payer bank, not the name', () => {
    assert.deepEqual(parse_bank_email(SUBJECT, body('1.00')), { amount: '1.00', from: 'KBANK' });
    assert.deepEqual(parse_bank_email(SUBJECT, body('1,500.50', 'SCB')), { amount: '1,500.50', from: 'SCB' });
    // Windows line ends and extra spaces, as some mail clients pass them
    assert.deepEqual(parse_bank_email(SUBJECT, body('100.00').replace(/\n/g, '\r\n').replace('จำนวน (บาท): ', 'จำนวน (บาท) :  ')), { amount: '100.00', from: 'KBANK' });
    const result = JSON.stringify(parse_bank_email(SUBJECT, body('20.00')));
    assert.ok(!result.includes('สมมติ') && !result.includes('1234') && !result.includes('5678'), result);
});

test('other emails are not tips', () => {
    assert.equal(parse_bank_email('SCB Easy App: แจ้งเตือนการเข้าสู่ระบบ', body('1.00')), null);
    assert.equal(parse_bank_email(SUBJECT, 'no amount here'), null);
    assert.equal(parse_bank_email(SUBJECT, body('0.00')), null);
    assert.equal(parse_bank_email(SUBJECT, body('abc')), null);
    assert.equal(parse_bank_email(undefined, body('1.00')), null);
});

test('the Apps Script request needs a 43-character key, an id, a subject and a body', () => {
    const key = 'K'.repeat(43);
    const good = { key, id: '19a2b3c4d5e6f708', subject: SUBJECT, body: body('1.00') };
    assert.deepEqual(parse_tip_request(JSON.stringify(good)), good);
    assert.deepEqual(parse_tip_request(JSON.stringify({ ...good, extra: 1 })), good, 'unknown fields are dropped');
    for (const bad of [{ ...good, key: 'short' }, { ...good, id: '' }, { ...good, id: 'a b' }, { ...good, body: 5 }, [good], null]) {
        assert.equal(parse_tip_request(JSON.stringify(bad)), null, JSON.stringify(bad));
    }
    assert.equal(parse_tip_request('not json'), null);
    assert.equal(parse_tip_request(JSON.stringify({ ...good, body: 'x'.repeat(MAX_TIP_REQUEST) })), null, 'too large');
});

test('the backdrop listens in the room the Worker posts to', async () => {
    const key = page.new_key();
    assert.match(key, page.KEY);
    assert.notEqual(page.new_key(), key);
    assert.equal(await page.room_of(key), await worker_room_of(key));
});

test('amounts read as baht', () => {
    assert.equal(page.baht('1.00'), '฿1');
    assert.equal(page.baht('1,000.00'), '฿1,000');
    assert.equal(page.baht('100.50'), '฿100.50');
});

test('the Apps Script posts to this site with this screen key and only SCB emails', () => {
    const key = page.new_key();
    const script = page.apps_script('https://ktv.example', key);
    assert.ok(script.includes(`const KTV_URL = 'https://ktv.example/api/tip';`));
    assert.ok(script.includes(`const KTV_KEY = '${key}';`));
    assert.ok(script.includes(`from:scbeasynet@scb.co.th`));
    for (const name of ['function setup()', 'function check_tips()', 'everyMinutes(1)', 'getPlainBody()']) assert.ok(script.includes(name), name);
    // and mails the night's summary each morning
    assert.ok(script.includes(`const KTV_SUMMARY_URL = 'https://ktv.example/api/tip_summary';`));
    for (const name of ['function mail_summary()', "atHour(MAIL_HOUR)", "inTimezone('Asia/Bangkok')", 'GmailApp.sendEmail', 'mailed_until']) assert.ok(script.includes(name), name);
    // It must parse as JavaScript (Apps Script runs V8)
    assert.doesNotThrow(() => new Function(script));
});

test('the nightly summary request carries only a well-formed key', () => {
    const key = 'K'.repeat(43);
    assert.deepEqual(parse_summary_request(JSON.stringify({ key, extra: 1 })), { key });
    for (const bad of ['', '{', 'null', '[]', JSON.stringify({ key: 'short' }), JSON.stringify({ key: 5 }), 'x'.repeat(MAX_TIP_REQUEST + 1)]) {
        assert.equal(parse_summary_request(bad), null, bad.slice(0, 20));
    }
});

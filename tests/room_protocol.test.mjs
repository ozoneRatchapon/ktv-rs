// Unit tests for the phone remote: the Worker's protocol (worker/protocol.js) and the phone page (public/remote.js).
// Run: node --test tests/room_protocol.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import {
    BUCKET_SIZE, CHEER_REFILL_MS, MAX_BOOTH_MESSAGE, MAX_CHEERS, MAX_MEDLEY_TITLE, MAX_PHONE_MESSAGE, MAX_REPLY_TEXT, REFILL_MS, ROOM_ID, owner_tag, parse_booth, parse_phone,
    room_of, take_token,
} from '../worker/protocol.js';

const require = createRequire(import.meta.url);
const remote = require('../public/remote.js');
const room_link = require('../public/room_link.js');

// Same vector as tests/room_test.rs (Rust `room_of`)
const KEY = 'A'.repeat(43);
const ROOM = 'DwBzhbb51LfusnSGBa_hqY';

test('room id is SHA-256 of the key, as the booth computes it', async () => {
    assert.equal(await room_of(KEY), ROOM);
    assert.match(await room_of('B'.repeat(43)), ROOM_ID);
    assert.notEqual(await room_of('B'.repeat(43)), ROOM);
});

test('phones may send a 5-digit queue request or a playback command, nothing else', () => {
    assert.deepEqual(parse_phone('{"t":"queue","code":"10004"}'), { cmd: 'queue', code: '10004' });
    for (const t of ['skip', 'pause', 'replay', 'volume_up', 'volume_down']) assert.deepEqual(parse_phone(JSON.stringify({ t })), { cmd: t });
    const extra = parse_phone('{"t":"skip","from":1,"cmd":"queue"}');
    assert.deepEqual(extra, { cmd: 'skip' }, 'a phone cannot forge the sender or smuggle fields');
    for (const bad of ['{"t":"queue","code":"1234"}', '{"t":"queue","code":10004}', '{"t":"queue","code":"10004x"}',
        '{"t":"hello","key":"x"}', '{"t":"state","state":{}}', '[]', 'null', 'not json', '']) {
        assert.equal(parse_phone(bad), null, bad);
    }
    assert.equal(parse_phone(JSON.stringify({ t: 'skip', pad: 'x'.repeat(MAX_PHONE_MESSAGE) })), null, 'oversized');
});

test('booth messages: hello needs a key-shaped key, replies are capped, junk is dropped', () => {
    assert.deepEqual(parse_booth(JSON.stringify({ t: 'hello', key: KEY })), { t: 'hello', key: KEY });
    assert.equal(parse_booth(JSON.stringify({ t: 'hello', key: 'short' })), null);
    assert.deepEqual(parse_booth('{"t":"state","state":{"now":null}}'), { t: 'state', state: { now: null } });
    assert.equal(parse_booth('{"t":"state","state":"x"}'), null);
    const reply = parse_booth(JSON.stringify({ t: 'reply', to: 3, ok: true, text: 'x'.repeat(500) }));
    assert.equal(reply.text.length, MAX_REPLY_TEXT);
    assert.equal(parse_booth('{"t":"reply","to":"3","ok":true,"text":"x"}'), null);
    assert.deepEqual(parse_booth('{"t":"close_room"}'), { t: 'close_room' });
    const at = { t: 'at', code: '10004', secs: 12.5, moving: true };
    assert.deepEqual(parse_booth(JSON.stringify({ ...at, extra: 1 })), at);
    for (const bad of [{ code: '1' }, { secs: -1 }, { secs: '12' }, { secs: 1e9 }, { moving: 1 }]) assert.equal(parse_booth(JSON.stringify({ ...at, ...bad })), null);
    assert.equal(parse_booth(JSON.stringify({ t: 'state', state: { pad: 'x'.repeat(MAX_BOOTH_MESSAGE) } })), null);
});

test('rate limit: a burst, then one command per refill period', () => {
    let bucket = null;
    let allowed = 0;
    for (let i = 0; i < BUCKET_SIZE + 3; i++) {
        const [ok, next] = take_token(bucket, 1000);
        bucket = next;
        if (ok) allowed++;
    }
    assert.equal(allowed, BUCKET_SIZE);
    assert.equal(take_token(bucket, 1000 + REFILL_MS / 2)[0], false);
    const [ok, after] = take_token(bucket, 1000 + REFILL_MS);
    assert.equal(ok, true);
    assert.equal(take_token(after, 1000 + REFILL_MS)[0], false);
    assert.equal(take_token(null, 0)[1].tokens, BUCKET_SIZE - 1, 'a new phone starts full');
});

test('phone page: room from the fragment, socket on the same host', () => {
    assert.equal(remote.parse_room(`#r=${ROOM}`), ROOM);
    assert.equal(remote.parse_room('#r=short'), null);
    assert.equal(remote.parse_room(''), null);
    assert.equal(remote.socket_url({ protocol: 'https:', host: 'ktv.example' }, ROOM), `wss://ktv.example/api/room/${ROOM}?role=phone`);
    assert.equal(remote.socket_url({ protocol: 'http:', host: 'localhost:8788' }, ROOM), `ws://localhost:8788/api/room/${ROOM}?role=phone`);
    assert.equal(room_link.socket_url({ protocol: 'https:', host: 'ktv.example' }, ROOM, 'sheet'), `wss://ktv.example/api/room/${ROOM}?role=sheet`);
    assert.equal(remote.next_backoff(1000), 2000);
    assert.equal(remote.next_backoff(20000), 30000);
    assert.ok(remote.CLOSED_FOR_GOOD[4004], 'a replaced link stops reconnecting');
});

test('phone page reads the server messages it shows', () => {
    assert.deepEqual(remote.read_message('{"t":"state","online":true,"state":{"now":null}}'), { state: { now: null }, online: true });
    assert.deepEqual(remote.read_message('{"t":"online","online":false}'), { online: false });
    assert.deepEqual(remote.read_message('{"t":"reply","ok":false,"text":"No song"}'), { reply: { ok: false, text: 'No song' } });
    assert.equal(remote.read_message('{"t":"cmd"}'), null);
    assert.equal(remote.read_message('oops'), null);
});

test('phones may queue a saved medley by a title the booth could have kept, nothing longer or blank', () => {
    const title = 'ยาวๆ มันส์ ๆ 90s';
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'queue_medley', title })), { cmd: 'queue_medley', title });
    const longest = 'ก'.repeat(MAX_MEDLEY_TITLE);
    assert.equal(parse_phone(JSON.stringify({ t: 'queue_medley', title: longest }))?.title, longest, 'fits the phone message cap');
    for (const bad of ['', ' ', ' padded', 'x'.repeat(MAX_MEDLEY_TITLE + 1), 7, null, ['a']]) {
        assert.equal(parse_phone(JSON.stringify({ t: 'queue_medley', title: bad })), null, JSON.stringify(bad));
    }
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'queue_medley', title, from: 9, code: '10004' })), { cmd: 'queue_medley', title }, 'no smuggled fields');
});

test('phone page lists only well-formed medleys from the state', () => {
    assert.deepEqual(remote.state_medleys(null), []);
    assert.deepEqual(remote.state_medleys({ medleys: 'x' }), []);
    const good = { title: 'Mix', parts: 3 };
    assert.deepEqual(remote.state_medleys({ medleys: [good, { title: '', parts: 2 }, { title: 'x' }, null, { title: 5, parts: 2 }] }), [good]);
});

test('cheers: counts only, capped, and nothing else in the message gets through', () => {
    const ask = (msg) => parse_phone(JSON.stringify({ t: 'cheer', ...msg }));
    assert.deepEqual(ask({ clap: 3, fire: 1 }), { cmd: 'cheer', clap: 3, heart: 0, fire: 1 });
    assert.deepEqual(ask({ heart: 9999, from: 1, name: 'x' }), { cmd: 'cheer', clap: 0, heart: MAX_CHEERS, fire: 0 });
    for (const bad of [{}, { clap: 0 }, { clap: -1 }, { clap: 1.5 }, { clap: '3' }, { boo: 3 }]) assert.equal(ask(bad), null, JSON.stringify(bad));
});

test('phone page: the first tap goes at once, the rest together once a second', () => {
    const sent = [];
    const timers = [];
    const tap = remote.cheer_sender((msg) => sent.push(msg), (run, ms) => timers.push({ run, ms }));
    tap('clap');
    assert.deepEqual(sent, [{ t: 'cheer', clap: 1 }]);
    for (let i = 0; i < 15; i++) tap('clap');
    tap('fire');
    assert.equal(sent.length, 1);
    assert.equal(timers[0].ms, CHEER_REFILL_MS, 'as fast as the room takes them');
    timers.shift().run();
    assert.deepEqual(sent[1], { t: 'cheer', clap: MAX_CHEERS, fire: 1 });
    timers.shift().run();
    assert.equal(sent.length, 2, 'nothing waiting, nothing sent');
    assert.equal(timers.length, 0);
    tap('heart');
    assert.deepEqual(sent[2], { t: 'cheer', heart: 1 }, 'after a rest, at once again');
});

const SECRET = 'abcdefghijklmnopqrstu-';

test('a phone may say who sings and prove its own songs; anything malformed is left out or refused', () => {
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'queue', code: '10004', name: '  แนน \u202e ', me: SECRET })), { cmd: 'queue', code: '10004', name: 'แนน', me: SECRET });
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'queue', code: '10004', name: ' ', me: 'short', owner: 'forged' })), { cmd: 'queue', code: '10004' }, 'a tag cannot be sent by a phone');
    assert.equal(parse_phone(JSON.stringify({ t: 'queue', code: '10004', name: 'x'.repeat(99) })).name.length, 24);
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'remove', id: 7, me: SECRET, owner: 'x' })), { cmd: 'remove', id: 7, me: SECRET });
    assert.deepEqual(parse_phone(JSON.stringify({ t: 'swap', id: 7, code: '10005', me: SECRET })), { cmd: 'swap', id: 7, code: '10005', me: SECRET });
    for (const bad of [{ t: 'remove', id: 7 }, { t: 'remove', id: -1, me: SECRET }, { t: 'remove', id: '7', me: SECRET }, { t: 'remove', id: 1.5, me: SECRET },
        { t: 'swap', id: 7, me: SECRET }, { t: 'swap', id: 7, code: '1', me: SECRET }, { t: 'swap', id: 7, code: '10005' }]) {
        assert.equal(parse_phone(JSON.stringify(bad)), null, JSON.stringify(bad));
    }
    const longest = JSON.stringify({ t: 'queue_medley', title: '🎤'.repeat(MAX_MEDLEY_TITLE), name: '🎤'.repeat(24), me: SECRET });
    assert.ok(parse_phone(longest), 'the longest medley request fits the message cap');
});

test('a phone and the room agree on its tag, which is different in every room and is not the secret', async () => {
    const tag = await owner_tag(ROOM, SECRET);
    assert.equal(await remote.owner_tag(ROOM, SECRET), tag);
    assert.match(tag, /^[A-Za-z0-9_-]{16}$/);
    assert.notEqual(await owner_tag('B'.repeat(22), SECRET), tag);
    assert.ok(!SECRET.includes(tag));
});

test('phone page: its own songs, how long until each, and what it remembers', () => {
    const owned = [{ id: 1, owner: 'a', title: 'x', ahead: 0 }, { id: 2, owner: 'b', title: 'y', ahead: 1 }, { id: 'z', owner: 'a', title: 'bad' }, null];
    assert.deepEqual(remote.my_songs({ owned }, 'a').map((s) => s.id), [1]);
    assert.deepEqual(remote.my_songs({ owned: [{ id: 1, owner: '', title: 'x' }] }, ''), [], 'no tag, no songs');
    assert.deepEqual(remote.my_songs(null, 'a'), []);
    assert.deepEqual([0, 1, 4].map(remote.place_text), ['You are next', '1 song before yours', '4 songs before yours']);
    const fresh = remote.read_phone(null);
    assert.match(fresh.me, /^[A-Za-z0-9_-]{22}$/);
    assert.notEqual(remote.read_phone('not json').me, fresh.me);
    const kept = { me: fresh.me, name: 'แนน', favourites: [{ code: '10026', title: 'คุกเข่า', artist: 'COCKTAIL' }] };
    assert.deepEqual(remote.read_phone(JSON.stringify(kept)), kept);
    assert.deepEqual(remote.read_phone(JSON.stringify({ ...kept, favourites: [{ code: 'x', title: 'bad' }, null] })).favourites, []);
});

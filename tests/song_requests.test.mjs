// Song requests (worker/requests.js): links in, the owner approves, the songs join extras.json.
import assert from 'node:assert/strict';
import test from 'node:test';
import {
    EXTRA_CHANNELS, EXTRA_CODES, MAX_PENDING, admin_requests, approve, empty_extras, guess_names, next_code, post_request, remove_extra, video_id_of,
} from '../worker/requests.js';

test('a video id from any YouTube link, nothing from anything else', () => {
    for (const link of ['vK87M5uE9mg', 'https://www.youtube.com/watch?v=vK87M5uE9mg&t=3', 'https://youtu.be/vK87M5uE9mg?si=x', 'https://m.youtube.com/watch?v=vK87M5uE9mg',
        'https://www.youtube.com/shorts/vK87M5uE9mg', 'https://music.youtube.com/watch?v=vK87M5uE9mg', ' https://youtube.com/embed/vK87M5uE9mg ']) {
        assert.equal(video_id_of(link), 'vK87M5uE9mg', link);
    }
    for (const bad of ['', 'hello', 'https://evil.example/watch?v=vK87M5uE9mg', 'https://youtube.com/watch?v=short', null, 5]) assert.equal(video_id_of(bad), null, String(bad));
});

test('a first guess at the names from a karaoke title', () => {
    assert.deepEqual(guess_names('ตกหลุมรักรอบที่ล้าน (love u 1m) -  Kinkaworn x Bell Warisara  คาราโอเกะ'), { title: 'ตกหลุมรักรอบที่ล้าน (love u 1m)', artist: 'Kinkaworn x Bell Warisara' });
    assert.deepEqual(guess_names('เพลง - ศิลปิน [ Karaoke ] | ช่อง'), { title: 'เพลง', artist: 'ศิลปิน' });
    assert.deepEqual(guess_names('just a title'), { title: 'just a title', artist: '' });
});

test('approve gives the next code in the requests range, in the channel the owner chose; remove takes it out', () => {
    const extras = empty_extras();
    const requests = { pending: [{ id: 'aaaaaaaaaaa' }, { id: 'bbbbbbbbbbb' }, { id: 'ccccccccccc' }] };
    assert.equal(approve(requests, extras, { id: 'aaaaaaaaaaa', title: '', artist: '' }).error, 'no_title');
    assert.deepEqual(approve(requests, extras, { id: 'aaaaaaaaaaa', title: ' เพลง\u0007 ', artist: 'ศิลปิน', unofficial: true }).row, ['aaaaaaaaaaa', EXTRA_CODES.first, 0, 'เพลง', 'ศิลปิน', '']);
    assert.equal(approve(requests, extras, { id: 'bbbbbbbbbbb', title: 'สอง', artist: '', unofficial: false }).row[1], EXTRA_CODES.first + 1);
    assert.equal(extras.channels.find((c) => c.name === EXTRA_CHANNELS.unofficial).songs.length, 1);
    assert.equal(extras.channels.find((c) => c.name === EXTRA_CHANNELS.official).songs.length, 1);
    assert.deepEqual(requests.pending.map((p) => p.id), ['ccccccccccc']);
    assert.equal(approve(requests, extras, { id: 'aaaaaaaaaaa', title: 'x' }).error, 'not_pending');
    assert.equal(remove_extra(extras, 'aaaaaaaaaaa'), true);
    assert.equal(remove_extra(extras, 'aaaaaaaaaaa'), false);
    assert.equal(next_code(extras), EXTRA_CODES.first, 'a freed code is used again');
});

/** R2 stand-in with ETags and `etagMatches` preconditions. */
function bucket() {
    const objects = new Map();
    let n = 0;
    return {
        objects,
        get(name) {
            const o = objects.get(name);
            return Promise.resolve(o ? { etag: o.etag, json: () => Promise.resolve(JSON.parse(o.text)) } : null);
        },
        put(name, text, { onlyIf } = {}) {
            const o = objects.get(name);
            if (onlyIf?.etagMatches && o?.etag !== onlyIf.etagMatches) return Promise.resolve(null);
            objects.set(name, { text, etag: `e${(n += 1)}` });
            return Promise.resolve({});
        },
    };
}

const ORIGIN = 'https://ktv.example';
const send = (url, { origin = ORIGIN } = {}) => new Request(`${ORIGIN}/api/song_request`, { method: 'POST', headers: { origin, 'content-type': 'application/json' }, body: JSON.stringify({ url }) });
const owner = (method, body, key = 'owner-key') => new Request(`${ORIGIN}/api/admin/requests`, { method, headers: { authorization: `Bearer ${key}` }, body: body && JSON.stringify(body) });

test('a sent link waits once for the owner; approved, it is in extras.json with its code', async (t) => {
    t.mock.method(globalThis, 'fetch', (url) => Promise.resolve(String(url).includes('NOEMBEDxxxx')
        ? new Response('', { status: 401 })
        : new Response(JSON.stringify({ title: 'เพลงใหม่ - วงใหม่ คาราโอเกะ', author_name: 'Some Channel' }))));
    const env = { DATA: bucket(), ADMIN_KEY: 'owner-key' };
    assert.equal((await post_request(send('https://youtu.be/dQw4w9WgXcQ', { origin: 'https://evil.example' }), env)).status, 403);
    assert.equal((await post_request(send('not a link'), env)).status, 400);
    assert.equal((await post_request(send('https://youtu.be/NOEMBEDxxxx'), env)).status, 422);
    assert.deepEqual(await (await post_request(send('https://youtu.be/dQw4w9WgXcQ'), env)).json(), { state: 'pending', title: 'เพลงใหม่ - วงใหม่ คาราโอเกะ' });
    await post_request(send('https://www.youtube.com/watch?v=dQw4w9WgXcQ'), env);
    // The owner only, with the key
    assert.equal((await admin_requests(owner('GET', null, 'wrong'), env)).status, 401);
    assert.equal((await admin_requests(owner('GET'), { DATA: env.DATA })).status, 503, 'no key set up: closed');
    const list = await (await admin_requests(owner('GET'), env)).json();
    assert.equal(list.pending.length, 1, 'the same link twice waits once');
    assert.deepEqual(list.pending[0].guess, { title: 'เพลงใหม่', artist: 'วงใหม่' });
    const done = await admin_requests(owner('POST', { action: 'approve', id: 'dQw4w9WgXcQ', title: 'เพลงใหม่', artist: 'วงใหม่', unofficial: true }), env);
    assert.deepEqual(await done.json(), { code: EXTRA_CODES.first });
    const extras = JSON.parse(env.DATA.objects.get('extras.json').text);
    assert.deepEqual(extras.channels[1].songs, [['dQw4w9WgXcQ', EXTRA_CODES.first, 0, 'เพลงใหม่', 'วงใหม่', '']]);
    assert.equal(extras.channels[1].unofficial, true);
    assert.deepEqual(await (await post_request(send('dQw4w9WgXcQ'), env)).json(), { state: 'approved', title: 'เพลงใหม่ - วงใหม่ คาราโอเกะ' });
    assert.deepEqual((await (await admin_requests(owner('GET'), env)).json()).pending, []);
    await admin_requests(owner('POST', { action: 'remove', id: 'dQw4w9WgXcQ' }), env);
    assert.deepEqual((await (await admin_requests(owner('GET'), env)).json()).approved, []);
});

test('the queue holds at most MAX_PENDING links', async (t) => {
    t.mock.method(globalThis, 'fetch', () => Promise.resolve(new Response(JSON.stringify({ title: 't', author_name: 'c' }))));
    const env = { DATA: bucket(), ADMIN_KEY: 'k' };
    env.DATA.objects.set('requests.json', { etag: 'x', text: JSON.stringify({ pending: Array.from({ length: MAX_PENDING }, (_, i) => ({ id: `id${String(i).padStart(9, '0')}` })) }) });
    assert.equal((await post_request(send('dQw4w9WgXcQ'), env)).status, 429);
});

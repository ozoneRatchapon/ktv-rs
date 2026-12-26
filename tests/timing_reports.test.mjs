// Vocal timing fixes (worker/timings.js): booths send them, the owner approves, the timings join timings.json.
import assert from 'node:assert/strict';
import test from 'node:test';
import { MAX_REPORTS, admin_timings, parse_report, post_timing } from '../worker/timings.js';

const ORIGIN = 'https://ktv.example';
const KEY = 'k'.repeat(32);
const report = { id: 'aaaaaaaaaaa', guide: 'bbbbbbbbbbb', offset_secs: -17.7, rate: 1, title: 'เพลง', artist: 'ศิลปิน' };

/** R2 stand-in with ETags and `etagMatches` preconditions. */
function bucket() {
    const objects = new Map();
    let n = 0;
    return {
        objects,
        get(name) {
            const o = objects.get(name);
            return Promise.resolve(o ? { etag: o.etag, json: () => Promise.resolve(JSON.parse(o.body)) } : null);
        },
        put(name, body, options = {}) {
            const expected = options.onlyIf?.etagMatches;
            if (expected && objects.get(name)?.etag !== expected) return Promise.resolve(null);
            objects.set(name, { body, etag: `e${(n += 1)}` });
            return Promise.resolve({});
        },
    };
}

const post = (env, body, origin = ORIGIN) => post_timing(new Request(`${ORIGIN}/api/timing_report`, { method: 'POST', headers: { Origin: origin }, body: JSON.stringify(body) }), env);
const admin = (env, body, key = KEY) => admin_timings(new Request(`${ORIGIN}/api/admin/timings`, {
    method: body ? 'POST' : 'GET', headers: { authorization: `Bearer ${key}` }, body: body ? JSON.stringify(body) : undefined,
}), env);

test('a report needs two video ids and a sane timing', () => {
    assert.deepEqual(parse_report({ ...report, offset_secs: -17.7000007, title: ' เพลง\u0007 ' }), report);
    for (const bad of [{ id: 'short' }, { guide: null }, { offset_secs: '1' }, { offset_secs: 601 }, { offset_secs: NaN }, { rate: 2 }, { rate: undefined }]) {
        assert.equal(parse_report({ ...report, ...bad }), null, JSON.stringify(bad));
    }
});

test('a report waits for the owner, a newer one replaces it, and approving publishes it in the guides layout', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    assert.equal((await post(env, report, 'https://evil.example')).status, 403);
    assert.equal((await post(env, { ...report, rate: 9 })).status, 400);
    assert.equal((await post(env, report)).status, 200);
    assert.equal((await post(env, { ...report, offset_secs: -17.2 })).status, 200);
    assert.equal((await admin(env, null, 'wrong')).status, 401);
    const waiting = await (await admin(env)).json();
    assert.deepEqual(waiting.pending.map((p) => p.offset_secs), [-17.2]);

    assert.equal((await admin(env, { action: 'approve', id: report.id })).status, 200);
    assert.deepEqual(JSON.parse(env.DATA.objects.get('timings.json').body), { [report.id]: { video_id: report.guide, offset_secs: -17.2, rate: 1 } });
    const after = await (await admin(env)).json();
    assert.deepEqual([after.pending.length, after.approved.length], [0, 1]);
    assert.equal((await admin(env, { action: 'approve', id: report.id })).status, 400, 'nothing waiting');

    assert.equal((await admin(env, { action: 'remove', id: report.id })).status, 200);
    assert.deepEqual(JSON.parse(env.DATA.objects.get('timings.json').body), {});
});

test('the waiting list is capped, but a song already on it can still be re-sent', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    const id = (n) => `song${String(n).padStart(7, '0')}`;
    for (let n = 0; n < MAX_REPORTS; n += 1) assert.equal((await post(env, { ...report, id: id(n) })).status, 200);
    assert.equal((await post(env, { ...report, id: id(MAX_REPORTS) })).status, 429);
    assert.equal((await post(env, { ...report, id: id(0) })).status, 200);
});

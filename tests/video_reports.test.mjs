// "Report video" (worker/video_reports.js): booths report, the owner hides or dismisses, hidden.json leaves songs out.
import assert from 'node:assert/strict';
import test from 'node:test';
import { MAX_VIDEO_REPORTS, admin_videos, parse_video_report, post_video_report } from '../worker/video_reports.js';

const ORIGIN = 'https://ktv.example';
const KEY = 'k'.repeat(32);
const report = { id: 'aaaaaaaaaaa', code: '34201', title: 'เพลง', artist: 'ศิลปิน', reason: 'rights' };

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

const post = (env, body, origin = ORIGIN) => post_video_report(new Request(`${ORIGIN}/api/video_report`, { method: 'POST', headers: { Origin: origin }, body: JSON.stringify(body) }), env);
const admin = (env, body, key = KEY) => admin_videos(new Request(`${ORIGIN}/api/admin/videos`, {
    method: body ? 'POST' : 'GET', headers: { authorization: `Bearer ${key}` }, body: body ? JSON.stringify(body) : undefined,
}), env);

test('a report needs a video id, a code and a known reason', () => {
    assert.deepEqual(parse_video_report({ ...report, extra: 'dropped' }), report);
    for (const bad of [{ id: 'short' }, { code: 'x' }, { code: 34201 }, { reason: 'toString' }, { reason: undefined }]) {
        assert.equal(parse_video_report({ ...report, ...bad }), null, JSON.stringify(bad));
    }
});

test('reports of one video add up; Hide publishes it, Show again takes it back, Dismiss drops a report', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    const hidden = () => JSON.parse(env.DATA.objects.get('hidden.json').body).songs;
    assert.equal((await post(env, report, 'https://evil.example')).status, 403);
    assert.equal((await admin(env, { action: 'hide', id: report.id })).status, 400, 'only a reported video');
    for (const reason of ['rights', 'rights', 'broken']) assert.equal((await post(env, { ...report, reason })).status, 200);
    assert.equal((await admin(env, null, 'wrong')).status, 401);
    const { pending } = await (await admin(env)).json();
    assert.deepEqual(pending.map((p) => p.reasons), [{ rights: 2, broken: 1 }]);

    assert.equal((await admin(env, { action: 'hide', id: report.id })).status, 200);
    assert.deepEqual(hidden(), { [report.id]: { code: '34201', title: 'เพลง', artist: 'ศิลปิน' } });
    assert.equal((await post(env, report)).status, 200, 'an old page still reports it');
    const after = await (await admin(env)).json();
    assert.deepEqual([after.pending.length, after.hidden[0].id], [0, report.id]);

    assert.equal((await admin(env, { action: 'show', id: report.id })).status, 200);
    assert.deepEqual(hidden(), {});
    await post(env, report);
    assert.equal((await admin(env, { action: 'dismiss', id: report.id })).status, 200);
    assert.equal((await (await admin(env)).json()).pending.length, 0);
});

test('the list is capped, but a video already on it can still be reported', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    const id = (n) => `song${String(n).padStart(7, '0')}`;
    for (let n = 0; n < MAX_VIDEO_REPORTS; n += 1) assert.equal((await post(env, { ...report, id: id(n) })).status, 200);
    assert.equal((await post(env, { ...report, id: id(MAX_VIDEO_REPORTS) })).status, 429);
    assert.equal((await post(env, { ...report, id: id(0) })).status, 200);
    assert.equal((await post(env, { ...report, id: id(MAX_VIDEO_REPORTS), reason: 'karaoke' })).status, 200, 'a wish has its own share');
});

// Chord sheets (worker/chords.js): musicians send them, the owner approves or publishes, chords.json serves them.
import assert from 'node:assert/strict';
import test from 'node:test';
import { MAX_REPORTS, admin_chords, is_sheet_text, parse_sheet, post_sheet } from '../worker/chords.js';

const ORIGIN = 'https://ktv.example';
const KEY = 'k'.repeat(32);
const sheet = { code: '10001', key: 'Am', bpm: 72, beats: 4, start_secs: 12.5, text: '[Verse] x2\nAm | F . G | % | C/E', title: 'เพลง', artist: 'ศิลปิน' };
const { code: _, ...stored } = sheet;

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

const post = (env, body, origin = ORIGIN) => post_sheet(new Request(`${ORIGIN}/api/chord_sheet`, { method: 'POST', headers: { Origin: origin }, body: JSON.stringify(body) }), env);
const admin = (env, body, key = KEY) => admin_chords(new Request(`${ORIGIN}/api/admin/chords`, {
    method: body ? 'POST' : 'GET', headers: { authorization: `Bearer ${key}` }, body: body ? JSON.stringify(body) : undefined,
}), env);
const published = (env) => JSON.parse(env.DATA.objects.get('chords.json')?.body ?? '{}');

test('only chords and section names are taken, never lyrics', () => {
    for (const good of ['', 'Am F C G', '| F#m7 | Bbmaj7 | C#m7b5 | Dsus4 |', '[ท่อนฮุก] x2\nG/B . | % | - | N.C.', 'Cmmaj7 Cmadd9 C7sus4 C°7 C+ am']) {
        assert.ok(is_sheet_text(good), good);
    }
    for (const bad of ['รักเธอ', 'Am love F', 'Dad', 'Baby', 'Am\n[Verse', '[A name that is much too long for it]', `[A] la la`, 'C '.repeat(3000), 7]) {
        assert.equal(is_sheet_text(bad), false, String(bad).slice(0, 40));
    }
});

test('a sheet needs a songbook code and sane numbers; a key or a tempo alone is enough', () => {
    assert.deepEqual(parse_sheet({ ...sheet, bpm: 72.04, extra: 1 }), sheet);
    assert.equal(parse_sheet({ code: '34201', key: 'Bb' }).key, 'Bb');
    assert.equal(parse_sheet({ code: '34201', bpm: 120 }).bpm, 120);
    for (const bad of [{ code: '90001' }, { code: 10001 }, { key: 'H' }, { bpm: 300 }, { bpm: '72' }, { beats: 5 }, { start_secs: -1 }, { text: 'la la' }, { key: null, bpm: null, text: ' ' }]) {
        assert.equal(parse_sheet({ ...sheet, ...bad }), null, JSON.stringify(bad));
    }
});

test('a sent sheet waits, a newer one replaces it, approving publishes it, remove takes it out', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    assert.equal((await post(env, sheet, 'https://evil.example')).status, 403);
    assert.equal((await post(env, { ...sheet, text: 'เนื้อเพลง' })).status, 400);
    assert.equal((await post(env, { ...sheet, bpm: 70 })).status, 200);
    assert.equal((await post(env, sheet)).status, 200);
    assert.equal((await admin(env, null, 'wrong')).status, 401);
    assert.deepEqual((await (await admin(env)).json()).pending.map((p) => p.bpm), [72]);
    assert.deepEqual(published(env), {}, 'nothing is public before the owner says so');

    assert.equal((await admin(env, { action: 'approve', code: '10001' })).status, 200);
    assert.deepEqual(published(env), { 10001: stored });
    const after = await (await admin(env)).json();
    assert.deepEqual([after.pending.length, after.approved], [0, [sheet]]);
    assert.equal((await admin(env, { action: 'approve', code: '10001' })).status, 400, 'nothing waiting');
    assert.equal((await admin(env, { action: 'remove', code: '10001' })).status, 200);
    assert.deepEqual(published(env), {});
});

test('the owner publishes their own sheet at once; nobody else can', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    assert.equal((await admin(env, { action: 'publish', ...sheet }, 'x'.repeat(32))).status, 401);
    assert.equal((await admin(env, { action: 'publish', ...sheet, key: 'nope' })).status, 400);
    assert.deepEqual(published(env), {});
    assert.equal((await admin(env, { action: 'publish', ...sheet })).status, 200);
    assert.deepEqual(published(env), { 10001: stored });
});

test('a full-length sheet fits; the waiting list is capped, but a song already on it can be re-sent', async () => {
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    const long = 'F#m7b5 '.repeat(570).trim();
    assert.equal((await post(env, { ...sheet, text: long })).status, 200);
    for (let n = 1; n < MAX_REPORTS; n += 1) assert.equal((await post(env, { ...sheet, code: String(20000 + n) })).status, 200);
    assert.equal((await post(env, { ...sheet, code: '30001' })).status, 429);
    assert.equal((await post(env, sheet)).status, 200);
});

test('a theme is one of ours; a page from before themes does not wipe it, null does', async () => {
    assert.equal(parse_sheet({ ...sheet, theme: 'love' }).theme, 'love');
    assert.equal(parse_sheet({ ...sheet, theme: 'x' }), null);
    const env = { DATA: bucket(), ADMIN_KEY: KEY };
    const theme = async (body) => {
        assert.equal((await admin(env, { action: 'publish', ...sheet, ...body })).status, 200);
        return published(env)[sheet.code].theme;
    };
    assert.equal(await theme({ theme: 'heartbreak' }), 'heartbreak');
    assert.equal(await theme({}), 'heartbreak');
    await post(env, sheet);
    await admin(env, { action: 'approve', code: sheet.code });
    assert.equal(published(env)[sheet.code].theme, 'heartbreak');
    assert.equal(await theme({ theme: null }), null);
});

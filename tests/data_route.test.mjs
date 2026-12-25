// The songbook data route (worker/data.js): R2 objects by an allow-list, with ETags, never anything else.
import assert from 'node:assert/strict';
import test from 'node:test';
import { DATA_CACHE, FRESH_CACHE, get_data } from '../worker/data.js';

/** A stand-in for the R2 binding: `onlyIf` with a matching If-None-Match gives an object without a body. */
function bucket(objects) {
    return {
        get(name, { onlyIf } = {}) {
            if (!(name in objects)) return Promise.resolve(null);
            const httpEtag = `"${name}-v1"`;
            if (onlyIf?.get?.('if-none-match') === httpEtag) return Promise.resolve({ httpEtag });
            return Promise.resolve({ httpEtag, body: objects[name] });
        },
    };
}
const env = { DATA: bucket({ 'library.json': '{"channels":[]}', 'extras.json': '{"channels":[]}', 'secret.json': 'no' }) };
const get = (path, headers = {}) => new Request(`https://x.test/api/data/${path}`, { headers });

test('a published file comes with its type, ETag and a short cache', async () => {
    const response = await get_data(get('library.json'), env, 'library.json');
    assert.equal(response.status, 200);
    assert.equal(response.headers.get('content-type'), 'application/json');
    assert.equal(response.headers.get('etag'), '"library.json-v1"');
    assert.equal(response.headers.get('cache-control'), DATA_CACHE);
    assert.equal(await response.text(), '{"channels":[]}');
    // Approved requests: rechecked on every load, so a reload right after approving shows the song
    assert.equal((await get_data(get('extras.json'), env, 'extras.json')).headers.get('cache-control'), FRESH_CACHE);
});

test('the browser already has it: 304 without a body', async () => {
    const response = await get_data(get('library.json', { 'if-none-match': '"library.json-v1"' }), env, 'library.json');
    assert.equal(response.status, 304);
    assert.equal(await response.text(), '');
});

test('not published, not on the list, or no bucket: 404 (the app then uses its bundled copy)', async () => {
    assert.equal((await get_data(get('mv_guides.json'), env, 'mv_guides.json')).status, 404);
    assert.equal((await get_data(get('secret.json'), env, 'secret.json')).status, 404);
    assert.equal((await get_data(get('library.json'), {}, 'library.json')).status, 404);
    assert.equal((await get_data(new Request('https://x.test/api/data/library.json', { method: 'PUT', body: 'x' }), env, 'library.json')).status, 405);
});

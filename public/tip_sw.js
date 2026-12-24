// Offline copy of the band tip backdrop (/tip): registered by public/tip.js with scope /tip, so the rest of the app is
// untouched. Network first, like without it; when the venue's network is down or slower than TIMEOUT_MS, the copy
// kept here answers, so a reload on stage still shows the QR.
'use strict';

const CACHE = 'ktv-tip-v1';
/** What /tip needs to draw the backdrop. `/tip`, not `/tip.html`: Cloudflare redirects the .html name there. */
const ASSETS = [
    '/tip',
    '/tip.js',
    '/tipqr.wasm',
    '/favicon.ico',
    '/fonts/kanit-400-thai.woff2',
    '/fonts/kanit-400-latin.woff2',
    '/fonts/kanit-700-thai.woff2',
    '/fonts/kanit-700-latin.woff2',
];
const TIMEOUT_MS = 4000;

/** The cache key for a request this worker answers, or null to leave it to the browser. */
function cache_key(url, origin, mode) {
    const parsed = new URL(url);
    if (parsed.origin !== origin) return null;
    if (mode === 'navigate') return parsed.pathname === '/tip' || parsed.pathname === '/tip.html' ? '/tip' : null;
    return ASSETS.includes(parsed.pathname) ? parsed.pathname : null;
}

/** The network's answer, or a rejection after `ms` (a hanging venue Wi-Fi counts as down). */
function fetch_within(request, ms) {
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('timeout')), ms);
        fetch(request).then(
            (response) => (clearTimeout(timer), resolve(response)),
            (error) => (clearTimeout(timer), reject(error)),
        );
    });
}

/** A cached navigation answer must not carry the redirect it was fetched through. */
async function plain(response) {
    if (!response.redirected) return response;
    return new Response(await response.blob(), { status: response.status, statusText: response.statusText, headers: response.headers });
}

async function answer(request, key) {
    const cache = await caches.open(CACHE);
    try {
        const response = await fetch_within(request, TIMEOUT_MS);
        if (response.ok && response.type === 'basic') {
            const copy = await plain(response.clone());
            await cache.put(key, copy);
        }
        return response;
    } catch (error) {
        const kept = await cache.match(key);
        if (kept) return kept;
        throw error;
    }
}

if (typeof module !== 'undefined') {
    module.exports = { ASSETS, CACHE, TIMEOUT_MS, cache_key };
} else {
    self.addEventListener('install', (event) => {
        event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(ASSETS)).then(() => self.skipWaiting()));
    });
    self.addEventListener('activate', (event) => {
        event.waitUntil(
            caches.keys()
                .then((keys) => Promise.all(keys.filter((key) => key.startsWith('ktv-tip-') && key !== CACHE).map((key) => caches.delete(key))))
                .then(() => self.clients.claim()),
        );
    });
    self.addEventListener('fetch', (event) => {
        const { request } = event;
        if (request.method !== 'GET') return;
        const key = cache_key(request.url, self.location.origin, request.mode);
        if (key) event.respondWith(answer(request, key));
    });
}

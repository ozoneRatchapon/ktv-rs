// Song search for the phone pages (/request, /remote): the booth's own index (`/songs.txt`, built at release from
// the same library, so codes always match), ranked the way the booth search ranks. Plain script, no wasm.
'use strict';

const KtvSongSearch = (() => {
    /** Search text as the booth compares it (src/search/normalize.rs): lower case, letters and digits only, Thai tone
     *  marks (U+0E47–U+0E4D) dropped. `\p{Alphabetic}` keeps Thai vowel signs, as Rust's `is_alphanumeric` does. */
    function normalize(text) {
        return text.toLowerCase().replace(/[็-ํ]/g, '').replace(/[^\p{Alphabetic}\p{N}]/gu, '');
    }

    /** Songs the owner approved from requests (`/api/data/extras.json`, the library's format: rows
     *  `[video id, code, length, title, artist, alias]`), as index entries. Anything unreadable gives none. */
    function parse_extras(data) {
        const channels = Array.isArray(data?.channels) ? data.channels : [];
        const rows = channels.flatMap((c) => (Array.isArray(c?.songs) ? c.songs : []));
        return rows.filter((row) => Array.isArray(row) && row.length >= 5)
            .map(([, code, , title, artist, alias = '']) => parse_songs([code, title, artist, alias].map((v) => String(v).replace(/[\t\n]/g, ' ')).join('\t'))[0]);
    }

    /** The songs without those the owner hid (`/api/data/hidden.json`, `{songs: {id: {code}}}`). */
    function without_hidden(songs, data) {
        const codes = new Set(Object.values(data?.songs ?? {}).map((s) => s?.code));
        return codes.size > 0 ? songs.filter((s) => !codes.has(s.code)) : songs;
    }

    /** `/songs.txt` lines (`code \t title \t artist \t aliases`, then `mv` or `hit`) → songs with a search key per field. */
    function parse_songs(text) {
        return text.split('\n').filter(Boolean).map((line) => {
            const [code, title = '', artist = '', aliases = '', kind = ''] = line.split('\t');
            return { code, title, artist, ...(kind === 'mv' ? { mv: true } : {}), ...(kind === 'hit' ? { hit: true } : {}), keys: [normalize(title), normalize(artist), normalize(aliases)] };
        });
    }

    /** Best matches first, as on the booth: code, title (start, inside), artist, aliases, then every word somewhere. */
    function find_songs(songs, query, limit = 30) {
        const needle = normalize(query);
        if (!needle) return [];
        const words = query.split(/\s+/).map(normalize).filter(Boolean);
        const rank = ({ code, keys: [title, artist, aliases] }) => {
            if (code === query.trim()) return 0;
            if (title.startsWith(needle)) return 1;
            if (title.includes(needle)) return 2;
            if (artist.includes(needle)) return 3;
            if (aliases.includes(needle)) return 4;
            if (words.length > 1 && words.every((w) => title.includes(w) || artist.includes(w) || aliases.includes(w))) return 5;
            return -1;
        };
        return songs
            .map((song, i) => ({ song, i, r: rank(song) }))
            .filter(({ r }) => r >= 0)
            .sort((a, b) => a.r - b.r || a.i - b.i)
            .slice(0, limit)
            .map(({ song }) => song);
    }

    /** Every song a phone page may offer: the published index (R2, plan 006) first, so a song added without a deploy is
     *  findable, then the bundled one; with the approved requests, without the hidden songs. */
    async function load_songs() {
        const index = async () => {
            for (const url of ['/api/data/songs.txt', '/songs.txt']) {
                const response = await fetch(url).catch(() => null);
                const found = response?.ok ? parse_songs(await response.text()) : [];
                if (found.length > 0) return found;
            }
            return [];
        };
        const data = (name) => fetch(`/api/data/${name}.json`).then((r) => (r.ok ? r.json() : null)).catch(() => null);
        const [songs, extras, hidden] = await Promise.all([index(), data('extras'), data('hidden')]);
        return without_hidden([...songs, ...parse_extras(extras)], hidden);
    }

    /** The booth's Top hits, most viewed first (marked in the index, so a phone never works them out itself). */
    const top_hits = (songs) => songs.filter((s) => s.hit);

    /** List matches for `input` in `results` as buttons; a tap calls `on_pick(song)` and clears the list. The index
     *  loads on first use (≈200 KB compressed), so a guest who knows the code never pays for it. `hits_button`
     *  (optional) opens and closes the Top hits in the same list, for a guest with no song in mind. */
    function attach_search(input, results, on_pick, hits_button = null) {
        let loading = null;
        const songs = () => {
            loading ??= load_songs().then((found) => {
                if (found.length === 0) loading = null; // offline: the next use tries again
                return found;
            });
            return loading;
        };
        const hits_open = (open) => hits_button?.setAttribute('aria-expanded', String(open));
        const show = (found, numbered) => {
            results.scrollTop = 0;
            results.replaceChildren(...found.map((song, i) => {
                const button = document.createElement('button');
                button.type = 'button';
                const code_span = Object.assign(document.createElement('span'), { className: 'code', textContent: song.code });
                const about = [...(numbered ? [`No. ${i + 1}`] : []), song.artist, ...(song.mv ? ['MV, no karaoke yet'] : [])].join(' · ');
                const artist_span = Object.assign(document.createElement('span'), { className: 'artist', textContent: about });
                button.append(code_span, song.title, artist_span);
                button.lang = 'th';
                button.addEventListener('click', () => {
                    input.value = song.title;
                    results.replaceChildren();
                    hits_open(false);
                    on_pick(song);
                });
                const item = document.createElement('li');
                item.append(button);
                return item;
            }));
        };
        input.addEventListener('input', async () => {
            hits_open(false);
            const all = await songs();
            // Read after the wait: the guest typed on meanwhile, or opened the hits instead
            if (hits_button?.getAttribute('aria-expanded') !== 'true') show(find_songs(all, input.value), false);
        });
        hits_button?.addEventListener('click', async () => {
            const open = hits_button.getAttribute('aria-expanded') !== 'true';
            hits_open(open);
            if (!open) {
                results.replaceChildren();
                return;
            }
            input.value = '';
            const hits = top_hits(await songs());
            if (hits_button.getAttribute('aria-expanded') !== 'true') return;
            show(hits, true);
            if (hits.length === 0) {
                results.append(Object.assign(document.createElement('li'), { textContent: 'The list did not load. Try again.' }));
                hits_open(false);
            }
        });
    }

    return { attach_search, find_songs, load_songs, normalize, parse_extras, parse_songs, top_hits, without_hidden };
})();

if (typeof module !== 'undefined') module.exports = KtvSongSearch;

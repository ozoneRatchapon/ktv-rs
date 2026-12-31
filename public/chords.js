// Chord sheets for the stage (/chords, plan 010): a song's key, tempo and chords by section, in any key, following
// the tempo or the KTV-RS player open in another window of this browser. Reading, moving and spelling chords is Rust
// (chordsheet/, built to /chordsheet.wasm). Sheets come from /api/data/chords.json (approved by the owner,
// worker/chords.js) under the ones written on this device (localStorage ktv.sheets.v1).
'use strict';

const { SHEETS_STORE, THEMES, load, load_published, load_reader, store, wasm_reader } = typeof module !== 'undefined' ? require('./chord_reader.js') : KtvChordReader;
const VIEW_STORE = 'ktv.sheet_view.v1';
const OWNER_STORE = 'ktv.admin_key';
/** Without word from the player for this long, it is closed or on another device. */
const STAGE_GONE_MS = 2500;
/** Its position is trusted this long between two messages (they come every 500 ms while it is open). */
const STAGE_COAST_MS = 900;
const SIZES = [0.6, 0.75, 0.9, 1, 1.2, 1.4, 1.7, 2];
const KEYS = ['C', 'Db', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B', 'Cm', 'C#m', 'Dm', 'Ebm', 'Em', 'Fm', 'F#m', 'Gm', 'G#m', 'Am', 'Bbm', 'Bm'];
const FIRST_LOCAL_CODE = 90001;

/** Where bar number `n` (in playing order) stands at `secs` after bar 1: `{bar, beat}`; `bar` is negative before it. */
function position(secs, bpm, beats) {
    const beat = Math.floor((secs * bpm) / 60 + 1e-6);
    const bar = Math.floor(beat / beats);
    return { bar, beat: beat - bar * beats };
}

/** Tempo of a run of taps (ms): the mean gap, one decimal; null under 4 taps or outside 40-240. */
function tapped_bpm(taps) {
    if (taps.length < 4) return null;
    const bpm = 60000 / ((taps.at(-1) - taps[0]) / (taps.length - 1));
    return bpm >= 40 && bpm <= 240 ? Math.round(bpm * 10) / 10 : null;
}

/** The player's position now, from its last two messages: it coasts only while they show it moving. */
function stage_secs(last, now_ms) {
    const age = now_ms - last.at;
    return last.moving ? last.secs + Math.min(age, STAGE_COAST_MS) / 1000 : last.secs;
}

function main() {
    const $ = (id) => document.getElementById(id);
    const element = (tag, props = {}, ...children) => {
        const node = Object.assign(document.createElement(tag), props);
        node.append(...children);
        return node;
    };
    const say = (text, error = false) => {
        $('note').textContent = text;
        $('note').classList.toggle('error', error);
    };

    let read = null; // wasm reader, once loaded
    let published = {};
    let drafts = load(SHEETS_STORE);
    const view = { size: 1, shift: {}, ...load(VIEW_STORE) };
    let songs = new Map(); // code -> songbook entry
    let song = null; // { code, title, artist }
    let sheet = null; // the open song's sheet as stored
    let drawn = null; // what the wasm made of it
    let bars = []; // bar elements, by `section:bar`
    let playing = null; // performance.now() of bar 1
    let lit = [];
    let stage = null; // { code, secs, at, moving }
    let follow = true; // follow the player whenever it is there
    let taps = [];
    let wake = null;

    const saved = (code) => drafts[code] ?? published[code] ?? null;
    const facts = (s) => [s.key, s.bpm ? `${Math.round(s.bpm)} BPM` : null, THEMES[s.theme]?.split(' · ')[1]].filter(Boolean).join(' · ');
    const owner_key = () => localStorage.getItem(OWNER_STORE);
    const on_stage = () => stage !== null && performance.now() - stage.at < STAGE_GONE_MS;
    const following = () => follow && on_stage() && song !== null && stage.code === song.code;

    // ---- list ----
    const theme_options = () => [element('option', { value: '', textContent: 'Theme?' }), ...Object.entries(THEMES).map(([value, textContent]) => element('option', { value, textContent }))];
    const publish = (code, value) => fetch('/api/admin/chords', {
        method: 'POST',
        headers: { 'content-type': 'application/json', authorization: `Bearer ${owner_key()}` },
        body: JSON.stringify({ ...value, code, action: 'publish' }),
    }).then((r) => r.status, () => 0);
    const theme_picker = (code) => {
        const select = element('select', { name: `theme_${code}` }, ...theme_options());
        select.setAttribute('aria-label', `What ${published[code].title || code} is about`);
        select.value = published[code].theme ?? '';
        select.addEventListener('change', async () => {
            select.disabled = true;
            const value = { ...published[code], theme: select.value || null };
            const status = await publish(code, value);
            select.disabled = false;
            if (status === 200) {
                published[code] = value;
                return say(`Saved: ${value.title || code}`);
            }
            select.value = published[code].theme ?? '';
            say(status === 401 ? 'The owner key saved in this browser is wrong. Open /approve and enter it again.' : 'Could not save the theme. Try again.', true);
        });
        return select;
    };
    const show_list = () => {
        const all = Object.entries({ ...published, ...drafts }).sort(([, a], [, b]) => (a.title ?? '').localeCompare(b.title ?? '', 'th'));
        $('written').replaceChildren(...all.map(([code, s]) => {
            const button = element('button', { type: 'button', lang: 'th' },
                element('span', { className: 'code', textContent: code }), s.title || code,
                element('span', { className: 'facts', textContent: facts(s) }),
                element('span', { className: 'artist', textContent: drafts[code] ? `${s.artist ?? ''} · on this device` : s.artist ?? '' }));
            button.addEventListener('click', () => open({ code, title: s.title, artist: s.artist }));
            const item = element('li', {}, button);
            // The owner sets themes from the list, one tap each (a sheet only on this device is published from its page)
            if (owner_key() && published[code] && !drafts[code]) item.append(theme_picker(code));
            return item;
        }));
        $('written_count').textContent = `(${all.length})`;
    };

    // ---- sheet ----
    const shift_of = () => (song ? view.shift[song.code] ?? 0 : 0);
    const draw = () => {
        if (!read || !sheet) return;
        const answer = read(sheet.key, sheet.text ?? '', shift_of());
        if (answer.error) {
            say(answer.error, true);
            return;
        }
        if ($('note').classList.contains('error')) say('');
        drawn = answer;
        bars = drawn.sections.map((section) => section.bars.map((bar) =>
            element('button', { type: 'button', className: 'bar' }, ...bar.map(([text, share]) => {
                const span = element('span', { textContent: text });
                span.style.setProperty('--share', share);
                return span;
            }))));
        // A tap on a bar plays from there (its first time through)
        bars.forEach((row, s) => row.forEach((node, b) => node.addEventListener('click', () => {
            const at = drawn.order.findIndex(([x, y]) => x === s && y === b);
            if (sheet.bpm && !following()) start_at(at);
        })));
        $('sheet').replaceChildren(...drawn.sections.map((section, s) => element('div', { className: 'section' },
            element('h3', { textContent: section.times > 1 ? `${section.name} ×${section.times}`.trim() : section.name }),
            element('div', { className: 'bars' }, ...bars[s]))));
        lit = [];
        const shown = drawn.key ?? (drawn.guess && shift_of() === 0 ? `${drawn.guess}?` : null);
        $('key').textContent = shown ?? (shift_of() ? `${shift_of() > 0 ? '+' : ''}${shift_of()}` : '–');
        $('original').hidden = shift_of() === 0;
        $('tempo').textContent = sheet.bpm ? `${sheet.bpm} BPM · ${sheet.beats ?? 4}/${sheet.beats === 6 ? 8 : 4}` : 'No tempo yet: Edit, then tap the beat';
        $('play').disabled = !sheet.bpm || drawn.order.length === 0;
        document.documentElement.style.setProperty('--size', view.size);
        const guess = !sheet.key && drawn.guess;
        $('use_guess').hidden = !guess;
        $('use_guess').textContent = guess ? `Sounds like ${drawn.guess}: use it as the key` : '';
    };

    const fill_editor = () => {
        $('key_input').value = sheet.key ?? '';
        $('bpm').value = sheet.bpm ?? '';
        $('beats').value = String(sheet.beats ?? 4);
        $('start').value = sheet.start_secs ?? '';
        $('theme').value = sheet.theme ?? '';
        $('text').value = sheet.text ?? '';
        $('discard').hidden = !drafts[song.code];
        $('send').textContent = owner_key() ? 'Publish to every screen' : 'Send to the owner';
    };

    /** `by_player`: the player moved on to this song. The editor stays shut, or the next song could not follow. */
    const open = (next, by_player = false) => {
        stop();
        const known = songs.get(next.code);
        song = { code: next.code, title: known?.title ?? next.title ?? '', artist: known?.artist ?? next.artist ?? '' };
        sheet = { key: null, bpm: null, beats: 4, start_secs: null, text: '', theme: published[song.code]?.theme ?? null, ...saved(song.code) };
        taps = [];
        $('tap').textContent = 'Tap';
        history.replaceState(null, '', `#${song.code}`);
        $('song').hidden = false;
        $('list').hidden = true;
        $('song_title').textContent = [song.title || `#${song.code}`, song.artist].filter(Boolean).join(' · ');
        $('editor').hidden = by_player || saved(song.code) !== null;
        say(saved(song.code) ? '' : 'No chord sheet yet. Write one with Edit: a key and a tempo alone are useful too.');
        fill_editor();
        draw();
    };

    const close = () => {
        stop();
        song = null;
        sheet = null;
        follow = false;
        history.replaceState(null, '', location.pathname);
        $('song').hidden = true;
        $('list').hidden = false;
        say('');
        show_list();
    };

    // ---- clock ----
    const light = (at) => {
        const [now, next] = [drawn.order[at], drawn.order[at + 1]].map((o) => (o ? bars[o[0]][o[1]] : null));
        if (lit[0] === now && lit[1] === next) return;
        for (const node of lit) node?.classList.remove('now', 'next');
        now?.classList.add('now');
        if (next !== now) next?.classList.add('next');
        // Two lines ahead stay in view: the bar sounding sits in the upper third
        if (now && lit[0] !== now) {
            const box = now.getBoundingClientRect();
            if (box.top < innerHeight * 0.18 || box.bottom > innerHeight * 0.6) scrollBy({ top: box.top - innerHeight * 0.3, behavior: 'smooth' });
        }
        lit = [now, next];
    };
    const stop = () => {
        playing = null;
        if (drawn) light(-2);
        $('count').textContent = '';
        $('play').textContent = '▶ Play';
        wake?.release?.().catch(() => {});
        wake = null;
    };
    const start_at = (bar) => {
        const bar_ms = (60000 / sheet.bpm) * (sheet.beats ?? 4);
        // One bar counted in, then `bar`
        playing = performance.now() + bar_ms - bar * bar_ms;
        $('play').textContent = '■ Stop';
        // The screen stays on while a sheet plays (where the browser can)
        navigator.wakeLock?.request('screen').then((lock) => {
            if (playing === null) return lock.release();
            wake = lock;
        }).catch(() => {});
    };
    const tick = () => {
        requestAnimationFrame(tick);
        const there = on_stage();
        $('follow').hidden = !there;
        $('follow').setAttribute('aria-pressed', String(follow));
        $('start_now_label').hidden = !(there && song && stage.code === song.code);
        if (!drawn || !sheet?.bpm) return;
        const beats = sheet.beats ?? 4;
        let secs;
        if (following()) {
            if (sheet.start_secs === null) return;
            if (playing !== null) stop();
            secs = stage_secs(stage, performance.now()) - sheet.start_secs;
        } else if (playing !== null) {
            secs = (performance.now() - playing) / 1000;
        } else {
            return;
        }
        const { bar, beat } = position(secs, sheet.bpm, beats);
        if (playing !== null && bar >= drawn.order.length) return stop();
        light(bar);
        $('count').textContent = bar >= -1 && bar < drawn.order.length ? String(beat + 1) : '';
    };

    // The player in another window of this browser says what it plays and where (src/components/chord_sheet.rs)
    if ('BroadcastChannel' in globalThis) {
        new BroadcastChannel('ktv.stage').addEventListener('message', (event) => {
            let msg;
            try {
                msg = JSON.parse(event.data);
            } catch {
                return;
            }
            if (typeof msg?.code !== 'string' || !Number.isFinite(msg.secs)) return;
            const changed = stage?.code !== msg.code;
            const step = changed ? 0 : msg.secs - stage.secs;
            stage = { code: msg.code, secs: msg.secs, at: performance.now(), moving: step > 0.05 && step < 3 };
            // The next song's sheet comes up by itself, but never over one being written
            if (changed && follow && song?.code !== msg.code && $('editor').hidden) open({ code: msg.code }, true);
        });
    }

    // ---- controls ----
    const set_shift = (n) => {
        view.shift[song.code] = n;
        if (n === 0) delete view.shift[song.code];
        store(VIEW_STORE, view);
        draw();
    };
    // -5 to +6: every key once
    const step = (by) => set_shift(((shift_of() + by + 5 + 12) % 12) - 5);
    $('lower').addEventListener('click', () => step(-1));
    $('higher').addEventListener('click', () => step(1));
    $('original').addEventListener('click', () => set_shift(0));
    const resize = (by) => {
        const at = SIZES.indexOf(view.size) < 0 ? 3 : SIZES.indexOf(view.size);
        view.size = SIZES[Math.min(SIZES.length - 1, Math.max(0, at + by))];
        store(VIEW_STORE, view);
        draw();
    };
    $('smaller').addEventListener('click', () => resize(-1));
    $('bigger').addEventListener('click', () => resize(1));
    $('play').addEventListener('click', () => {
        if (playing !== null) return stop();
        follow = false;
        start_at(0);
    });
    $('follow').addEventListener('click', () => {
        follow = !follow;
        if (!follow) return stop();
        if (stage && song?.code !== stage.code && $('editor').hidden) open({ code: stage.code }, true);
        else if (sheet && sheet.start_secs === null) say('Say where bar 1 is first: Edit, then press "Bar 1 is now" as it comes.');
    });
    $('edit').addEventListener('click', () => { $('editor').hidden = !$('editor').hidden; });
    $('close').addEventListener('click', close);

    // ---- editor: the sheet below redraws as it is typed ----
    $('key_input').append(element('option', { value: '', textContent: '?' }), ...KEYS.map((k) => element('option', { textContent: k })));
    $('theme').append(...theme_options());
    const number = (id) => ($(id).value === '' || !Number.isFinite($(id).valueAsNumber) ? null : $(id).valueAsNumber);
    const from_editor = () => {
        sheet = { key: $('key_input').value || null, bpm: number('bpm'), beats: Number($('beats').value), start_secs: number('start'), text: $('text').value, theme: $('theme').value || null };
        draw();
    };
    $('editor').addEventListener('input', from_editor);
    $('use_guess').addEventListener('click', () => {
        $('key_input').value = drawn.guess;
        from_editor();
    });
    $('tap').addEventListener('click', () => {
        const now = performance.now();
        if (taps.length > 0 && now - taps.at(-1) > 2000) taps = [];
        taps = [...taps, now].slice(-16);
        const bpm = tapped_bpm(taps);
        $('tap').textContent = bpm ? `Tap (${bpm})` : `Tap ${Math.max(1, 4 - taps.length)} more`;
        if (bpm) {
            $('bpm').value = bpm;
            from_editor();
        }
    });
    $('start_now').addEventListener('click', () => {
        $('start').value = Math.round(Math.max(0, stage_secs(stage, performance.now())) * 100) / 100;
        follow = true;
        from_editor();
    });

    /** The sheet as it may be kept, or null after saying what to fix. */
    const checked = () => {
        const answer = read?.(sheet.key, sheet.text, 0);
        if (!answer) say('Still loading. Try again in a moment.', true);
        else if (answer.error) say(answer.error, true);
        else if (!$('editor').checkValidity()) $('editor').reportValidity();
        else if (!sheet.key && !sheet.bpm && !sheet.text.trim()) say('Nothing to save yet: a key, a tempo or some chords.', true);
        else return { ...sheet, text: sheet.text.trim(), title: song.title, artist: song.artist };
        return null;
    };
    const keep = (value) => {
        // Another window may have written since: change only this song
        drafts = load(SHEETS_STORE);
        if (value) drafts[song.code] = value;
        else delete drafts[song.code];
        $('discard').hidden = !value;
        return store(SHEETS_STORE, drafts);
    };
    $('editor').addEventListener('submit', (event) => {
        event.preventDefault();
        const value = checked();
        if (!value) return;
        say(keep(value) ? 'Saved on this device.' : 'This browser could not save it (private window?).');
        $('editor').hidden = true;
    });
    $('send').addEventListener('click', async () => {
        const value = checked();
        if (!value) return;
        const { code } = song;
        keep(value);
        $('send').disabled = true;
        say('Sending…');
        const key = owner_key();
        const status = await (key ? publish(code, value) : fetch('/api/chord_sheet', {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ ...value, code }),
        }).then((r) => r.status, () => 0));
        $('send').disabled = false;
        if (status === 200 && key) {
            published[code] = value;
            if (song?.code === code) keep(null);
            return say('Published: every screen has it after a reload.');
        }
        if (status === 200) return say('Sent to the owner. It stays on this device meanwhile.');
        if (status === 401) return say('The owner key saved in this browser is wrong. Open /approve and enter it again.', true);
        say(status === 429 ? "The owner's list is full right now. It is saved on this device." : 'Could not send it. It is saved on this device; try again.', true);
    });
    $('discard').addEventListener('click', () => {
        keep(null);
        open(song);
    });

    // ---- start ----
    $('find').addEventListener('submit', (event) => event.preventDefault());
    KtvSongSearch.attach_search($('song_search'), $('results'), (picked) => {
        follow = false;
        songs.set(picked.code, picked);
        $('song_search').value = '';
        open(picked);
    });
    const code_of_hash = () => {
        const code = location.hash.slice(1);
        return /^\d{5}$/.test(code) && Number(code) < FIRST_LOCAL_CODE ? code : null;
    };
    const start = async () => {
        const [reader, sheets] = await Promise.all([load_reader(), load_published()]);
        if (!reader) return say('Could not load the chord reader. Reload the page.', true);
        read = reader;
        published = sheets;
        show_list();
        if (song) open(song);
        else if (code_of_hash()) open({ code: code_of_hash() });
        // Titles for a sheet opened by its code (a link from the player)
        songs = new Map((await KtvSongSearch.load_songs()).map((s) => [s.code, s]));
        if (song && songs.has(song.code)) {
            song = { ...song, title: songs.get(song.code).title, artist: songs.get(song.code).artist };
            $('song_title').textContent = [song.title, song.artist].filter(Boolean).join(' · ');
        }
    };
    addEventListener('hashchange', () => {
        const code = code_of_hash();
        if (code && code !== song?.code) open({ code });
    });
    tick();
    start();
}

if (typeof module !== 'undefined') module.exports = { position, stage_secs, tapped_bpm, wasm_reader };
else main();

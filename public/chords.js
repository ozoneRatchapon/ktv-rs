// Chord sheets for the stage (/chords, plan 010): a song's key, tempo and chords by section, in any key, following
// the tempo or the KTV-RS player: in another window of this browser, or on another device over the booth's room
// (/chords#r=<room>, from the phone remote's QR). Reading, moving and spelling chords is Rust
// (chordsheet/, built to /chordsheet.wasm). Sheets come from /api/data/chords.json (approved by the owner,
// worker/chords.js) under the ones written on this device (localStorage ktv.sheets.v1).
'use strict';

const { SHEETS_STORE, THEMES, load, load_published, load_reader, store, wasm_reader } = typeof module !== 'undefined' ? require('./chord_reader.js') : KtvChordReader;
const { open_room, parse_room } = typeof module !== 'undefined' ? require('./room_link.js') : KtvRoomLink;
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

/** The player's position now: it coasts only while it moves, for `coast_ms` after its last message (without limit over
 *  a room, where the booth speaks up when the count goes wrong). */
function stage_secs(last, now_ms, coast_ms = STAGE_COAST_MS) {
    const age = now_ms - last.at;
    return last.moving ? last.secs + Math.min(age, coast_ms) / 1000 : last.secs;
}

/** Second of bar 1 when the bar sounding at `secs` is one of `bars` (its places in the playing order): the place nearest
 *  `expected` (a bar number), else the first; null when the song is not that far yet. */
function start_from_tap(secs, bars, bar_secs, expected = null) {
    const fits = bars.filter((bar) => secs - bar * bar_secs >= 0);
    if (fits.length === 0) return null;
    const bar = expected === null ? fits[0] : fits.reduce((best, b) => (Math.abs(b - expected) < Math.abs(best - expected) ? b : best));
    return Math.round((secs - bar * bar_secs) * 100) / 100;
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
    const view = { size: 1, shift: {}, start: {}, ...load(VIEW_STORE) }; // start: bar 1 as tapped on this device
    let songs = new Map(); // code -> songbook entry
    let song = null; // { code, title, artist }
    let sheet = null; // the open song's sheet as stored
    let drawn = null; // what the wasm made of it
    let bars = []; // bar elements, by `section:bar`
    let playing = null; // performance.now() of bar 1
    let lit = [];
    let stage = null; // { code, secs, at, moving }; over a room `secs` is null until the booth says it
    const room = parse_room(location.hash);
    let link = null; // the room's connection
    const booth = { online: false, state: null };
    let follow = true; // follow the player whenever it is there
    let taps = [];
    let wake = null;

    const saved = (code) => drafts[code] ?? published[code] ?? null;
    const facts = (s) => [s.key, s.bpm ? `${Math.round(s.bpm)} BPM` : null, THEMES[s.theme]?.split(' · ')[1]].filter(Boolean).join(' · ');
    const owner_key = () => localStorage.getItem(OWNER_STORE);
    const on_stage = () => stage !== null && (room ? booth.online : performance.now() - stage.at < STAGE_GONE_MS);
    const stage_now = () => stage_secs(stage, performance.now(), room ? Infinity : STAGE_COAST_MS);
    const following = () => follow && on_stage() && song !== null && stage.code === song.code;
    /** Following, and the bars can: where bar 1 is in the song, and where the song is, are both known. */
    const synced = () => following() && stage.secs !== null && Boolean(sheet?.bpm) && sheet.start_secs !== null;
    const bar_secs = () => (60 / sheet.bpm) * (sheet.beats ?? 4);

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
        // A tap on a bar plays from there (its first time through). While following it means "this bar sounds now"
        bars.forEach((row, s) => row.forEach((node, b) => node.addEventListener('click', () => {
            const places = drawn.order.flatMap(([x, y], i) => (x === s && y === b ? [i] : []));
            if (!sheet.bpm) return;
            if (following() && stage.secs !== null) sync_to(places);
            else start_at(places[0]);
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

    /** The bar sounding now, tapped: the bars follow the song from here on, on this device. */
    const sync_to = (places) => {
        const expected = sheet.start_secs === null ? null : (stage_now() - sheet.start_secs) / bar_secs();
        const start = start_from_tap(stage_now(), places, bar_secs(), expected);
        if (start === null) return say('The song is not that far yet. Tap the bar you hear now.', true);
        sheet.start_secs = start;
        view.start[song.code] = start;
        store(VIEW_STORE, view);
        $('start').value = start;
        say(owner_key() ? 'Following from this bar. Edit, then Publish, gives it to every screen.' : 'Following from this bar. A little off? Tap again.');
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
        sheet.start_secs = view.start[song.code] ?? sheet.start_secs ?? null;
        const custom = Number(song.code) >= FIRST_LOCAL_CODE; // added on the booth: no sheet can be kept for it
        taps = [];
        $('tap').textContent = 'Tap';
        if (!room) history.replaceState(null, '', `#${song.code}`);
        $('song').hidden = false;
        $('list').hidden = true;
        $('song_title').textContent = [song.title || `#${song.code}`, song.artist].filter(Boolean).join(' · ');
        $('editor').hidden = by_player || custom || saved(song.code) !== null;
        $('edit').hidden = custom;
        if (custom) say('This song was added on the booth, so it has no chord sheet.');
        else if (!saved(song.code)) say('No chord sheet yet. Write one with Edit: a key and a tempo alone are useful too.');
        else say(by_player && sheet.bpm && sheet.text && sheet.start_secs === null ? 'Tap the bar you hear now: the chords then follow the song.' : '');
        fill_editor();
        draw();
    };

    const close = () => {
        stop();
        song = null;
        sheet = null;
        follow = false;
        if (!room) history.replaceState(null, '', location.pathname);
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
        $('booth_song').hidden = !(room && there && !following() && $('editor').hidden);
        $('start_now_label').hidden = !(there && stage.secs !== null && song && stage.code === song.code);
        if (!drawn || !sheet?.bpm) return;
        const beats = sheet.beats ?? 4;
        let secs;
        if (synced()) {
            if (playing !== null) stop();
            secs = stage_now() - sheet.start_secs;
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
    if (!room && 'BroadcastChannel' in globalThis) {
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

    // Or the booth on another device says it, over its room (src/components/phone_remote.rs)
    const show_booth = () => {
        const { online, state } = booth;
        const name = state?.room ? ` · ${state.room}` : '';
        $('booth_status').textContent = link?.closed_for_good() || (online ? `${state?.now ? 'Following the booth' : 'Nothing on stage'}${name}` : link?.is_open() ? 'The booth is offline' : 'Connecting…');
        $('booth_status').dataset.online = String(online);
        const next = state?.next?.[0];
        const key = next && saved(next.code)?.key;
        $('booth_next').textContent = next ? `Next: ${next.title}${key ? ` · ${key}` : ''}` : '';
    };
    const show_stage = () => {
        follow = true;
        if (stage && song?.code !== stage.code && $('editor').hidden) open({ ...booth.state?.now, code: stage.code }, true);
    };
    const on_room_text = (text) => {
        let msg;
        try {
            msg = JSON.parse(text);
        } catch {
            return;
        }
        if (msg?.t === 'at' && typeof msg.code === 'string' && Number.isFinite(msg.secs)) {
            stage = { code: msg.code, secs: msg.secs, at: performance.now(), moving: msg.moving === true };
        }
        if (msg?.t === 'online' || msg?.t === 'state') booth.online = msg.online === true;
        if (msg?.t === 'state') {
            booth.state = msg.state ?? null;
            const now = booth.state?.now?.code ?? null;
            if (now === null) stage = null;
            else if (stage?.code !== now) {
                stage = { code: now, secs: null, at: performance.now(), moving: false };
                if (follow) show_stage();
            }
        }
        show_booth();
    };
    // The screen stays on beside a player for the whole show (the browser lets go of it when the page is hidden)
    const stay_on = () => {
        if (!document.hidden) navigator.wakeLock?.request('screen').catch(() => {});
    };
    const join_room = () => {
        $('booth').hidden = false;
        link = open_room(room, 'sheet', on_room_text, () => {
            if (!link?.is_open()) booth.online = false;
            show_booth();
        });
        stay_on();
        document.addEventListener('visibilitychange', stay_on);
    };
    $('booth_song').addEventListener('click', show_stage);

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
        // With no bar 1 yet it plays by tempo and the next song still comes up by itself
        if (synced()) follow = false;
        start_at(0);
    });
    $('follow').addEventListener('click', () => {
        follow = !follow;
        if (!follow) return stop();
        if (stage && song?.code !== stage.code && $('editor').hidden) open({ code: stage.code }, true);
        else if (sheet && sheet.start_secs === null) say('Tap the bar you hear now: the chords then follow the song.');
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
        $('start').value = Math.round(Math.max(0, stage_now()) * 100) / 100;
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
        // The sheet says where bar 1 is from here on
        delete view.start[song.code];
        store(VIEW_STORE, view);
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
        return !room && /^\d{5}$/.test(code) && Number(code) < FIRST_LOCAL_CODE ? code : null;
    };
    const start = async () => {
        const [reader, sheets] = await Promise.all([load_reader(), load_published()]);
        if (!reader) return say('Could not load the chord reader. Reload the page.', true);
        read = reader;
        published = sheets;
        show_list();
        if (song) open(song);
        else if (code_of_hash()) open({ code: code_of_hash() });
        // Only now: the song on stage opens with its sheet
        if (room) join_room();
        // Titles for a sheet opened by its code (a link from the player)
        songs = new Map((await KtvSongSearch.load_songs()).map((s) => [s.code, s]));
        if (song && songs.has(song.code)) {
            song = { ...song, title: songs.get(song.code).title, artist: songs.get(song.code).artist };
            $('song_title').textContent = [song.title, song.artist].filter(Boolean).join(' · ');
        }
    };
    addEventListener('hashchange', () => {
        if (parse_room(location.hash) !== room) return location.reload();
        const code = code_of_hash();
        if (code && code !== song?.code) open({ code });
    });
    tick();
    start();
}

if (typeof module !== 'undefined') module.exports = { position, stage_secs, start_from_tap, tapped_bpm, wasm_reader };
else main();

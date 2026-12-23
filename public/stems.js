// Stem mixer (plan 005 S2, S3a, S3b, S4b, M1): sends a song file to the `stems serve` helper on this computer, then plays its
// lead, backing, drums, bass, (guitar, piano) and other stems together with mute / solo / volume per stem and an A-B loop. Plain script, like the phone
// pages. The helper only answers this site's origin (stems/src/serve/http.rs).
'use strict';

const HELPER = 'http://127.0.0.1:7878';
const STEMS = [
    { file: 'lead.wav', name: 'Lead vocal' },
    { file: 'backing.wav', name: 'Backing vocals' },
    { file: 'drums.wav', name: 'Drums' },
    { file: 'bass.wav', name: 'Bass' },
    // Only when the song was split with guitar and piano (a helper started with --guitar-piano)
    { file: 'guitar.wav', name: 'Guitar' },
    { file: 'piano.wav', name: 'Piano' },
    { file: 'other.wav', name: 'Other (guitars, keys…)' },
];
/** The helper's steps in order (`step` of a running job) and what each one does. */
const STEPS = [
    ['voices', 'Finding the voices'],
    ['lead', 'Splitting lead from backing'],
    ['drums', 'Finding the drums'],
    ['bass', 'Splitting bass from the rest'],
    ['guitar', 'Finding drums, bass, guitar and piano'],
];

/** The steps of a split: one Demucs step for guitar and piano, else the drums and bass steps. */
function steps_for(guitar_piano) {
    const skipped = guitar_piano ? ['drums', 'bass'] : ['guitar'];
    return STEPS.filter(([step]) => !skipped.includes(step));
}

/** The page's stems a finished job gave (`files` of `GET /jobs/<n>`), in mixer order; `other` says what is left in it. */
function stems_of(files) {
    const guitar = files.includes('guitar.wav');
    return STEMS.filter((s) => files.includes(s.file)).map((s) => (s.file === 'other.wav' && guitar ? { ...s, name: 'Other (keys, strings, synths…)' } : s));
}
/** Shortest A-B loop, seconds. */
const MIN_LOOP = 0.2;

/** Gain per track: soloed tracks only when any is soloed, else every unmuted track; each at its volume. */
function gains(tracks) {
    const soloing = tracks.some((t) => t.solo);
    return tracks.map((t) => {
        const on = soloing ? t.solo : !t.muted;
        return on ? t.volume : 0;
    });
}

/** Progress bar value 0..1 and its label for a job state from `GET /jobs/<n>`. `demucs`: the helper runs the one
 *  Demucs step (asked for guitar and piano, or a helper that does drums and bass with it too); `guitar_piano`: asked. */
function job_progress(job, demucs = false, guitar_piano = demucs) {
    const steps = steps_for(demucs);
    switch (job.state) {
        case 'queued':
            return { fraction: 0, text: 'Waiting for the splitter' };
        case 'running': {
            const index = Math.max(0, steps.findIndex(([step]) => step === job.step));
            const part = job.total > 0 ? job.done / job.total : 0;
            const [step, label] = steps[index];
            const text = step === 'guitar' && !guitar_piano ? 'Finding the drums and bass' : label;
            return { fraction: (index + part) / steps.length, text: `${text} ${job.done}/${job.total}` };
        }
        case 'done':
            return { fraction: 1, text: 'Loading the stems' };
        default:
            return { fraction: 0, text: job.error ? `Split failed: ${job.error}` : 'Split failed' };
    }
}

/** `n` peak levels (0..1) of `samples`, one per equal slice. */
function peaks(samples, n) {
    const out = new Float32Array(n);
    const size = samples.length / n;
    for (let i = 0; i < n; i++) {
        let peak = 0;
        for (let j = Math.floor(i * size); j < Math.floor((i + 1) * size); j++) peak = Math.max(peak, Math.abs(samples[j]));
        out[i] = Math.min(peak, 1);
    }
    return out;
}

function format_time(secs) {
    const whole = Math.max(0, Math.floor(secs));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/** The loop between two marks in either order, inside the song, or null if unset or too short. */
function loop_range(a, b, duration) {
    if (a == null || b == null) return null;
    const [start, end] = [Math.max(0, Math.min(a, b)), Math.min(duration, Math.max(a, b))];
    return end - start >= MIN_LOOP ? { start, end } : null;
}

/** A tap marks a turn this many seconds before it is heard: the time it takes to hear the new singer and press. */
const REACTION = 0.15;
/** Turns closer than this (seconds) are the same tap. */
const SAME_TAP = 0.3;
/** Fade between singers' turns (seconds). */
const TURN_FADE = 0.03;

/** Turns `[{ at, singer }]` sorted, the first at 0, and no two in a row for the same singer. */
function tidy_turns(turns) {
    const sorted = [...turns].sort((x, y) => x.at - y.at);
    const out = [{ at: 0, singer: sorted[0]?.singer ?? 1 }];
    for (const t of sorted.slice(1)) if (t.at > 0 && t.singer !== out.at(-1).singer) out.push({ at: t.at, singer: t.singer });
    return out;
}

/** `singer` sings from `at` on (until the next turn); a tap near an earlier one replaces it. */
function add_turn(turns, at, singer) {
    const kept = turns.filter((t) => Math.abs(t.at - at) >= SAME_TAP);
    const start = at < SAME_TAP ? 0 : at;
    return tidy_turns([...kept.filter((t) => t.at !== start), { at: start, singer }]);
}

/** The other singer for the `index`th turn (neighbours of the same singer merge into it). */
function flip_turn(turns, index) {
    return tidy_turns(turns.map((t, i) => (i === index ? { ...t, singer: 3 - t.singer } : t)));
}

/** Index of the turn playing at `at`. */
function turn_at(turns, at) {
    let index = 0;
    turns.forEach((t, i) => {
        if (t.at <= at) index = i;
    });
    return index;
}

/** Per sample, how much of the lead is singer 2's (0 or 1, faded over TURN_FADE at each change). */
function singer_two_gain(turns, length, sample_rate) {
    const gain = new Float32Array(length);
    const fade = Math.max(1, Math.round(TURN_FADE * sample_rate));
    turns.forEach((t, i) => {
        const from = Math.min(length, Math.round(t.at * sample_rate));
        const to = Math.min(length, i + 1 < turns.length ? Math.round(turns[i + 1].at * sample_rate) : length);
        gain.fill(t.singer === 2 ? 1 : 0, from, to);
    });
    for (const t of turns.slice(1)) {
        const centre = Math.round(t.at * sample_rate);
        const [from, to] = [Math.max(0, centre - fade / 2), Math.min(length, centre + fade / 2)];
        const [a, b] = [gain[Math.max(0, from - 1)], gain[Math.min(length - 1, to)]];
        for (let i = from; i < to; i++) gain[i] = a + ((b - a) * (i - from + 0.5)) / (to - from);
    }
    return gain;
}

/** Two copies of the lead's channels: singer 1's part and singer 2's part (they add up to the lead). */
function split_lead(channels, turns, sample_rate) {
    const gain = singer_two_gain(turns, channels[0].length, sample_rate);
    const part = (two) => channels.map((ch) => ch.map((v, i) => v * (two ? gain[i] : 1 - gain[i])));
    return [part(false), part(true)];
}

/** 32-bit float WAV of `channels`. */
function encode_wav(channels, sample_rate) {
    const [frames, count] = [channels[0].length, channels.length];
    const view = new DataView(new ArrayBuffer(44 + frames * count * 4));
    const text = (at, s) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
    text(0, 'RIFF');
    view.setUint32(4, 36 + frames * count * 4, true);
    text(8, 'WAVEfmt ');
    view.setUint32(16, 16, true);
    view.setUint16(20, 3, true);
    view.setUint16(22, count, true);
    view.setUint32(24, sample_rate, true);
    view.setUint32(28, sample_rate * count * 4, true);
    view.setUint16(32, count * 4, true);
    view.setUint16(34, 32, true);
    text(36, 'data');
    view.setUint32(40, frames * count * 4, true);
    for (let i = 0; i < frames; i++) for (let c = 0; c < count; c++) view.setFloat32(44 + (i * count + c) * 4, channels[c][i], true);
    return new Blob([view.buffer], { type: 'audio/wav' });
}

/** Plays several equal-length AudioBuffers in lockstep. Times are song seconds; at a slower `rate` the buffers are
 *  stretched copies (public/stretch.js), so song time = buffer time * rate. */
class Mixer {
    constructor(ctx, buffers) {
        this.ctx = ctx;
        this.buffers = buffers;
        this.rate = 1;
        this.duration = Math.max(...buffers.map((b) => b.duration));
        this.nodes = buffers.map(() => {
            const gain = ctx.createGain();
            gain.connect(ctx.destination);
            return gain;
        });
        this.sources = [];
        this.offset = 0;
        this.started_at = null;
        this.loop = null;
    }

    get playing() {
        return this.started_at !== null;
    }

    /** Seconds into the song now (wrapped into the loop while looping). */
    position() {
        if (!this.playing) return this.offset;
        const at = this.offset + (this.ctx.currentTime - this.started_at) * this.rate;
        if (this.loop && at >= this.loop.end) {
            const span = this.loop.end - this.loop.start;
            return this.loop.start + ((at - this.loop.start) % span);
        }
        return Math.min(at, this.duration);
    }

    set_gains(values) {
        values.forEach((v, i) => this.nodes[i].gain.setTargetAtTime(v, this.ctx.currentTime, 0.01));
    }

    play() {
        if (this.playing) return;
        if (this.offset >= this.duration) this.offset = 0;
        if (this.loop && (this.offset < this.loop.start || this.offset >= this.loop.end)) this.offset = this.loop.start;
        const when = this.ctx.currentTime + 0.05;
        this.sources = this.buffers.map((buffer, i) => {
            const source = this.ctx.createBufferSource();
            source.buffer = buffer;
            if (this.loop) Object.assign(source, { loop: true, loopStart: this.loop.start / this.rate, loopEnd: this.loop.end / this.rate });
            source.connect(this.nodes[i]);
            source.start(when, this.offset / this.rate);
            return source;
        });
        this.sources[0].onended = () => {
            if (this.playing && !this.loop) this.stop(this.duration);
        };
        this.started_at = when;
    }

    /** Stops and stays at `at` (default: where it is). */
    stop(at = this.position()) {
        this.sources.forEach((s) => {
            s.onended = null;
            s.stop();
        });
        this.sources = [];
        this.started_at = null;
        this.offset = at;
    }

    seek(at) {
        const playing = this.playing;
        if (playing) this.stop();
        this.offset = Math.max(0, Math.min(at, this.duration));
        if (playing) this.play();
    }

    set_loop(range) {
        const at = this.position();
        const playing = this.playing;
        if (playing) this.stop(at);
        this.loop = range;
        if (playing) this.play();
    }

    /** Plays `buffers` (the stems stretched to `rate`) from the same place in the song. */
    set_speed(buffers, rate) {
        const at = this.position();
        const playing = this.playing;
        if (playing) this.stop(at);
        Object.assign(this, { buffers, rate });
        if (playing) this.play();
    }
}

/** Speeds offered, as a fraction of normal. */
const SPEEDS = [1, 0.9, 0.8, 0.7, 0.6, 0.5];
/** Furthest key change each way, in semitones (half steps). */
const KEYS = 6;

/** `semitones` from the song's key as shown: "Original key", "+2", "−3" (a minus sign, not a hyphen). */
function key_label(semitones) {
    if (semitones === 0) return 'Original key';
    return semitones > 0 ? `+${semitones}` : `\u2212${-semitones}`;
}

/** The key one step `by` (+1 / -1) from `semitones`, kept within ±KEYS. */
function step_key(semitones, by) {
    return Math.max(-KEYS, Math.min(KEYS, semitones + by));
}

/** The samples saved, `{ from, to }`: the A-B part while the loop is on, else all. `loop` is in song seconds, the
 *  buffers `length` samples long at `rate` of the speed (so a buffer second is `rate` song seconds). */
function save_range(loop, rate, sample_rate, length) {
    if (!loop) return { from: 0, to: length };
    const at = (secs) => Math.max(0, Math.min(length, Math.round((secs / rate) * sample_rate)));
    const from = at(loop.start);
    return { from, to: Math.max(from, at(loop.end)) };
}

/** File name of a saved mix: the song's, then what is not as in the song ("Song - mix (70%, key +2, 1.05-1.30).flac"). */
function mix_name(base, sound, loop, format) {
    const notes = [];
    if (sound.rate !== 1) notes.push(`${Math.round(sound.rate * 100)}%`);
    if (sound.semitones !== 0) notes.push(`key ${key_label(sound.semitones)}`);
    // No colons: some systems do not allow them in file names
    if (loop) notes.push([loop.start, loop.end].map((t) => format_time(t).replace(':', '.')).join('-'));
    return `${base} - mix${notes.length ? ` (${notes.join(', ')})` : ''}.${format}`;
}

/** Stretches and moves the key of the stems in a worker (public/stretch.js, Rust in WebAssembly), and makes the file
 *  of a mix. */
class Stretcher {
    constructor(buffers) {
        this.worker = new Worker('/stretch.js');
        this.sample_rate = buffers[0].sampleRate;
        this.pending = new Map();
        this.saves = new Map();
        this.next_save = 0;
        this.worker.onmessage = (e) => {
            if (e.data.type === 'saved') {
                this.saves.get(e.data.id)?.(e.data);
                this.saves.delete(e.data.id);
                return;
            }
            const key = `${e.data.rate}|${e.data.semitones}`;
            this.pending.get(key)?.(e.data.stems);
            this.pending.delete(key);
        };
        const stems = buffers.map((b) => Array.from({ length: b.numberOfChannels }, (_, c) => b.getChannelData(c)));
        this.worker.postMessage({ type: 'load', stems });
    }

    /** New channels for the `index`th stem (a singer's part after the turns changed). */
    set(index, channels) {
        this.worker.postMessage({ type: 'set', index, channels });
    }

    /** AudioBuffers of every stem at `rate` of the speed, `semitones` from the song's key. */
    at(ctx, rate, semitones = 0) {
        return new Promise((done) => {
            this.pending.set(`${rate}|${semitones}`, (stems) => done(stems.map((channels) => {
                const buffer = ctx.createBuffer(channels.length, channels[0].length, this.sample_rate);
                channels.forEach((ch, c) => buffer.copyToChannel(ch, c));
                return buffer;
            })));
            this.worker.postMessage({ type: 'stretch', rate, semitones });
        });
    }

    /** The bytes of a `format` ('wav' or 'flac') file of `stems` (`[[left, right], ...]`, given away) at `gains`. */
    save(stems, gains, sample_rate, format) {
        const id = ++this.next_save;
        return new Promise((done, fail) => {
            this.saves.set(id, (reply) => (reply.error ? fail(new Error(reply.error)) : done(reply.bytes)));
            this.worker.postMessage({ type: 'save', id, stems, gains, sample_rate, format }, stems.flat().map((ch) => ch.buffer));
        });
    }

    close() {
        this.worker.terminate();
    }
}

/** `{ stems: version, guitar_piano }` of the running helper, or null. */
async function helper_health() {
    try {
        const res = await fetch(`${HELPER}/health`, { cache: 'no-store' });
        return res.ok ? await res.json() : null;
    } catch {
        return null;
    }
}

/** Chrome asks before a website reaches this computer's own apps (Local Network Access); `true` once refused.
 *  Other browsers do not know the permission name and throw: then it is not the reason. */
async function loopback_refused() {
    try {
        return (await navigator.permissions.query({ name: 'loopback-network' })).state === 'denied';
    } catch {
        return false;
    }
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function main() {
    const $ = (id) => document.getElementById(id);
    const [helper, drop, file_input, error] = [$('helper'), $('drop'), $('file'), $('error')];
    let mixer = null;
    let stretcher = null;
    let busy = false;
    let health = null; // the helper's last `/health`
    const marks = { a: null, b: null };
    // Speed and key playing now, the one being made (null when none), and the stems it is made from
    let sound = { rate: 1, semitones: 0 };
    let wanted = null;
    let source = null; // { ctx, originals() }
    let heard = null; // { tracks, base } of the song in the mixer: what a saved mix is made of
    let saving = false;

    const show_error = (text) => {
        error.textContent = text;
        error.hidden = !text;
    };
    const set_ready = (ready) => {
        drop.setAttribute('aria-disabled', String(!ready || busy));
        file_input.disabled = !ready || busy;
    };

    // Find the helper, and keep checking while it is not there
    (async function watch() {
        health = await helper_health();
        const version = health?.stems;
        helper.dataset.state = version ? 'ready' : 'missing';
        $('guitar_piano_row').hidden = !health?.guitar_piano;
        if (!health?.guitar_piano) $('guitar_piano').checked = false;
        $('refused').hidden = Boolean(version) || !(await loopback_refused());
        const models = [health?.best_vocals && 'best vocals (RoFormer)', health?.demucs && 'drums and bass by Demucs'].filter(Boolean);
        $('helper_version').textContent = version ? [`stems ${version} at ${HELPER}`, ...models].join(' · ') : '';
        set_ready(Boolean(version));
        setTimeout(watch, version ? 15000 : 3000);
    })();

    async function split(file) {
        if (busy) return;
        busy = true;
        set_ready(true);
        show_error('');
        mixer?.stop();
        $('mixer').hidden = true;
        $('progress_row').hidden = false;
        const progress = (fraction, text) => {
            $('progress').value = fraction;
            $('progress_text').textContent = text;
        };
        const guitar_piano = $('guitar_piano').checked;
        const demucs = guitar_piano || Boolean(health?.demucs);
        try {
            progress(0, `Sending ${file.name}`);
            const sent = await fetch(`${HELPER}/jobs${guitar_piano ? '?guitar_piano=1' : ''}`, { method: 'POST', body: file });
            if (!sent.ok) throw new Error((await sent.json().catch(() => ({}))).error ?? `the splitter said ${sent.status}`);
            const { id } = await sent.json();
            let job;
            for (;;) {
                job = await (await fetch(`${HELPER}/jobs/${id}`, { cache: 'no-store' })).json();
                const shown = job_progress(job, demucs, guitar_piano);
                progress(shown.fraction, shown.text);
                if (job.state === 'failed') throw new Error(shown.text);
                if (job.state === 'done') break;
                await sleep(400);
            }
            const ctx = new AudioContext();
            const stems = stems_of(job.files ?? []);
            const loaded = await Promise.all(stems.map(async (stem) => {
                const blob = await (await fetch(`${HELPER}/jobs/${id}/${stem.file}`)).blob();
                return { blob, buffer: await ctx.decodeAudioData(await blob.arrayBuffer()) };
            }));
            show_mixer(ctx, file.name, loaded, stems);
            $('progress_row').hidden = true;
        } catch (e) {
            show_error(e.message.startsWith('Split failed') ? e.message : `Could not split the song: ${e.message}`);
            $('progress_row').hidden = true;
        } finally {
            busy = false;
            set_ready(helper.dataset.state === 'ready');
        }
    }

    /** Duet turns saved per song on this device. */
    const TURNS_KEY = 'ktv.stems.duet.v1';
    const saved_turns = () => {
        try {
            return JSON.parse(localStorage.getItem(TURNS_KEY)) ?? {};
        } catch {
            return {};
        }
    };
    let duet = null; // { key, turns, apply(turns) } of the song in the mixer

    function show_mixer(ctx, name, loaded, stems) {
        const sample_rate = loaded[0].buffer.sampleRate;
        const lead = loaded[0].buffer;
        const lead_channels = Array.from({ length: lead.numberOfChannels }, (_, c) => lead.getChannelData(c));
        const to_buffer = (channels) => {
            const buffer = ctx.createBuffer(channels.length, channels[0].length, sample_rate);
            channels.forEach((ch, c) => buffer.copyToChannel(ch, c));
            return buffer;
        };
        const key = `${name}|${Math.round(lead.duration)}`;
        let turns = tidy_turns(saved_turns()[key] ?? []);
        let parts = split_lead(lead_channels, turns, sample_rate);
        // Tracks: singer 1's lead, singer 2's lead, then backing, drums, bass, (guitar, piano,) other
        const originals = [...parts.map(to_buffer), ...loaded.slice(1).map((l) => l.buffer)];
        const names = ['Lead vocal', 'Lead – singer 2', ...stems.slice(1).map((s) => s.name)];
        const files = ['lead.wav', 'lead-singer-2.wav', ...stems.slice(1).map((s) => s.file)];
        mixer = new Mixer(ctx, originals);
        stretcher?.close();
        stretcher = new Stretcher(originals);
        source = { ctx, originals: () => originals };
        sound = { rate: 1, semitones: 0 };
        wanted = null;
        show_speeds();
        show_sound();
        const tracks = originals.map(() => ({ muted: false, solo: false, volume: 1 }));
        const rows = $('stems');
        rows.replaceChildren();
        const update_gains = () => {
            const values = gains(tracks);
            mixer.set_gains(values);
            [...rows.children].forEach((row, i) => row.classList.toggle('silent', values[i] === 0));
        };
        const base = name.replace(/\.[^.]+$/, '');
        heard = { tracks, base };
        $('save_text').textContent = '';
        originals.forEach((buffer, i) => {
            const row = document.createElement('div');
            row.className = 'stem';
            const title = Object.assign(document.createElement('span'), { className: 'name', textContent: names[i] });
            const buttons = Object.assign(document.createElement('div'), { className: 'buttons' });
            const toggle = (label, field) => {
                const button = Object.assign(document.createElement('button'), { type: 'button', textContent: label });
                button.setAttribute('aria-pressed', 'false');
                button.addEventListener('click', () => {
                    tracks[i][field] = !tracks[i][field];
                    button.setAttribute('aria-pressed', String(tracks[i][field]));
                    update_gains();
                });
                return button;
            };
            const volume = Object.assign(document.createElement('input'), { type: 'range', min: 0, max: 1.5, step: 0.05, value: 1 });
            volume.setAttribute('aria-label', `${names[i]} volume`);
            volume.addEventListener('input', () => {
                tracks[i].volume = Number(volume.value);
                update_gains();
            });
            const download = Object.assign(document.createElement('a'), { className: 'download', textContent: 'Download', href: '#' });
            download.download = `${base} - ${files[i]}`;
            // A singer's part is made when asked for; the other stems are the helper's files
            download.addEventListener('click', () => {
                if (download.dataset.url) URL.revokeObjectURL(download.dataset.url);
                const blob = i < 2 ? (duet_on() ? encode_wav(parts[i], sample_rate) : loaded[0].blob) : loaded[i - 1].blob;
                download.href = download.dataset.url = URL.createObjectURL(blob);
            });
            buttons.append(toggle('Mute', 'muted'), toggle('Solo', 'solo'), volume);
            const canvas = document.createElement('canvas');
            canvas.addEventListener('click', (e) => {
                const box = canvas.getBoundingClientRect();
                mixer.seek(((e.clientX - box.left) / box.width) * mixer.duration);
            });
            row.append(title, buttons, download, canvas);
            rows.append(row);
            row.peaks = peaks(buffer.getChannelData(0), 600);
        });
        const duet_on = () => turns.some((t) => t.singer === 2);
        const show_duet = () => {
            const on = duet_on();
            rows.children[0].querySelector('.name').textContent = on ? 'Lead – singer 1' : 'Lead vocal';
            rows.children[1].hidden = !on;
            parts.forEach((channels, i) => (rows.children[i].peaks = peaks(channels[0], 600)));
            $('duet_text').textContent = on
                ? `${turns.length} turns. Click a turn on the lane to give it to the other singer.`
                : 'Two singers on the lead? Press 1 or 2 (or the buttons) as each one starts singing.';
        };
        let pending = Promise.resolve();
        const apply = (next) => {
            turns = next;
            duet.turns = turns;
            const all = saved_turns();
            all[key] = turns;
            localStorage.setItem(TURNS_KEY, JSON.stringify(Object.fromEntries(Object.entries(all).slice(-50))));
            parts = split_lead(lead_channels, turns, sample_rate);
            parts.forEach((channels, i) => {
                originals[i] = to_buffer(channels);
                stretcher.set(i, channels);
            });
            show_duet();
            // Swap in the new parts at the speed and key playing now (one at a time, the last one wins)
            pending = pending.then(async () => {
                const playing = sound;
                const { rate, semitones } = playing;
                const buffers = rate === 1 && semitones === 0 ? [...originals] : await stretcher.at(ctx, rate, semitones);
                if (duet?.turns === turns && sound === playing) mixer.set_speed(buffers, rate);
            });
        };
        duet = { key, turns, apply };
        show_duet();
        $('song_name').textContent = name;
        $('mixer').hidden = false;
        update_gains();
        set_loop_marks(null, null);
        requestAnimationFrame(draw);
    }

    /** Downloads the mix as heard (`format` 'flac' or 'wav'): the stems playing now, at their gains, the loop only
     *  while it is on. */
    async function save(format) {
        if (!mixer || !stretcher || !heard || saving) return;
        saving = true;
        const buttons = [$('save_flac'), $('save_wav')];
        buttons.forEach((b) => (b.disabled = true));
        $('save_text').textContent = 'Making the file…';
        try {
            const [buffers, loop, playing] = [mixer.buffers, mixer.loop, sound];
            const sample_rate = buffers[0].sampleRate;
            const { from, to } = save_range(loop, mixer.rate, sample_rate, buffers[0].length);
            const stems = buffers.map((b) => Array.from({ length: b.numberOfChannels }, (_, c) => b.getChannelData(c).slice(from, to)));
            const bytes = await stretcher.save(stems, gains(heard.tracks), sample_rate, format);
            const name = mix_name(heard.base, playing, loop, format);
            const url = URL.createObjectURL(new Blob([bytes], { type: format === 'flac' ? 'audio/flac' : 'audio/wav' }));
            const link = Object.assign(document.createElement('a'), { href: url, download: name });
            document.body.append(link);
            link.click();
            link.remove();
            setTimeout(() => URL.revokeObjectURL(url), 60_000);
            $('save_text').textContent = `Saved ${name} (${(bytes.length / 1e6).toFixed(1)} MB)`;
            $('save_text').dataset.bytes = String(bytes.length);
        } catch (e) {
            $('save_text').textContent = `Could not save the mix: ${e.message}`;
        } finally {
            saving = false;
            buttons.forEach((b) => (b.disabled = false));
        }
    }

    /** `singer` starts here: where the song is now, less the reaction time while it plays. */
    function mark_singer(singer) {
        if (!mixer || !duet) return;
        const at = Math.max(0, mixer.position() - (mixer.playing ? REACTION * mixer.rate : 0));
        duet.apply(add_turn(duet.turns, at, singer));
    }

    /** Plays every stem at `next` speed and key, once made; a later choice made meanwhile wins. */
    async function set_sound(next) {
        if (!mixer || !source) return;
        wanted = next;
        $('speed_text').textContent = 'Getting it ready…';
        const plain = next.rate === 1 && next.semitones === 0;
        const buffers = plain ? [...source.originals()] : await stretcher.at(source.ctx, next.rate, next.semitones);
        if (wanted !== next) return;
        mixer.set_speed(buffers, next.rate);
        sound = next;
        wanted = null;
        $('speed_text').textContent = '';
        show_sound();
    }

    /** The speed and key last asked for (the one being made, else the one playing). */
    const target = () => wanted ?? sound;

    function show_speeds() {
        const row = $('speeds');
        row.replaceChildren();
        for (const rate of SPEEDS) {
            const button = Object.assign(document.createElement('button'), { type: 'button', textContent: `${rate * 100}%` });
            button.dataset.rate = String(rate);
            button.addEventListener('click', () => set_sound({ ...target(), rate }));
            row.append(button);
        }
    }

    function show_sound() {
        for (const b of $('speeds').children) b.setAttribute('aria-pressed', String(Number(b.dataset.rate) === sound.rate));
        $('key_text').textContent = key_label(sound.semitones);
        $('key_text').dataset.semitones = String(sound.semitones);
        $('key_down').disabled = sound.semitones <= -KEYS;
        $('key_up').disabled = sound.semitones >= KEYS;
        $('key_reset').disabled = sound.semitones === 0;
    }

    const move_key = (by) => set_sound({ ...target(), semitones: step_key(target().semitones, by) });

    /** The turn lane: each singer's turns as coloured blocks, the place in the song as a line. */
    function draw_lane(at) {
        const canvas = $('duet_lane');
        const [w, h] = [canvas.clientWidth * devicePixelRatio, canvas.clientHeight * devicePixelRatio];
        if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
        const g = canvas.getContext('2d');
        g.clearRect(0, 0, w, h);
        const turns = duet?.turns ?? [];
        g.font = `${12 * devicePixelRatio}px sans-serif`;
        g.textBaseline = 'middle';
        turns.forEach((t, i) => {
            const x0 = (t.at / mixer.duration) * w;
            const x1 = ((turns[i + 1]?.at ?? mixer.duration) / mixer.duration) * w;
            g.fillStyle = t.singer === 1 ? '#1e3a8a' : '#9d174d';
            g.fillRect(x0, 0, Math.max(1, x1 - x0 - 1), h);
            g.fillStyle = '#e2e8f0';
            if (x1 - x0 > 30 * devicePixelRatio) g.fillText(String(t.singer), x0 + 6 * devicePixelRatio, h / 2);
        });
        g.fillStyle = '#ffffff';
        g.fillRect((at / mixer.duration) * w - 1, 0, 2, h);
    }

    function draw() {
        if (!mixer) return;
        const at = mixer.position();
        const range = loop_range(marks.a, marks.b, mixer.duration);
        for (const row of $('stems').children) {
            if (row.hidden) continue;
            const canvas = row.querySelector('canvas');
            const [w, h] = [canvas.clientWidth * devicePixelRatio, canvas.clientHeight * devicePixelRatio];
            if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
            const g = canvas.getContext('2d');
            g.clearRect(0, 0, w, h);
            if (range) {
                g.fillStyle = 'rgba(245, 158, 11, 0.18)';
                g.fillRect((range.start / mixer.duration) * w, 0, ((range.end - range.start) / mixer.duration) * w, h);
            }
            const bar = w / row.peaks.length;
            row.peaks.forEach((p, i) => {
                g.fillStyle = (i + 0.5) / row.peaks.length <= at / mixer.duration ? '#00f5d4' : '#3b4558';
                const height = Math.max(1, p * h);
                g.fillRect(i * bar, (h - height) / 2, Math.max(1, bar - 1), height);
            });
            g.fillStyle = '#ffffff';
            g.fillRect((at / mixer.duration) * w - 1, 0, 2, h);
        }
        draw_lane(at);
        $('time').textContent = `${format_time(at)} / ${format_time(mixer.duration)}`;
        $('time').dataset.at = at.toFixed(2);
        if (document.activeElement !== $('seek')) $('seek').value = String(at / mixer.duration);
        $('play').textContent = mixer.playing ? '⏸ Pause' : '▶ Play';
        requestAnimationFrame(draw);
    }

    function set_loop_marks(a, b) {
        Object.assign(marks, { a, b });
        const range = mixer ? loop_range(a, b, mixer.duration) : null;
        $('loop').disabled = !range;
        if (!range && mixer?.loop) mixer.set_loop(null);
        if (range && mixer?.loop) mixer.set_loop(range);
        $('loop').setAttribute('aria-pressed', String(Boolean(mixer?.loop)));
        $('loop_text').textContent = [a, b].every((m) => m != null) ? `${format_time(Math.min(a, b))} – ${format_time(Math.max(a, b))}` : '';
    }

    const play_pause = () => {
        if (!mixer) return;
        mixer.ctx.resume();
        if (mixer.playing) mixer.stop();
        else mixer.play();
    };
    $('play').addEventListener('click', play_pause);
    $('seek').addEventListener('input', () => mixer?.seek(Number($('seek').value) * mixer.duration));
    $('set_a').addEventListener('click', () => mixer && set_loop_marks(mixer.position(), marks.b));
    $('set_b').addEventListener('click', () => mixer && set_loop_marks(marks.a, mixer.position()));
    $('loop').addEventListener('click', () => {
        const range = loop_range(marks.a, marks.b, mixer.duration);
        mixer.set_loop(mixer.loop ? null : range);
        $('loop').setAttribute('aria-pressed', String(Boolean(mixer.loop)));
    });
    $('key_down').addEventListener('click', () => move_key(-1));
    $('key_up').addEventListener('click', () => move_key(1));
    $('key_reset').addEventListener('click', () => set_sound({ ...target(), semitones: 0 }));
    $('save_flac').addEventListener('click', () => save('flac'));
    $('save_wav').addEventListener('click', () => save('wav'));
    $('singer_1').addEventListener('click', () => mark_singer(1));
    $('singer_2').addEventListener('click', () => mark_singer(2));
    $('clear_turns').addEventListener('click', () => duet?.apply(tidy_turns([])));
    $('duet_lane').addEventListener('click', (e) => {
        if (!mixer || !duet) return;
        const box = $('duet_lane').getBoundingClientRect();
        duet.apply(flip_turn(duet.turns, turn_at(duet.turns, ((e.clientX - box.left) / box.width) * mixer.duration)));
    });
    document.addEventListener('keydown', (e) => {
        if (e.target.closest?.('input, textarea') || e.metaKey || e.ctrlKey || e.altKey) return;
        if (e.key === '1' || e.key === '2') return mark_singer(Number(e.key));
        if (e.key === '[' || e.key === ']') return mixer && move_key(e.key === ']' ? 1 : -1);
        if (e.code !== 'Space' || e.target.closest?.('button, a')) return;
        e.preventDefault();
        play_pause();
    });

    file_input.addEventListener('change', () => file_input.files[0] && split(file_input.files[0]));
    drop.addEventListener('dragover', (e) => {
        e.preventDefault();
        drop.classList.add('over');
    });
    drop.addEventListener('dragleave', () => drop.classList.remove('over'));
    drop.addEventListener('drop', (e) => {
        e.preventDefault();
        drop.classList.remove('over');
        const file = e.dataTransfer.files[0];
        if (file && !file_input.disabled) split(file);
    });
}

if (typeof module !== 'undefined') {
    module.exports = { HELPER, KEYS, MIN_LOOP, Mixer, REACTION, SAME_TAP, SPEEDS, STEMS, STEPS, key_label, step_key, mix_name, save_range, add_turn, steps_for, stems_of, encode_wav, flip_turn, singer_two_gain, split_lead, tidy_turns, turn_at, format_time, gains, job_progress, loop_range, peaks };
} else {
    main();
}

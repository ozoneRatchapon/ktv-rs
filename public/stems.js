// Stem mixer (plan 005 S2, S3a): sends a song file to the `stems serve` helper on this computer, then plays its lead,
// backing, drums, bass and other stems together with mute / solo / volume per stem and an A-B loop. Plain script, like the phone
// pages. The helper only answers this site's origin (stems/src/serve/http.rs).
'use strict';

const HELPER = 'http://127.0.0.1:7878';
const STEMS = [
    { file: 'lead.wav', name: 'Lead vocal' },
    { file: 'backing.wav', name: 'Backing vocals' },
    { file: 'drums.wav', name: 'Drums' },
    { file: 'bass.wav', name: 'Bass' },
    { file: 'other.wav', name: 'Other (guitars, keys…)' },
];
/** The helper's steps in order (`step` of a running job) and what each one does. */
const STEPS = [
    ['voices', 'Finding the voices'],
    ['lead', 'Splitting lead from backing'],
    ['drums', 'Finding the drums'],
    ['bass', 'Splitting bass from the rest'],
];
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

/** Progress bar value 0..1 and its label for a job state from `GET /jobs/<n>`. */
function job_progress(job) {
    switch (job.state) {
        case 'queued':
            return { fraction: 0, text: 'Waiting for the splitter' };
        case 'running': {
            const index = Math.max(0, STEPS.findIndex(([step]) => step === job.step));
            const part = job.total > 0 ? job.done / job.total : 0;
            return { fraction: (index + part) / STEPS.length, text: `${STEPS[index][1]} ${job.done}/${job.total}` };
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

/** Stretches the stems in a worker (public/stretch.js), keeping the last speed asked for. */
class Stretcher {
    constructor(buffers) {
        this.worker = new Worker('/stretch.js');
        this.sample_rate = buffers[0].sampleRate;
        this.pending = new Map();
        this.worker.onmessage = (e) => {
            this.pending.get(e.data.rate)?.(e.data.stems);
            this.pending.delete(e.data.rate);
        };
        const stems = buffers.map((b) => Array.from({ length: b.numberOfChannels }, (_, c) => b.getChannelData(c)));
        this.worker.postMessage({ type: 'load', stems });
    }

    /** AudioBuffers of every stem at `rate`. */
    at(ctx, rate) {
        return new Promise((done) => {
            this.pending.set(rate, (stems) => done(stems.map((channels) => {
                const buffer = ctx.createBuffer(channels.length, channels[0].length, this.sample_rate);
                channels.forEach((ch, c) => buffer.copyToChannel(ch, c));
                return buffer;
            })));
            this.worker.postMessage({ type: 'stretch', rate });
        });
    }

    close() {
        this.worker.terminate();
    }
}

async function helper_version() {
    try {
        const res = await fetch(`${HELPER}/health`, { cache: 'no-store' });
        return res.ok ? (await res.json()).stems : null;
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
    const marks = { a: null, b: null };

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
        const version = await helper_version();
        helper.dataset.state = version ? 'ready' : 'missing';
        $('refused').hidden = Boolean(version) || !(await loopback_refused());
        $('helper_version').textContent = version ? `stems ${version} at ${HELPER}` : '';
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
        try {
            progress(0, `Sending ${file.name}`);
            const sent = await fetch(`${HELPER}/jobs`, { method: 'POST', body: file });
            if (!sent.ok) throw new Error((await sent.json().catch(() => ({}))).error ?? `the splitter said ${sent.status}`);
            const { id } = await sent.json();
            for (;;) {
                const job = await (await fetch(`${HELPER}/jobs/${id}`, { cache: 'no-store' })).json();
                const shown = job_progress(job);
                progress(shown.fraction, shown.text);
                if (job.state === 'failed') throw new Error(shown.text);
                if (job.state === 'done') break;
                await sleep(400);
            }
            const ctx = new AudioContext();
            const loaded = await Promise.all(STEMS.map(async (stem) => {
                const blob = await (await fetch(`${HELPER}/jobs/${id}/${stem.file}`)).blob();
                return { blob, buffer: await ctx.decodeAudioData(await blob.arrayBuffer()) };
            }));
            show_mixer(ctx, file.name, loaded);
            $('progress_row').hidden = true;
        } catch (e) {
            show_error(e.message.startsWith('Split failed') ? e.message : `Could not split the song: ${e.message}`);
            $('progress_row').hidden = true;
        } finally {
            busy = false;
            set_ready(helper.dataset.state === 'ready');
        }
    }

    function show_mixer(ctx, name, loaded) {
        const originals = loaded.map((l) => l.buffer);
        mixer = new Mixer(ctx, originals);
        stretcher?.close();
        stretcher = new Stretcher(originals);
        show_speeds(ctx, originals);
        const tracks = STEMS.map(() => ({ muted: false, solo: false, volume: 1 }));
        const rows = $('stems');
        rows.replaceChildren();
        const update_gains = () => {
            const values = gains(tracks);
            mixer.set_gains(values);
            [...rows.children].forEach((row, i) => row.classList.toggle('silent', values[i] === 0));
        };
        STEMS.forEach((stem, i) => {
            const row = document.createElement('div');
            row.className = 'stem';
            const title = Object.assign(document.createElement('span'), { className: 'name', textContent: stem.name });
            const buttons = Object.assign(document.createElement('div'), { className: 'buttons' });
            const toggle = (label, key) => {
                const button = Object.assign(document.createElement('button'), { type: 'button', textContent: label });
                button.setAttribute('aria-pressed', 'false');
                button.addEventListener('click', () => {
                    tracks[i][key] = !tracks[i][key];
                    button.setAttribute('aria-pressed', String(tracks[i][key]));
                    update_gains();
                });
                return button;
            };
            const volume = Object.assign(document.createElement('input'), { type: 'range', min: 0, max: 1.5, step: 0.05, value: 1 });
            volume.setAttribute('aria-label', `${stem.name} volume`);
            volume.addEventListener('input', () => {
                tracks[i].volume = Number(volume.value);
                update_gains();
            });
            const download = Object.assign(document.createElement('a'), {
                className: 'download', href: URL.createObjectURL(loaded[i].blob), textContent: 'Download',
            });
            download.download = `${name.replace(/\.[^.]+$/, '')} - ${stem.file}`;
            buttons.append(toggle('Mute', 'muted'), toggle('Solo', 'solo'), volume);
            const canvas = document.createElement('canvas');
            canvas.addEventListener('click', (e) => {
                const box = canvas.getBoundingClientRect();
                mixer.seek(((e.clientX - box.left) / box.width) * mixer.duration);
            });
            row.append(title, buttons, download, canvas);
            rows.append(row);
            row.peaks = peaks(loaded[i].buffer.getChannelData(0), 600);
        });
        $('song_name').textContent = name;
        $('mixer').hidden = false;
        update_gains();
        set_loop_marks(null, null);
        requestAnimationFrame(draw);
    }

    function show_speeds(ctx, originals) {
        const row = $('speeds');
        row.replaceChildren();
        let asked = 1;
        for (const rate of SPEEDS) {
            const button = Object.assign(document.createElement('button'), { type: 'button', textContent: `${rate * 100}%` });
            button.dataset.rate = String(rate);
            button.setAttribute('aria-pressed', String(rate === 1));
            button.addEventListener('click', async () => {
                asked = rate;
                $('speed_text').textContent = rate === 1 ? '' : 'Slowing down…';
                const buffers = rate === 1 ? originals : await stretcher.at(ctx, rate);
                if (asked !== rate) return; // another speed was picked meanwhile
                mixer.set_speed(buffers, rate);
                $('speed_text').textContent = '';
                for (const b of row.children) b.setAttribute('aria-pressed', String(b === button));
            });
            row.append(button);
        }
    }

    function draw() {
        if (!mixer) return;
        const at = mixer.position();
        const range = loop_range(marks.a, marks.b, mixer.duration);
        for (const row of $('stems').children) {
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
    document.addEventListener('keydown', (e) => {
        if (e.code !== 'Space' || e.target.closest?.('input, button, a')) return;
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
    module.exports = { HELPER, MIN_LOOP, Mixer, SPEEDS, STEMS, STEPS, format_time, gains, job_progress, loop_range, peaks };
} else {
    main();
}

// Unit tests for the stem mixer page (public/stems.js). Run: node --test tests/stems_page.test.cjs
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { HELPER, KEYS, key_label, step_key, mix_name, save_range, MIN_LOOP, Mixer, SAME_TAP, STEMS, STEPS, add_turn, steps_for, stems_of, encode_wav, flip_turn, singer_two_gain, split_lead, tidy_turns, turn_at, format_time, gains, job_progress, loop_range, peaks } = require('../public/stems.js');

test('the helper address and stem files match the Rust helper and the CSP', () => {
    const rust = fs.readFileSync(path.join(__dirname, '../stems/src/serve/http.rs'), 'utf8');
    assert.ok(rust.includes(`pub const PORT: u16 = ${new URL(HELPER).port};`));
    const types = fs.readFileSync(path.join(__dirname, '../stems/src/types.rs'), 'utf8');
    for (const stem of STEMS) assert.ok(types.includes(`=> "${stem.file}"`), stem.file);
    // The step names the helper reports (stems/src/serve/jobs.rs)
    const jobs = fs.readFileSync(path.join(__dirname, '../stems/src/serve/jobs.rs'), 'utf8');
    for (const [step] of STEPS) assert.ok(jobs.includes(`=> "${step}"`), step);
    const headers = fs.readFileSync(path.join(__dirname, '../deploy/_headers'), 'utf8');
    assert.match(headers, new RegExp(`connect-src [^;]*${HELPER.replace(/\./g, '\\.')}`));
});

test('solo wins over mute; volume scales what is heard', () => {
    const t = (muted, solo, volume = 1) => ({ muted, solo, volume });
    assert.deepEqual(gains([t(false, false), t(false, false, 0.5), t(false, false)]), [1, 0.5, 1]);
    assert.deepEqual(gains([t(true, false), t(false, false), t(false, false)]), [0, 1, 1], 'mute the lead');
    assert.deepEqual(gains([t(false, false), t(false, true, 1.2), t(false, false)]), [0, 1.2, 0], 'solo the backing');
    assert.deepEqual(gains([t(false, true), t(true, true), t(false, false)]), [1, 1, 0], 'a soloed track plays even if muted');
});

test('progress runs 0 to 1 over both steps, and a failure says why', () => {
    assert.deepEqual(job_progress({ state: 'queued' }), { fraction: 0, text: 'Waiting for the splitter' });
    assert.deepEqual(job_progress({ state: 'running', step: 'voices', done: 15, total: 30 }), { fraction: 0.125, text: 'Finding the voices 15/30' });
    assert.equal(job_progress({ state: 'running', step: 'lead', done: 30, total: 30 }).fraction, 0.5);
    assert.deepEqual(job_progress({ state: 'running', step: 'drums', done: 3, total: 6 }), { fraction: 0.625, text: 'Finding the drums 3/6' });
    assert.equal(job_progress({ state: 'running', step: 'bass', done: 6, total: 6 }).fraction, 1);
    assert.equal(job_progress({ state: 'done' }).fraction, 1);
    assert.equal(job_progress({ state: 'failed', error: 'ffmpeg: Invalid data' }).text, 'Split failed: ffmpeg: Invalid data');
});

test('with guitar and piano: one Demucs step, and the extra rows only when the job gave them', () => {
    assert.deepEqual(steps_for(false).map(([s]) => s), ['voices', 'lead', 'drums', 'bass']);
    assert.deepEqual(steps_for(true).map(([s]) => s), ['voices', 'lead', 'guitar']);
    // A helper that does drums and bass with Demucs runs its one step without guitar and piano asked for too
    assert.equal(job_progress({ state: 'running', step: 'guitar', done: 1, total: 2 }, true, false).text, 'Finding the drums and bass 1/2');
    assert.equal(job_progress({ state: 'running', step: 'guitar', done: 1, total: 2 }, true, false).fraction, 2.5 / 3);
    assert.deepEqual(job_progress({ state: 'running', step: 'guitar', done: 15, total: 30 }, true), {
        fraction: 2.5 / 3,
        text: 'Finding drums, bass, guitar and piano 15/30',
    });
    const quick = ['vocals.wav', 'lead.wav', 'backing.wav', 'music.wav', 'drums.wav', 'bass.wav', 'other.wav'];
    assert.deepEqual(stems_of(quick).map((s) => s.file), ['lead.wav', 'backing.wav', 'drums.wav', 'bass.wav', 'other.wav']);
    assert.equal(stems_of(quick).at(-1).name, 'Other (guitars, keys…)');
    const full = [...quick.slice(0, 6), 'guitar.wav', 'piano.wav', 'other.wav'];
    const rows = stems_of(full);
    assert.deepEqual(rows.map((s) => s.file), ['lead.wav', 'backing.wav', 'drums.wav', 'bass.wav', 'guitar.wav', 'piano.wav', 'other.wav']);
    assert.equal(rows.at(-1).name, 'Other (keys, strings, synths…)');
    assert.equal(STEMS.at(-1).name, 'Other (guitars, keys…)', 'the list itself is left alone');
});

test('peaks, time and loop marks', () => {
    assert.deepEqual([...peaks(new Float32Array([0, -0.5, 0.25, 2, 0, 0]), 3)], [0.5, 1, 0]);
    assert.equal(format_time(0), '0:00');
    assert.equal(format_time(125.9), '2:05');
    assert.deepEqual(loop_range(30, 10, 100), { start: 10, end: 30 }, 'either order');
    assert.deepEqual(loop_range(90, 120, 100), { start: 90, end: 100 }, 'inside the song');
    assert.equal(loop_range(10, 10 + MIN_LOOP / 2, 100), null, 'too short');
    assert.equal(loop_range(null, 10, 100), null);
});

/** Just enough Web Audio to drive the mixer: a clock that the test moves. */
function fake_audio() {
    const started = [];
    const ctx = {
        currentTime: 0,
        destination: {},
        createGain: () => ({ gain: { value: 1, setTargetAtTime(v) { this.value = v; } }, connect() {} }),
        createBufferSource: () => ({
            connect() {},
            start(when, offset) { started.push({ when, offset, loop: this.loop ?? false, loopStart: this.loopStart, loopEnd: this.loopEnd }); },
            stop() {},
        }),
    };
    return { ctx, started };
}

test('the mixer starts every stem at the same time and place, and keeps place through pause, seek and loop', () => {
    const { ctx, started } = fake_audio();
    const mixer = new Mixer(ctx, [{ duration: 100 }, { duration: 100 }, { duration: 99.5 }]);
    assert.equal(mixer.duration, 100);
    mixer.play();
    assert.equal(started.length, 3);
    assert.ok(started.every((s) => s.when === started[0].when && s.offset === 0), 'in lockstep');
    ctx.currentTime = 10.05;
    assert.ok(Math.abs(mixer.position() - 10) < 1e-9);
    mixer.stop();
    ctx.currentTime = 50;
    assert.ok(Math.abs(mixer.position() - 10) < 1e-9, 'paused stays put');
    mixer.seek(42);
    assert.equal(mixer.position(), 42);
    mixer.set_gains([0, 1, 0.5]);
    assert.deepEqual(mixer.nodes.map((n) => n.gain.value), [0, 1, 0.5]);
    // Loop 20-30 while playing from 42: playback jumps to A and every stem loops
    mixer.play();
    mixer.set_loop({ start: 20, end: 30 });
    const looped = started.slice(-3);
    assert.ok(looped.every((s) => s.loop && s.loopStart === 20 && s.loopEnd === 30 && s.offset === 20));
    ctx.currentTime = looped[0].when + 13;
    assert.ok(Math.abs(mixer.position() - 23) < 1e-9, 'wraps inside the loop');
});

test('at a slower speed the mixer plays stretched stems from the same place, and song time runs at that speed', () => {
    const { ctx, started } = fake_audio();
    const mixer = new Mixer(ctx, [{ duration: 100 }, { duration: 100 }]);
    mixer.seek(40);
    mixer.play();
    ctx.currentTime = 10.05;
    mixer.set_speed([{ duration: 200 }, { duration: 200 }], 0.5);
    const slow = started.slice(-2);
    assert.ok(slow.every((s) => Math.abs(s.offset - 50 / 0.5) < 1e-9), 'buffer place of song second 50');
    assert.equal(mixer.duration, 100, 'the song is as long as before');
    ctx.currentTime = slow[0].when + 4;
    assert.ok(Math.abs(mixer.position() - 52) < 1e-9, '4 s of listening is 2 s of song');
    mixer.set_loop({ start: 60, end: 70 });
    const looped = started.slice(-2);
    assert.ok(looped.every((s) => s.loopStart === 120 && s.loopEnd === 140 && s.offset === 120), 'loop marks in buffer time');
});

test('duet turns: a tap starts a singer, near taps replace, flips merge, the first turn is at 0', () => {
    let turns = tidy_turns([]);
    assert.deepEqual(turns, [{ at: 0, singer: 1 }]);
    turns = add_turn(turns, 12, 2);
    turns = add_turn(turns, 30, 1);
    assert.deepEqual(turns, [{ at: 0, singer: 1 }, { at: 12, singer: 2 }, { at: 30, singer: 1 }]);
    assert.deepEqual(add_turn(turns, 12 + SAME_TAP / 2, 2), [{ at: 0, singer: 1 }, { at: 12 + SAME_TAP / 2, singer: 2 }, { at: 30, singer: 1 }], 'a second tap moves it');
    assert.deepEqual(add_turn(turns, 20, 2), turns, 'singer 2 already sings then');
    assert.deepEqual(add_turn(turns, SAME_TAP / 2, 2), [{ at: 0, singer: 2 }, { at: 30, singer: 1 }], 'from the start');
    assert.deepEqual(flip_turn(turns, 1), [{ at: 0, singer: 1 }], 'flipping the middle turn joins all three');
    assert.deepEqual(flip_turn(turns, 0), [{ at: 0, singer: 2 }, { at: 30, singer: 1 }]);
    assert.equal(turn_at(turns, 5), 0);
    assert.equal(turn_at(turns, 12), 1);
    assert.equal(turn_at(turns, 99), 2);
});

test('the lead splits into two parts that add up to it, with a short fade at each turn', () => {
    const rate = 1000;
    const lead = [Float32Array.from({ length: 3000 }, (_, i) => Math.sin(i / 7)), new Float32Array(3000).fill(0.5)];
    const turns = [{ at: 0, singer: 1 }, { at: 1, singer: 2 }, { at: 2, singer: 1 }];
    const gain = singer_two_gain(turns, 3000, rate);
    assert.equal(gain[500], 0);
    assert.equal(gain[1500], 1);
    assert.equal(gain[2500], 0);
    assert.ok(gain[1000] > 0 && gain[1000] < 1, 'fading at the turn');
    const [one, two] = split_lead(lead, turns, rate);
    for (const c of [0, 1]) for (let i = 0; i < 3000; i += 37) assert.ok(Math.abs(one[c][i] + two[c][i] - lead[c][i]) < 1e-6);
    assert.equal(two[1][500], 0, 'singer 2 silent in singer 1\'s turn');
});

test('a singer\'s part downloads as a float WAV', async () => {
    const blob = encode_wav([new Float32Array([0.5, -0.25]), new Float32Array([1, 0])], 44100);
    const bytes = new DataView(await blob.arrayBuffer());
    assert.equal(blob.size, 44 + 2 * 2 * 4);
    assert.equal(String.fromCharCode(bytes.getUint8(0), bytes.getUint8(1), bytes.getUint8(2), bytes.getUint8(3)), 'RIFF');
    assert.equal(bytes.getUint16(20, true), 3, 'IEEE float');
    assert.equal(bytes.getFloat32(44, true), 0.5);
    assert.equal(bytes.getFloat32(48, true), 1, 'interleaved: left then right');
});

test('key: labelled from the original key, one half step at a time, at most KEYS each way', () => {
    assert.equal(key_label(0), 'Original key');
    assert.equal(key_label(2), '+2');
    assert.equal(key_label(-3), '\u22123');
    assert.equal(step_key(0, 1), 1);
    assert.equal(step_key(-2, -1), -3);
    assert.equal(step_key(KEYS, 1), KEYS);
    assert.equal(step_key(-KEYS, -1), -KEYS);
});

test('a saved mix covers the loop only while it is on, in samples of the buffers playing', () => {
    assert.deepEqual(save_range(null, 0.5, 44100, 1000), { from: 0, to: 1000 });
    // At half speed a song second is two buffer seconds
    assert.deepEqual(save_range({ start: 1, end: 2 }, 0.5, 100, 1000), { from: 200, to: 400 });
    assert.deepEqual(save_range({ start: 1, end: 20 }, 1, 100, 1000), { from: 100, to: 1000 });
});

test('a saved mix is named after the song and what differs from it', () => {
    assert.equal(mix_name('Song', { rate: 1, semitones: 0 }, null, 'flac'), 'Song - mix.flac');
    assert.equal(mix_name('Song', { rate: 0.7, semitones: 2 }, null, 'wav'), 'Song - mix (70%, key +2).wav');
    assert.equal(mix_name('Song', { rate: 1, semitones: -3 }, { start: 65, end: 90.5 }, 'flac'), 'Song - mix (key \u22123, 1.05-1.30).flac');
});

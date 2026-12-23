// Tests for the stem mixer's time stretch worker (public/stretch.js) over the Rust WebAssembly build of `stretch/`.
// Build it first: cargo build --release --target wasm32-unknown-unknown --manifest-path stretch/Cargo.toml
// Run: node --test tests/stretch.test.cjs (STRETCH_WASM=<path> to use another build)
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { wasm_save, wasm_stretch } = require('../public/stretch.js');

const RATE = 44100;
const HOP = 1024;

function wasm_path() {
    if (process.env.STRETCH_WASM) return process.env.STRETCH_WASM;
    const manifest = path.join(__dirname, '../stretch/Cargo.toml');
    const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', manifest]));
    return path.join(meta.target_directory, 'wasm32-unknown-unknown/release/ktv_stretch.wasm');
}

const wasm = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(wasm_path()))).exports;
const stretch = wasm_stretch(wasm);
const save = wasm_save(wasm);

const tone = (hz, secs, amp = 0.5) => Float32Array.from({ length: Math.round(secs * RATE) }, (_, i) => Math.sin((2 * Math.PI * hz * i) / RATE) * amp);

/** Frequency from upward zero crossings over the middle of the signal (away from the edges). */
function pitch(signal) {
    const [from, to] = [Math.floor(signal.length * 0.2), Math.floor(signal.length * 0.8)];
    let crossings = 0;
    for (let i = from + 1; i < to; i++) if (signal[i - 1] < 0 && signal[i] >= 0) crossings++;
    return (crossings * RATE) / (to - from);
}

function rms(signal) {
    const [from, to] = [Math.floor(signal.length * 0.2), Math.floor(signal.length * 0.8)];
    let sum = 0;
    for (let i = from; i < to; i++) sum += signal[i] * signal[i];
    return Math.sqrt(sum / (to - from));
}

test('normal speed hands the stems back untouched', () => {
    const stems = [[tone(440, 0.5), tone(440, 0.5)]];
    assert.equal(stretch(stems, 1), stems);
});

for (const rate of [0.9, 0.75, 0.5]) {
    test(`at ${rate * 100}% a tone lasts 1/${rate} as long at the same pitch and level`, () => {
        const [[out]] = stretch([[tone(440, 2)]], rate);
        assert.equal(out.length, Math.round((2 * RATE) / rate));
        assert.ok(Math.abs(pitch(out) - 440) < 3, `pitch ${pitch(out)}`);
        assert.ok(Math.abs(rms(out) - 0.5 / Math.SQRT2) < 0.03, `rms ${rms(out)}`);
    });
}

test('the stems stay locked: stretched stems add up to the stretched song', () => {
    const [a, b] = [tone(220, 1.5), tone(330, 1.5, 0.3)];
    const [[sa], [sb]] = stretch([[a], [b]], 0.6);
    const [[song]] = stretch([[a.map((v, i) => v + b[i])]], 0.6);
    const worst = song.reduce((m, v, i) => Math.max(m, Math.abs(v - (sa[i] + sb[i]))), 0);
    assert.ok(worst < 1e-5, `differs by ${worst}`);
});

test('the wasm memory is given back: many stretches do not keep growing it', () => {
    const stems = [[tone(300, 3), tone(301, 3)]];
    stretch(stems, 0.5);
    const after_one = wasm.memory.buffer.byteLength;
    for (let i = 0; i < 10; i++) stretch(stems, 0.5);
    assert.equal(wasm.memory.buffer.byteLength, after_one);
    assert.equal(wasm.frames(3 * RATE, 0.5), Math.ceil((3 * RATE) / 0.5 / HOP));
});

for (const [rate, semitones] of [[1, 2], [1, -3], [0.7, 4]]) {
    test(`a key change of ${semitones} at ${rate * 100}% moves the pitch and keeps the length and level`, () => {
        const [[out]] = stretch([[tone(440, 2)]], rate, semitones);
        assert.equal(out.length, Math.round((2 * RATE) / rate));
        const want = 440 * 2 ** (semitones / 12);
        assert.ok(Math.abs(pitch(out) - want) < 4, `pitch ${pitch(out)}, want ${want}`);
        assert.ok(Math.abs(rms(out) - 0.5 / Math.SQRT2) < 0.03, `rms ${rms(out)}`);
    });
}

test('stems stay locked after a key change, and the memory is given back', () => {
    const [a, b] = [tone(220, 1.5), tone(330, 1.5, 0.3)];
    const [[sa], [sb]] = stretch([[a], [b]], 0.8, -2);
    const before = wasm.memory.buffer.byteLength;
    const [[song]] = stretch([[a.map((v, i) => v + b[i])]], 0.8, -2);
    const worst = song.reduce((m, v, i) => Math.max(m, Math.abs(v - (sa[i] + sb[i]))), 0);
    assert.ok(worst < 1e-5, `differs by ${worst}`);
    assert.equal(wasm.memory.buffer.byteLength, before);
});

test('a 3-minute song with three stereo stems stretches in reasonable time', () => {
    const secs = 180;
    const noise = () => Float32Array.from({ length: secs * RATE }, () => Math.random() * 0.2 - 0.1);
    const stems = [0, 1, 2].map(() => [noise(), noise()]);
    const started = performance.now();
    const out = stretch(stems, 0.5);
    const took = performance.now() - started;
    assert.equal(out[2][1].length, 2 * secs * RATE);
    assert.ok(took < 15000, `${took} ms`);
    console.log(`3-minute song, 3 stems at 50%: ${Math.round(took)} ms`);
    const keyed = performance.now();
    stretch(stems, 1, 3);
    console.log(`3-minute song, 3 stems, +3 semitones: ${Math.round(performance.now() - keyed)} ms`);
});

/** The 16-bit samples of a WAV file from `save`, per channel. */
function wav_channels(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const out = [[], []];
    for (let i = 44; i + 1 < bytes.length; i += 2) out[((i - 44) / 2) % 2].push(view.getInt16(i, true));
    return out;
}

test('a saved WAV is the stems added at their gains, mono stems on both sides', () => {
    const [a, b] = [tone(220, 0.5, 0.4), tone(330, 0.5, 0.2)];
    const bytes = save([[a, b], [b]], [0.5, 1], RATE, 'wav');
    assert.equal(new TextDecoder().decode(bytes.subarray(0, 4)), 'RIFF');
    assert.equal(bytes.length, 44 + a.length * 4);
    const [left, right] = wav_channels(bytes);
    const off = (got, want) => got.reduce((m, v, i) => Math.max(m, Math.abs(v - want[i] * 32768)), 0);
    assert.ok(off(left, a.map((v, i) => 0.5 * v + b[i])) <= 1.5);
    assert.ok(off(right, b.map((v, i) => 0.5 * v + b[i])) <= 1.5);
    // A muted stem is left out
    const [only] = wav_channels(save([[a, a], [b, b]], [0, 1], RATE, 'wav'));
    assert.ok(off(only, b) <= 1.5);
});

test('a saved FLAC starts as FLAC, is smaller than the WAV, and the memory is given back', () => {
    const stems = [[tone(220, 3), tone(221, 3)], [tone(440, 3, 0.2), tone(443, 3, 0.2)]];
    save(stems, [1, 1], RATE, 'flac');
    const before = wasm.memory.buffer.byteLength;
    const flac = save(stems, [1, 1], RATE, 'flac');
    const wav = save(stems, [1, 1], RATE, 'wav');
    assert.equal(new TextDecoder().decode(flac.subarray(0, 4)), 'fLaC');
    assert.ok(flac.length < wav.length * 0.7, `flac ${flac.length}, wav ${wav.length}`);
    assert.equal(wasm.memory.buffer.byteLength, before);
    assert.throws(() => save(stems, [1, 1], RATE, 'mp3'), /unknown format/);
});

test('a 3-minute mix of six stereo stems saves as FLAC in reasonable time', () => {
    const secs = 180;
    const stems = [0, 1, 2, 3, 4, 5].map((n) => [tone(110 * (n + 1), secs, 0.1), tone(111 * (n + 1), secs, 0.1)]);
    const started = performance.now();
    const flac = save(stems, [1, 1, 1, 0, 1, 0.5], RATE, 'flac');
    const took = performance.now() - started;
    assert.ok(took < 15000, `${took} ms`);
    console.log(`3-minute mix, 6 stems, to FLAC: ${Math.round(took)} ms, ${(flac.length / 1e6).toFixed(1)} MB`);
});

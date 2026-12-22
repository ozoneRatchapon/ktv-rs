// Tests for the stem mixer's time stretch worker (public/stretch.js) over the Rust WebAssembly build of `stretch/`.
// Build it first: cargo build --release --target wasm32-unknown-unknown --manifest-path stretch/Cargo.toml
// Run: node --test tests/stretch.test.cjs (STRETCH_WASM=<path> to use another build)
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { wasm_stretch } = require('../public/stretch.js');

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

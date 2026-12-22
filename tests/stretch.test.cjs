// Unit tests for the stem mixer's time stretch (public/stretch.js). Run: node --test tests/stretch.test.cjs
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { FRAME, HOP, splice_plan, stretch } = require('../public/stretch.js');

const RATE = 44100;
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

test('the splice plan moves forward at the speed, each frame within reach of its place', () => {
    const plan = splice_plan(tone(300, 3), 0.5);
    for (let k = 1; k < plan.length - 4; k++) {
        assert.ok(Math.abs(plan[k] - Math.round(k * HOP * 0.5)) <= 256, `frame ${k} at ${plan[k]}`);
    }
    assert.equal(splice_plan(new Float32Array(FRAME / 2), 0.5).every((p) => p === 0), true, 'shorter than a frame');
});

test('a 3-minute song with three stereo stems stretches in reasonable time', () => {
    const secs = 180;
    const noise = () => Float32Array.from({ length: secs * RATE }, () => Math.random() * 0.2 - 0.1);
    const stems = [0, 1, 2].map(() => [noise(), noise()]);
    const started = performance.now();
    stretch(stems, 0.5);
    const took = performance.now() - started;
    assert.ok(took < 15000, `${took} ms`);
    console.log(`3-minute song, 3 stems at 50%: ${Math.round(took)} ms`);
});

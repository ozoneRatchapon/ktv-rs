// Tests for the chord sheet page (public/chords.js) over the Rust WebAssembly build of `chordsheet/`.
// Build it first: cargo build --release --target wasm32-unknown-unknown --manifest-path chordsheet/Cargo.toml
// Run: node --test tests/chords_page.test.cjs (CHORDSHEET_WASM=<path> to use another build)
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { position, stage_secs, start_from_tap, tapped_bpm, wasm_reader } = require('../public/chords.js');

function wasm_path() {
    if (process.env.CHORDSHEET_WASM) return process.env.CHORDSHEET_WASM;
    const manifest = path.join(__dirname, '../chordsheet/Cargo.toml');
    const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', manifest]));
    return path.join(meta.target_directory, 'wasm32-unknown-unknown/release/ktv_chordsheet.wasm');
}
const read = wasm_reader(new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(wasm_path()))).exports);

test('the page reads a sheet through the wasm, in any key, and says which line is not chords', () => {
    const moved = read('G', '[ท่อนฮุก] x2\nG . D/F# | Em', 3);
    assert.equal(moved.key, 'Bb');
    assert.deepEqual(moved.sections, [{ name: 'ท่อนฮุก', times: 2, bars: [[['Bb', 2], ['F/A', 1]], [['Gm', 1]]] }]);
    assert.deepEqual(moved.order, [[0, 0], [0, 1], [0, 0], [0, 1]]);
    const refused = read(null, 'Am F\nรักเธอ', 0);
    assert.equal(refused.line, 2);
    assert.match(refused.error, /รักเธอ.*no lyrics/);
    assert.deepEqual(read(null, '', 0).sections, []);
});

test('a long sheet read many times gives its memory back', () => {
    const text = 'F#m7b5 | Bbmaj7/D | '.repeat(180);
    for (let i = 0; i < 300; i += 1) assert.equal(read('F', text, i % 12).order.length, 360);
});

test('bars and beats follow the tempo, with a count-in before bar 1', () => {
    assert.deepEqual(position(0, 120, 4), { bar: 0, beat: 0 });
    assert.deepEqual(position(2.0, 120, 4), { bar: 1, beat: 0 });
    assert.deepEqual(position(3.4, 120, 4), { bar: 1, beat: 2 });
    assert.deepEqual(position(-0.4, 120, 4), { bar: -1, beat: 3 });
    assert.deepEqual(position(3, 60, 3), { bar: 1, beat: 0 });
});

test('four taps make a tempo; the player coasts between messages only while it moves', () => {
    assert.equal(tapped_bpm([0, 500, 1000]), null);
    assert.equal(tapped_bpm([0, 510, 990, 1500]), 120);
    assert.equal(tapped_bpm([0, 5000, 10000, 15000]), null);
    assert.equal(stage_secs({ secs: 10, at: 1000, moving: true }, 1400), 10.4);
    assert.equal(stage_secs({ secs: 10, at: 1000, moving: true }, 9000), 10.9);
    assert.equal(stage_secs({ secs: 10, at: 1000, moving: false }, 1400), 10);
    assert.equal(stage_secs({ secs: 10, at: 1000, moving: true }, 9000, Infinity), 18, 'over a room it counts on');
});

test('a tap on the bar sounding now says where bar 1 is', () => {
    assert.equal(start_from_tap(20, [2], 4), 12);
    assert.equal(start_from_tap(20, [2, 10], 4), 12, 'the first time through');
    assert.equal(start_from_tap(53, [2, 10], 4, 9.6), 13, 'or the nearest one once it follows');
    assert.equal(start_from_tap(5, [2], 4), null, 'the song is not that far yet');
});

test('band sheet: reads a share link, moves every song the short way into one key family, says what changes', () => {
    const { family, join_text, parse_medley, shift_to } = require('../public/band.js');
    assert.deepEqual(parse_medley('#medley=%E0%B8%A3%E0%B8%B1%E0%B8%81%20Mix&parts=10004:20-80.5g,x:1-2,20001:30-10,20005:0-60'),
        { title: 'รัก Mix', parts: [{ code: '10004', start: 20, end: 80.5 }, { code: '20005', start: 0, end: 60 }] });
    assert.equal(parse_medley('#10004'), null);
    assert.deepEqual(['C', 'Am', 'F#', 'Ebm', 'Bb', 'Gm', 'Cb', 'x', null].map(family), [0, 0, 6, 6, 10, 10, 11, null, null]);
    assert.deepEqual([shift_to('B', 0), shift_to('D', 0), shift_to('Gm', 0), shift_to('F#', 0), shift_to(null, 0), shift_to('C', null)], [1, -2, 2, 6, 0, 0]);
    // The reader agrees: Gm moved to the C family is Am
    assert.equal(read('Gm', 'Gm Eb', shift_to('Gm', 0)).key, 'Am');
    assert.equal(join_text({ key: 'Bm', bpm: 92 }, { key: 'D', bpm: 88.4 }), 'Bm → D · 92 → 88 BPM (−4)');
    assert.equal(join_text({ key: 'C', bpm: 90 }, { key: 'C', bpm: 90 }), 'stay in C · stay at 90 BPM');
    assert.equal(join_text({ key: 'C', bpm: null }, { key: null, bpm: 90 }), 'C → ? · speed: agree by ear');
});

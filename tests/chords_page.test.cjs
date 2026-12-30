// Tests for the chord sheet page (public/chords.js) over the Rust WebAssembly build of `chordsheet/`.
// Build it first: cargo build --release --target wasm32-unknown-unknown --manifest-path chordsheet/Cargo.toml
// Run: node --test tests/chords_page.test.cjs (CHORDSHEET_WASM=<path> to use another build)
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { position, stage_secs, tapped_bpm, wasm_reader } = require('../public/chords.js');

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
});

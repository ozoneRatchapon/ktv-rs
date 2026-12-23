// Slow down without changing pitch, and change the key without changing speed (plan 005 S2b, S4b): the stem mixer's
// Web Worker. The WSOLA time stretch and the resampling are Rust (`stretch/src/`), built to WebAssembly as
// `/stretch.wasm`; this file only moves samples in and out of it. The splice points are found once on the mix of all
// stems and applied to every stem, so the stems stay sample-locked. It also makes the file of the mix as heard (plan
// 005 M1): the stems added at their gains and coded as 16-bit WAV or FLAC, in Rust too (`stretch/src/export.rs`).
'use strict';

/** File formats, as `stretch/src/export.rs` numbers them. */
const FORMATS = { wav: 0, flac: 1 };

/** `stretch(stems, rate, semitones)` over an instantiated `stretch.wasm`. `stems`: [[left, right], ...] Float32Arrays.
 *  A key change stretches to `rate / factor`, then reads `factor` samples per sample (`stretch/src/wsola.rs` `shift`). */
function wasm_stretch(wasm) {
    // Views are made after every allocation: growing the memory detaches the old ones
    const f32 = (ptr, len) => new Float32Array(wasm.memory.buffer, ptr, len);
    return function stretch(stems, rate, semitones = 0) {
        if (rate === 1 && semitones === 0) return stems;
        const factor = wasm.pitch_factor(semitones);
        const stretched = rate / factor;
        const length = stems[0][0].length;
        const frames = wasm.frames(length, stretched);
        const middle = wasm.out_length(length, stretched);
        const out_length = wasm.out_length(length, rate);
        const sizes = [length, length, middle, out_length];
        const [mix, channel, wide, out] = sizes.map((n) => wasm.buffer(n));
        const plan = wasm.plan_buffer(frames);
        try {
            for (const ch of stems.flat()) {
                f32(channel, length).set(ch);
                wasm.add_into(mix, channel, length);
            }
            wasm.splice_plan(mix, length, stretched, plan);
            return stems.map((channels) => channels.map((ch) => {
                f32(channel, length).set(ch);
                wasm.apply_plan(channel, length, plan, frames, wide, middle);
                if (semitones === 0) return f32(wide, middle).slice();
                wasm.resample(wide, middle, out, out_length, factor);
                return f32(out, out_length).slice();
            }));
        } finally {
            [mix, channel, wide, out].forEach((ptr, i) => wasm.release(ptr, sizes[i]));
            wasm.release_plan(plan, frames);
        }
    };
}

/** `save(stems, gains, sample_rate, format)` over an instantiated `stretch.wasm`: the bytes of a file of the stems
 *  (`[[left, right] or [mono], ...]`) added at `gains`, as `format` ('wav' or 'flac'). */
function wasm_save(wasm) {
    const f32 = (ptr, len) => new Float32Array(wasm.memory.buffer, ptr, len);
    return function save(stems, gains, sample_rate, format) {
        if (!(format in FORMATS)) throw new Error(`unknown format ${format}`);
        const length = stems[0][0].length;
        const [left, right, channel] = [0, 1, 2].map(() => wasm.buffer(length));
        const size = wasm.plan_buffer(1);
        let bytes = 0;
        let count = 0;
        try {
            stems.forEach((channels, i) => {
                if (!gains[i]) return;
                // A mono stem is heard on both sides
                [left, right].forEach((side, c) => {
                    f32(channel, length).set(channels[Math.min(c, channels.length - 1)]);
                    wasm.add_scaled(side, channel, length, gains[i]);
                });
            });
            bytes = wasm.encode(left, right, length, sample_rate, FORMATS[format], size);
            count = new Uint32Array(wasm.memory.buffer, size, 1)[0];
            return new Uint8Array(wasm.memory.buffer, bytes, count).slice();
        } finally {
            [left, right, channel].forEach((ptr) => wasm.release(ptr, length));
            wasm.release_plan(size, 1);
            if (bytes) wasm.release_bytes(bytes, count);
        }
    };
}

if (typeof module !== 'undefined') {
    module.exports = { FORMATS, wasm_save, wasm_stretch };
} else if (typeof WorkerGlobalScope !== 'undefined') {
    const wasm = WebAssembly.instantiateStreaming(fetch('/stretch.wasm')).then(({ instance }) => instance.exports);
    const ready = wasm.then(wasm_stretch);
    const saver = wasm.then(wasm_save);
    // `load` keeps the stems here (one copy), `set` replaces one; `stretch` sends back the stems at a speed and key,
    // moved, not copied
    let stems = null;
    self.onmessage = async (e) => {
        switch (e.data.type) {
            case 'load':
                stems = e.data.stems;
                break;
            case 'set':
                stems[e.data.index] = e.data.channels;
                break;
            case 'stretch': {
                const { rate, semitones = 0 } = e.data;
                const untouched = rate === 1 && semitones === 0;
                const stretch = untouched ? null : await ready;
                // Always new arrays: transferring the kept stems would empty them
                const out = stretch ? stretch(stems, rate, semitones) : stems.map((channels) => channels.map((ch) => ch.slice()));
                self.postMessage({ type: 'stretched', rate, semitones, stems: out }, out.flat().map((ch) => ch.buffer));
                break;
            }
            case 'save': {
                // `stems` here are the ones playing (at the speed and key heard), cut to the part saved
                const { id, gains, sample_rate, format } = e.data;
                try {
                    const bytes = (await saver)(e.data.stems, gains, sample_rate, format);
                    self.postMessage({ type: 'saved', id, bytes }, [bytes.buffer]);
                } catch (error) {
                    self.postMessage({ type: 'saved', id, error: String(error.message ?? error) });
                }
                break;
            }
        }
    };
}

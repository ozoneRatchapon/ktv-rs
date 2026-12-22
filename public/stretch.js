// Slow down without changing pitch (plan 005 S2b): the stem mixer's Web Worker. The WSOLA time stretch itself is Rust
// (`stretch/src/wsola.rs`), built to WebAssembly as `/stretch.wasm`; this file only moves samples in and out of it.
// The splice points are found once on the mix of all stems and applied to every stem, so the stems stay sample-locked.
'use strict';

/** `stretch(stems, rate)` over an instantiated `stretch.wasm`. `stems`: [[left, right], ...] Float32Arrays. */
function wasm_stretch(wasm) {
    // Views are made after every allocation: growing the memory detaches the old ones
    const f32 = (ptr, len) => new Float32Array(wasm.memory.buffer, ptr, len);
    return function stretch(stems, rate) {
        if (rate === 1) return stems;
        const length = stems[0][0].length;
        const frames = wasm.frames(length, rate);
        const out_length = wasm.out_length(length, rate);
        const [mix, channel, out] = [wasm.buffer(length), wasm.buffer(length), wasm.buffer(out_length)];
        const plan = wasm.plan_buffer(frames);
        try {
            for (const ch of stems.flat()) {
                f32(channel, length).set(ch);
                wasm.add_into(mix, channel, length);
            }
            wasm.splice_plan(mix, length, rate, plan);
            return stems.map((channels) => channels.map((ch) => {
                f32(channel, length).set(ch);
                wasm.apply_plan(channel, length, plan, frames, out, out_length);
                return f32(out, out_length).slice();
            }));
        } finally {
            [[mix, length], [channel, length], [out, out_length]].forEach(([ptr, len]) => wasm.release(ptr, len));
            wasm.release_plan(plan, frames);
        }
    };
}

if (typeof module !== 'undefined') {
    module.exports = { wasm_stretch };
} else if (typeof WorkerGlobalScope !== 'undefined') {
    const ready = WebAssembly.instantiateStreaming(fetch('/stretch.wasm')).then(({ instance }) => wasm_stretch(instance.exports));
    // `load` keeps the stems here (one copy), `set` replaces one; `stretch` sends back the stems at a speed, moved, not copied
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
                const stretch = e.data.rate === 1 ? null : await ready;
                // Always new arrays: transferring the kept stems would empty them
                const out = stretch ? stretch(stems, e.data.rate) : stems.map((channels) => channels.map((ch) => ch.slice()));
                self.postMessage({ type: 'stretched', rate: e.data.rate, stems: out }, out.flat().map((ch) => ch.buffer));
                break;
            }
        }
    };
}

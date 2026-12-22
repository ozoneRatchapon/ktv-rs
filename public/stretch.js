// Slow down without changing pitch (plan 005 S2b): WSOLA time stretch for the stem mixer, run in a Web Worker.
// The splice points are found once on the mix of all stems and applied to every stem, so the stems stay sample-locked
// to each other (stretching the stems and adding them up equals stretching the song).
'use strict';

/** Samples per spliced frame (46 ms at 44.1 kHz) and the output step: frames overlap by half. */
const FRAME = 2048;
const HOP = FRAME / 2;
/** How far a frame may move from its nominal place to line up with the one before (5.8 ms each way). */
const SEEK = 256;
/** Correlation runs on the mix averaged over this many samples, then is refined at full rate. */
const COARSE = 4;

/** Periodic Hann: at half overlap the windows add up to 1. */
const WINDOW = Float32Array.from({ length: FRAME }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / FRAME));

function decimate(signal, factor) {
    const out = new Float32Array(Math.floor(signal.length / factor));
    for (let i = 0; i < out.length; i++) {
        let sum = 0;
        for (let j = 0; j < factor; j++) sum += signal[i * factor + j];
        out[i] = sum / factor;
    }
    return out;
}

function correlation(signal, a, b, length, step = 1) {
    let sum = 0;
    for (let i = 0; i < length; i += step) sum += signal[a + i] * signal[b + i];
    return sum;
}

/** Input start of every output frame for `rate` (0.5 = half speed): each frame is taken near where the speed puts
 *  it, at the offset whose start best continues the frame before (cross-correlation over the overlap). */
function splice_plan(mix, rate) {
    const last = mix.length - FRAME;
    const frames = Math.max(1, Math.ceil(mix.length / rate / HOP));
    const plan = new Int32Array(frames);
    if (last <= 0) return plan;
    const coarse = decimate(mix, COARSE);
    const c_overlap = HOP / COARSE;
    for (let k = 1; k < frames; k++) {
        const natural = Math.min(plan[k - 1] + HOP, last);
        const nominal = Math.min(Math.round(k * HOP * rate), last);
        const lo = Math.max(0, nominal - SEEK);
        const hi = Math.min(last, nominal + SEEK);
        let best = nominal;
        let best_score = -Infinity;
        for (let c = Math.ceil(lo / COARSE); c * COARSE <= hi && c + c_overlap <= coarse.length; c++) {
            if (Math.abs(c * COARSE - nominal) > SEEK) continue;
            const score = correlation(coarse, Math.floor(natural / COARSE), c, c_overlap);
            if (score > best_score) [best, best_score] = [c * COARSE, score];
        }
        best_score = -Infinity;
        const around = best;
        for (let p = Math.max(lo, around - COARSE); p <= Math.min(hi, around + COARSE); p++) {
            const score = correlation(mix, natural, p, HOP, 2);
            if (score > best_score) [best, best_score] = [p, score];
        }
        plan[k] = best;
    }
    return plan;
}

/** One channel laid out by `plan`: `length` samples of windowed frames added at every HOP. */
function apply_plan(channel, plan, length) {
    const out = new Float32Array(length);
    const weight = new Float32Array(length);
    plan.forEach((from, k) => {
        const at = k * HOP;
        const n = Math.min(FRAME, length - at, channel.length - from);
        for (let i = 0; i < n; i++) {
            out[at + i] += WINDOW[i] * channel[from + i];
            weight[at + i] += WINDOW[i];
        }
    });
    for (let i = 0; i < length; i++) if (weight[i] > 1e-3) out[i] /= weight[i];
    return out;
}

/** Every channel of every stem at `rate` of its speed, same pitch. `stems`: [[left, right], ...]. */
function stretch(stems, rate) {
    if (rate === 1) return stems;
    const length = stems[0][0].length;
    const mix = new Float32Array(length);
    for (const channels of stems) for (const ch of channels) for (let i = 0; i < length; i++) mix[i] += ch[i];
    const plan = splice_plan(mix, rate);
    const out_length = Math.round(length / rate);
    return stems.map((channels) => channels.map((ch) => apply_plan(ch, plan, out_length)));
}

if (typeof module !== 'undefined') {
    module.exports = { FRAME, HOP, SEEK, apply_plan, splice_plan, stretch };
} else if (typeof WorkerGlobalScope !== 'undefined') {
    // `load` keeps the stems here (one copy), `set` replaces one; `stretch` sends back the stems at a speed, moved, not copied
    let stems = null;
    self.onmessage = (e) => {
        switch (e.data.type) {
            case 'load':
                stems = e.data.stems;
                break;
            case 'set':
                stems[e.data.index] = e.data.channels;
                break;
            case 'stretch': {
                // Always new arrays: transferring the kept stems would empty them
                const out = e.data.rate === 1 ? stems.map((channels) => channels.map((ch) => ch.slice())) : stretch(stems, e.data.rate);
                self.postMessage({ type: 'stretched', rate: e.data.rate, stems: out }, out.flat().map((ch) => ch.buffer));
                break;
            }
        }
    };
}

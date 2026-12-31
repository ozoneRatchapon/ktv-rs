// Reading chord sheets on a page (/chords, /band): the Rust reader (chordsheet/, built to /chordsheet.wasm) and the
// sheets themselves, the ones written on this device over the ones the owner approved.
'use strict';

const KtvChordReader = (() => {
    const SHEETS_STORE = 'ktv.sheets.v1';
    /** Song themes, as src/chords/theme.rs and worker/chords.js name them. */
    const THEMES = {
        crush: 'Falling in love · แอบชอบ', love: 'In love · รักกัน', longing: 'Missing someone · คิดถึง', unrequited: 'One-sided love · รักข้างเดียว',
        heartbreak: 'Heartbreak · อกหัก', comfort: 'Comfort · ให้กำลังใจ', fun: 'Fun · สนุก',
    };

    /** `read(key, text, shift)` over an instantiated `chordsheet.wasm`: the sheet to draw, or `{error, line}`. */
    function wasm_reader(wasm) {
        return (key, text, shift) => {
            const input = new TextEncoder().encode(`${key ?? ''}\n${text}`);
            const at = wasm.text_buffer(input.length);
            const out_len = wasm.text_buffer(4);
            new Uint8Array(wasm.memory.buffer, at, input.length).set(input);
            const out = wasm.sheet_json(at, input.length, shift, out_len);
            const len = new DataView(wasm.memory.buffer).getUint32(out_len, true);
            const answer = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, out, len)));
            wasm.release_text(at, input.length);
            wasm.release_text(out_len, 4);
            wasm.release_text(out, len);
            return answer;
        };
    }

    /** The reader, or null when it cannot load. */
    const load_reader = () => WebAssembly.instantiateStreaming(fetch('/chordsheet.wasm')).then(({ instance }) => wasm_reader(instance.exports), () => null);
    /** The approved sheets by code; none when they cannot load. */
    const load_published = () => fetch('/api/data/chords.json').then((r) => (r.ok ? r.json() : {})).catch(() => ({}));

    /** A stored object, or `{}` when there is none or it is unreadable. */
    function load(key) {
        try {
            const value = JSON.parse(localStorage.getItem(key));
            return value && typeof value === 'object' && !Array.isArray(value) ? value : {};
        } catch {
            return {};
        }
    }
    function store(key, value) {
        try {
            localStorage.setItem(key, JSON.stringify(value));
            return true;
        } catch {
            return false;
        }
    }

    return { SHEETS_STORE, THEMES, load, load_published, load_reader, store, wasm_reader };
})();

if (typeof module !== 'undefined') module.exports = KtvChordReader;

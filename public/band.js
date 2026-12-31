// A medley's chords on one page for a live band (/band, plan 010 C4): every part's sheet in playing order, moved to one
// key if wanted. The medley comes in the address after `#`, as the share link has it (src/medley/share.rs), so it never
// reaches the server. A band can move any song; the karaoke videos cannot.
'use strict';

const { SHEETS_STORE, load, load_published, load_reader, store } = typeof module !== 'undefined' ? require('./chord_reader.js') : KtvChordReader;
const VIEW_STORE = 'ktv.band_view.v1';
const MAX_VIEWS = 20;
const MAX_PARTS = 20;
const SIZES = [0.6, 0.75, 0.9, 1, 1.2, 1.4, 1.7, 2];
/** Major keys with their relative minors: a minor song goes to the minor one, so all share the same notes. */
const TARGETS = ['C / Am', 'Db / Bbm', 'D / Bm', 'Eb / Cm', 'E / C#m', 'F / Dm', 'F# / Ebm', 'G / Em', 'Ab / Fm', 'A / F#m', 'Bb / Gm', 'B / G#m'];
const LETTERS = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };

/** The medley in the address: `{title, parts: [{code, start, end}]}`, or null. */
function parse_medley(hash) {
    const params = new URLSearchParams(hash.replace(/^#/, ''));
    const parts = (params.get('parts') ?? '').split(',').map((part) => {
        const [, code, start, end] = part.match(/^(\d{5}):(\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)g?$/) ?? [];
        return code && Number(end) > Number(start) ? { code, start: Number(start), end: Number(end) } : null;
    }).filter(Boolean).slice(0, MAX_PARTS);
    return parts.length > 0 ? { title: (params.get('medley') ?? '').trim(), parts } : null;
}

/** The place (0-11) of a key's major or relative major: Am and C are both 0. Null when it is no key. */
function family(key) {
    const [, letter, mark, minor] = /^([A-G])([#b]?)(m?)$/.exec(key ?? '') ?? [];
    if (!letter) return null;
    return (LETTERS[letter] + (mark === '#' ? 1 : mark === 'b' ? 11 : 0) + (minor ? 3 : 0)) % 12;
}

/** Half steps from `key` to the target family, the short way (-5 to +6); 0 when either is unknown. */
function shift_to(key, target) {
    const from = family(key);
    if (from === null || target === null) return 0;
    return ((target - from + 5 + 12) % 12) - 5;
}

const signed = (n) => (n > 0 ? `+${n}` : `−${-n}`);

/** What changes between two parts, in words: `Bm → D · 92 → 100 BPM`; unknown things say so. */
function join_text(before, after) {
    const key = (p) => p.key ?? '?';
    const keys = before.key && before.key === after.key ? `stay in ${after.key}` : `${key(before)} → ${key(after)}`;
    const [a, b] = [before.bpm, after.bpm].map((n) => (n ? Math.round(n) : null));
    const speed = a && b ? (a === b ? `stay at ${b} BPM` : `${a} → ${b} BPM (${signed(b - a)})`) : 'speed: agree by ear';
    return `${keys} · ${speed}`;
}

function main() {
    const $ = (id) => document.getElementById(id);
    const element = (tag, props = {}, ...children) => {
        const node = Object.assign(document.createElement(tag), props);
        node.append(...children);
        return node;
    };
    const clock = (secs) => `${Math.floor(secs / 60)}:${String(Math.floor(secs % 60)).padStart(2, '0')}`;

    let read = null;
    let sheets = {};
    let titles = new Map();
    let medley = null;
    let views = load(VIEW_STORE);
    // This medley's own settings: { target, moved: {part: half steps}, left_out: {part: [section]}, at }
    let view = {};

    const open = () => {
        medley = parse_medley(location.hash);
        view = { target: null, moved: {}, left_out: {}, ...views.medleys?.[location.hash] };
    };
    const keep = () => {
        const all = { ...views.medleys, [location.hash]: { ...view, at: Date.now() } };
        const newest = Object.entries(all).sort(([, a], [, b]) => b.at - a.at).slice(0, MAX_VIEWS);
        views = { ...views, medleys: Object.fromEntries(newest) };
        store(VIEW_STORE, views);
        draw();
    };

    const draw_part = (part, i, facts) => {
        const { sheet, shift, drawn } = facts;
        const move = (by) => {
            view.moved = { ...view.moved, [i]: (view.moved[i] ?? 0) + by };
            keep();
        };
        const step = (label, by, name) => {
            const button = element('button', { type: 'button', textContent: label });
            button.setAttribute('aria-label', `${facts.title}: ${name}`);
            button.addEventListener('click', () => move(by));
            return button;
        };
        const about = [
            facts.key ? (shift ? `${facts.from} → ${facts.key} (${signed(shift)})` : `key ${facts.key}`) : null,
            facts.bpm ? `♩ ${facts.bpm}` : null,
            sheet ? `${sheet.beats ?? 4}/${sheet.beats === 6 ? 8 : 4}` : null,
            `${clock(part.start)}–${clock(part.end)} of the karaoke`,
        ].filter(Boolean).join(' · ');
        const head = element('div', { className: 'row' },
            element('h2', { lang: 'th', textContent: `${i + 1}. ${facts.title}` }),
            element('span', { className: 'about', textContent: about }));
        const box = element('section', { className: 'part' }, head);
        if (!drawn || drawn.sections.length === 0) {
            box.append(element('p', { className: 'muted' }, 'No chords for this song yet. ',
                element('a', { href: `/chords#${part.code}`, target: '_blank', textContent: 'Write its chord sheet ↗' })));
            return box;
        }
        head.append(element('span', { className: 'moves' }, step('−', -1, 'half a step lower'), step('+', 1, 'half a step higher')));
        const left_out = new Set(view.left_out[i] ?? []);
        drawn.sections.forEach((section, s) => {
            const out = left_out.has(s);
            const name = section.times > 1 ? `${section.name} ×${section.times}`.trim() : section.name || 'Chords';
            const toggle = element('button', { type: 'button', className: 'section_name', textContent: name, title: out ? 'Play this section' : 'Leave this section out' });
            toggle.setAttribute('aria-pressed', String(!out));
            toggle.addEventListener('click', () => {
                if (!left_out.delete(s)) left_out.add(s);
                view.left_out = { ...view.left_out, [i]: [...left_out].sort((a, b) => a - b) };
                keep();
            });
            const bars = section.bars.map((bar) => element('div', { className: 'bar' }, ...bar.map(([text, share]) => {
                const span = element('span', { textContent: text });
                span.style.setProperty('--share', share);
                return span;
            })));
            box.append(element('div', { className: out ? 'section out' : 'section' }, toggle, ...(out ? [] : [element('div', { className: 'bars' }, ...bars)])));
        });
        return box;
    };

    const draw = () => {
        $('empty').hidden = medley !== null;
        $('controls').hidden = medley === null;
        $('title').textContent = medley ? medley.title || 'Medley' : '';
        document.documentElement.style.setProperty('--size', views.size ?? 1);
        $('target').value = view.target === null ? '' : String(view.target);
        if (!medley || !read) return $('parts').replaceChildren();
        const facts = medley.parts.map((part, i) => {
            const sheet = sheets[part.code] ?? null;
            const plain = sheet ? read(sheet.key, sheet.text ?? '', 0) : null;
            const from = sheet?.key ?? plain?.guess ?? null;
            const shift = shift_to(from, view.target) + (view.moved[i] ?? 0);
            const drawn = !sheet || plain.error ? null : read(from, sheet.text ?? '', shift);
            return { sheet, from, shift, drawn, key: drawn?.key ?? null, bpm: sheet?.bpm ?? null, title: titles.get(part.code) ?? sheet?.title ?? `#${part.code}` };
        });
        $('parts').replaceChildren(...medley.parts.flatMap((part, i) => {
            const box = draw_part(part, i, facts[i]);
            return i === 0 ? [box] : [element('p', { className: 'join', textContent: `↓ ${join_text(facts[i - 1], facts[i])}` }), box];
        }));
        $('reset').hidden = view.target === null && Object.values(view.moved).every((n) => n === 0) && Object.values(view.left_out).every((s) => s.length === 0);
    };

    $('target').append(element('option', { value: '', textContent: 'Each song in its own key' }), ...TARGETS.map((name, i) => element('option', { value: String(i), textContent: `All in ${name}` })));
    $('target').addEventListener('change', () => {
        view.target = $('target').value === '' ? null : Number($('target').value);
        view.moved = {};
        keep();
    });
    const resize = (by) => {
        const at = SIZES.indexOf(views.size ?? 1);
        views.size = SIZES[Math.min(SIZES.length - 1, Math.max(0, (at < 0 ? 3 : at) + by))];
        keep();
    };
    $('smaller').addEventListener('click', () => resize(-1));
    $('bigger').addEventListener('click', () => resize(1));
    $('print').addEventListener('click', () => print());
    $('reset').addEventListener('click', () => {
        view = { target: null, moved: {}, left_out: {} };
        keep();
    });
    addEventListener('hashchange', () => {
        open();
        draw();
    });

    open();
    draw();
    Promise.all([load_reader(), load_published()]).then(async ([reader, published]) => {
        if (!reader) {
            $('note').textContent = 'Could not load the chord reader. Reload the page.';
            return;
        }
        read = reader;
        sheets = { ...published, ...load(SHEETS_STORE) };
        draw();
        // Names of songs without a sheet
        if (medley?.parts.some((p) => !sheets[p.code]?.title)) {
            titles = new Map((await KtvSongSearch.load_songs()).map((s) => [s.code, s.title]));
            draw();
        }
    });
}

if (typeof module !== 'undefined') module.exports = { family, join_text, parse_medley, shift_to };
else main();

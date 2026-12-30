// The owner's song request page (/approve, plan 006 D4): links singers sent wait here; Approve puts one in the
// songbook (worker/requests.js writes extras.json in R2), Reject drops it, Remove takes an approved one out.
// The owner key comes once in the link (#key=...) and is kept in this browser only.
'use strict';

const KEY_STORE = 'ktv.admin_key';
const TIMINGS_PATH = '/api/admin/timings';
const VIDEOS_PATH = '/api/admin/videos';
const CHORDS_PATH = '/api/admin/chords';
const REASONS = { rights: 'Copyright problem', broken: 'Does not play', wrong: 'Wrong song or bad quality', karaoke: 'Karaoke wanted' };
/** Well into the first verse: where the owner compares the two videos */
const KARAOKE_SECS = 45;

/** The key from `#key=...`, or null. */
function key_of_hash(hash) {
    const key = new URLSearchParams(String(hash).replace(/^#/, '')).get('key');
    return key && /^[A-Za-z0-9_-]{20,128}$/.test(key) ? key : null;
}

function main() {
    const $ = (id) => document.getElementById(id);
    const from_link = key_of_hash(location.hash);
    if (from_link) localStorage.setItem(KEY_STORE, from_link);
    if (location.hash) history.replaceState(null, '', location.pathname);
    let key = localStorage.getItem(KEY_STORE) ?? '';

    const say = (text, error = false) => {
        $('status').textContent = text;
        $('status').classList.toggle('error', error);
    };
    const call = (method, body, path = '/api/admin/requests') => fetch(path, {
        method,
        headers: { authorization: `Bearer ${key}`, ...(body ? { 'content-type': 'application/json' } : {}) },
        body: body ? JSON.stringify(body) : undefined,
    }).then(async (r) => ({ status: r.status, data: await r.json().catch(() => ({})) }), () => ({ status: 0, data: {} }));

    // `dataset` is read-only as a whole: its entries are copied one by one
    const element = (tag, { dataset = {}, ...props } = {}, ...children) => {
        const node = Object.assign(document.createElement(tag), props);
        Object.assign(node.dataset, dataset);
        node.append(...children);
        return node;
    };

    const act = async (body, done_text) => {
        say('…');
        const { status, data } = await call('POST', body);
        if (status === 200) say(data.code ? `${done_text} #${data.code}` : done_text);
        else say(data.error === 'already' ? 'Already approved.' : `Did not work (${data.error ?? status}).`, true);
        load();
    };

    const pending_item = (p) => {
        const title = element('input', { type: 'text', value: p.guess?.title ?? p.title, name: `title_${p.id}` });
        const artist = element('input', { type: 'text', value: p.guess?.artist ?? '', name: `artist_${p.id}` });
        const unofficial = element('input', { type: 'checkbox', checked: true, name: `unofficial_${p.id}` });
        const approve = element('button', { type: 'button', className: 'approve', textContent: 'Approve' });
        const reject = element('button', { type: 'button', className: 'secondary reject', textContent: 'Reject' });
        approve.addEventListener('click', () => act({ action: 'approve', id: p.id, title: title.value, artist: artist.value, unofficial: unofficial.checked }, `Approved: ${title.value}`));
        reject.addEventListener('click', () => act({ action: 'reject', id: p.id }, 'Rejected.'));
        return element('li', { className: 'request', dataset: { id: p.id } },
            element('img', { src: `https://i.ytimg.com/vi/${p.id}/mqdefault.jpg`, alt: '', loading: 'lazy' }),
            element('p', { className: 'video', textContent: p.title }),
            element('p', { className: 'muted' }, `${p.channel} · `, element('a', { href: `https://www.youtube.com/watch?v=${p.id}`, target: '_blank', rel: 'noopener', textContent: 'Watch ↗' })),
            element('label', {}, 'Song title', title),
            element('label', {}, 'Artist', artist),
            element('label', { className: 'check' }, unofficial, 'Unofficial upload (fan or MIDI karaoke, not the label)'),
            element('div', { className: 'row' }, approve, reject));
    };

    const approved_item = (a) => {
        const remove = element('button', { type: 'button', className: 'secondary', textContent: 'Remove' });
        remove.addEventListener('click', () => act({ action: 'remove', id: a.id }, `Removed: ${a.title}`));
        return element('li', { dataset: { id: a.id } },
            element('span', { className: 'code', textContent: `#${a.code}` }),
            element('span', { className: 'grow', textContent: a.artist ? `${a.title} · ${a.artist}` : a.title }),
            a.unofficial ? element('span', { className: 'tag', textContent: 'Unofficial' }) : '',
            remove);
    };

    const act_on = async (path, body, done_text) => {
        say('…');
        const { status, data } = await call('POST', body, path);
        if (status === 200) say(done_text);
        else say(`Did not work (${data.error ?? status}).`, true);
        load();
    };

    // The same moment in both videos: the karaoke at KARAOKE_SECS, the original where the timing says it is then
    const listen = (t) => {
        const link = (id, secs, label) => element('a', { href: `https://www.youtube.com/watch?v=${id}&t=${Math.max(0, Math.round(secs))}s`, target: '_blank', rel: 'noopener', textContent: label });
        return element('p', { className: 'muted' },
            link(t.id, KARAOKE_SECS, 'Karaoke ↗'), ' · ', link(t.guide, t.offset_secs + t.rate * KARAOKE_SECS, 'Vocal at the same moment ↗'));
    };

    const timing_item = (t, approved) => {
        const name = t.title ? `${t.title} · ${t.artist}` : t.id;
        const button = (action, label, className, done) => {
            const node = element('button', { type: 'button', className, textContent: label });
            node.addEventListener('click', () => act_on(TIMINGS_PATH, { action, id: t.id }, done));
            return node;
        };
        return element('li', { className: 'request', dataset: { id: t.id } },
            element('p', { className: 'video', textContent: name }),
            element('p', { className: 'muted', textContent: `offset ${t.offset_secs.toFixed(2)} s · speed ${t.rate.toFixed(4)}` }),
            listen(t),
            element('div', { className: 'row' }, ...(approved
                ? [button('remove', 'Remove', 'secondary', 'Removed.')]
                : [button('approve', 'Approve', 'approve', 'Approved.'), button('reject', 'Reject', 'secondary reject', 'Rejected.')])));
    };

    const video_button = (action, v, label, className, done) => {
        const node = element('button', { type: 'button', className, textContent: label });
        node.addEventListener('click', () => act_on(VIDEOS_PATH, { action, id: v.id }, done));
        return node;
    };
    const video_name = (v) => `${v.title} · ${v.artist}`;

    const report_item = (v) => element('li', { className: 'request', dataset: { id: v.id } },
        element('p', { className: 'video', textContent: `#${v.code} ${video_name(v)}` }),
        element('p', { className: 'tag', textContent: Object.entries(v.reasons).map(([reason, n]) => `${REASONS[reason] ?? reason} ×${n}`).join(' · ') }),
        element('p', { className: 'muted' }, element('a', { href: `https://www.youtube.com/watch?v=${v.id}`, target: '_blank', rel: 'noopener', textContent: 'Watch ↗' })),
        element('div', { className: 'row' },
            video_button('hide', v, 'Hide', 'hide', `Hidden: ${v.title}`),
            video_button('dismiss', v, 'Dismiss', 'secondary', 'Dismissed.')));

    // A song with only its MV that singers asked for: the owner looks for a karaoke upload and pastes its link, which
    // then waits under "Waiting" like any request
    const wanted_item = (v) => {
        const link = element('input', { type: 'text', placeholder: 'Karaoke link (YouTube)', name: `karaoke_${v.id}` });
        const add = element('button', { type: 'button', textContent: 'Add link' });
        add.addEventListener('click', () => act_on('/api/song_request', { url: link.value }, 'Link added: approve it under Waiting.'));
        const query = encodeURIComponent(`${v.title} ${v.artist} karaoke`);
        return element('li', { className: 'request', dataset: { id: v.id } },
            element('p', { className: 'video', textContent: `#${v.code} ${video_name(v)}` }),
            element('p', { className: 'tag', textContent: `${REASONS.karaoke} ×${v.reasons.karaoke}` }),
            element('p', { className: 'muted' }, element('a', { href: `https://www.youtube.com/results?search_query=${query}`, target: '_blank', rel: 'noopener', textContent: 'Find a karaoke upload ↗' })),
            link,
            element('div', { className: 'row' }, add, video_button('dismiss', v, 'Dismiss', 'secondary', 'Dismissed.')));
    };
    const only_wished = (v) => Object.keys(v.reasons).every((reason) => reason === 'karaoke');

    const hidden_item = (v) => element('li', { dataset: { id: v.id } },
        element('span', { className: 'code', textContent: `#${v.code}` }),
        element('span', { className: 'grow', textContent: video_name(v) }),
        video_button('show', v, 'Show again', 'secondary show', `Back in the songbook: ${v.title}`));

    const load_videos = async () => {
        const { status, data } = await call('GET', null, VIDEOS_PATH);
        if (status !== 200) return say(`Could not load the video reports (${data.error ?? status}).`, true);
        const wanted = data.pending.filter(only_wished).sort((a, b) => b.reasons.karaoke - a.reasons.karaoke);
        const problems = data.pending.filter((v) => !only_wished(v));
        $('wanted').replaceChildren(...wanted.map(wanted_item));
        $('wanted_count').textContent = `(${wanted.length})`;
        $('reports').replaceChildren(...problems.map(report_item));
        $('hidden_songs').replaceChildren(...[...data.hidden].reverse().map(hidden_item));
        $('reports_count').textContent = `(${problems.length})`;
        $('hidden_count').textContent = `(${data.hidden.length})`;
    };

    const load_timings = async () => {
        const { status, data } = await call('GET', null, TIMINGS_PATH);
        if (status !== 200) return say(`Could not load the timing reports (${data.error ?? status}).`, true);
        $('timings').replaceChildren(...data.pending.map((t) => timing_item(t, false)));
        $('timed').replaceChildren(...[...data.approved].reverse().map((t) => timing_item(t, true)));
        $('timings_count').textContent = `(${data.pending.length})`;
        $('timed_count').textContent = `(${data.approved.length})`;
    };

    const sheet_button = (action, s, label, className, done) => {
        const node = element('button', { type: 'button', className, textContent: label });
        node.addEventListener('click', () => act_on(CHORDS_PATH, { action, code: s.code }, done));
        return node;
    };
    const sheet_facts = (s) => [s.key && `key ${s.key}`, s.bpm && `${s.bpm} BPM`, s.start_secs !== null && `bar 1 at ${s.start_secs} s`].filter(Boolean).join(' · ');

    const sheet_item = (s) => element('li', { className: 'request', dataset: { code: s.code } },
        element('p', { className: 'video', textContent: `#${s.code} ${video_name(s)}` }),
        element('p', { className: 'muted', textContent: sheet_facts(s) }),
        s.text ? element('pre', { textContent: s.text }) : '',
        element('div', { className: 'row' },
            sheet_button('approve', s, 'Approve', 'approve', `Approved: ${s.title}`),
            sheet_button('reject', s, 'Reject', 'secondary reject', 'Rejected.')));

    const sheeted_item = (s) => element('li', { dataset: { code: s.code } },
        element('span', { className: 'code', textContent: `#${s.code}` }),
        element('a', { className: 'grow', href: `/chords#${s.code}`, textContent: video_name(s) }),
        element('span', { className: 'muted', textContent: sheet_facts(s) }),
        sheet_button('remove', s, 'Remove', 'secondary', `Removed: ${s.title}`));

    const load_sheets = async () => {
        const { status, data } = await call('GET', null, CHORDS_PATH);
        if (status !== 200) return say(`Could not load the chord sheets (${data.error ?? status}).`, true);
        $('sheets').replaceChildren(...data.pending.map(sheet_item));
        $('sheeted').replaceChildren(...data.approved.map(sheeted_item));
        $('sheets_count').textContent = `(${data.pending.length})`;
        $('sheeted_count').textContent = `(${data.approved.length})`;
    };

    const load = async () => {
        if (!key) {
            $('key_form').hidden = false;
            return;
        }
        const { status, data } = await call('GET');
        if (status === 401) {
            say('Wrong key.', true);
            localStorage.removeItem(KEY_STORE);
            key = '';
            $('lists').hidden = true;
            $('key_form').hidden = false;
            return;
        }
        if (status !== 200) return say(`Could not load (${data.error ?? status}).`, true);
        $('key_form').hidden = true;
        $('lists').hidden = false;
        $('pending').replaceChildren(...data.pending.map(pending_item));
        $('approved').replaceChildren(...[...data.approved].reverse().map(approved_item));
        $('pending_count').textContent = `(${data.pending.length})`;
        $('approved_count').textContent = `(${data.approved.length})`;
        if (data.pending.length === 0 && $('status').textContent === '') say('No songs waiting.');
        await Promise.all([load_videos(), load_timings(), load_sheets()]);
    };

    $('key_form').addEventListener('submit', (event) => {
        event.preventDefault();
        key = $('key').value.trim();
        localStorage.setItem(KEY_STORE, key);
        say('');
        load();
    });
    $('refresh').addEventListener('click', () => {
        say('');
        load();
    });
    load();
}

if (typeof module !== 'undefined') module.exports = { key_of_hash };
else main();

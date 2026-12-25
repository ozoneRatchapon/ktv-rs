// The owner's song request page (/approve, plan 006 D4): links singers sent wait here; Approve puts one in the
// songbook (worker/requests.js writes extras.json in R2), Reject drops it, Remove takes an approved one out.
// The owner key comes once in the link (#key=...) and is kept in this browser only.
'use strict';

const KEY_STORE = 'ktv.admin_key';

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
    const call = (method, body) => fetch('/api/admin/requests', {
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
        if (data.pending.length === 0 && $('status').textContent === '') say('Nothing waiting.');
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

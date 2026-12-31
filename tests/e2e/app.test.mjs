// End-to-end checks of the release build in headless Chrome.
// Run: tools/build_web.sh && npx wrangler dev --port 8788, then `node --test tests/e2e/app.test.mjs`.
import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { app_url, launch, sleep } from './cdp.mjs';

let browser;
before(async () => { browser = await launch(); });
after(async () => { await browser?.close(); });

/** Fresh page (own storage) on the app; checks no errors / CSP violations when the test is done. */
async function with_page(opts, body) {
  const page = await browser.new_page(opts);
  try {
    await page.goto();
    await body(page);
    assert.deepEqual(await page.eval('window.__csp'), [], 'CSP violations');
    assert.deepEqual(page.errors, [], 'console errors');
  } finally {
    await page.close();
  }
}

const help_open = `!!document.querySelector('.shortcut-help')`;
const search_value = `document.getElementById('song_search').value`;

test('page shell: lang, title, favicon, named form fields', () => with_page({}, async (page) => {
  assert.equal(await page.eval('document.documentElement.lang'), 'en');
  assert.equal(await page.eval('document.title'), 'KTV-RS · Thai Karaoke');
  assert.ok(await page.eval(`document.querySelectorAll('.song-title[lang=th]').length > 0`), 'song titles tagged Thai');
  assert.equal(await page.eval(`fetch(document.querySelector('link[rel=icon]').href).then((r) => r.status)`), 200);
  assert.equal(await page.eval(`[...document.querySelectorAll('input, select, textarea')].filter((e) => !e.id || !e.name).length`), 0);
  assert.equal(await page.eval(`getComputedStyle(document.querySelector('.boot-splash')).display`), 'none', 'splash hidden once mounted');
  assert.ok(await page.eval(`fetch('/').then((r) => r.text()).then((html) => /<link rel="stylesheet" href="[^"]*main-[^"]*\.css"/.test(html))`), 'stylesheet in the static head');
  assert.equal(await page.eval(`fetch('/robots.txt').then((r) => r.text())`), 'User-agent: *\nAllow: /\n');
  // Link preview: the card is served as a PNG from this site's path (absolute URL points at prod)
  const og = await page.eval(`new URL(document.querySelector('meta[property="og:image"]').content).pathname`);
  assert.equal(og, '/og-image.png');
  assert.equal(await page.eval(`fetch('/og-image.png').then((r) => r.status + ' ' + r.headers.get('content-type'))`), '200 image/png');
  assert.equal(await page.eval(`document.querySelector('meta[name="twitter:card"]').content`), 'summary_large_image');
}));

test('type-to-search works, including after focus moved into a player iframe', () => with_page({}, async (page) => {
  await page.key('k');
  await page.wait_for(`${search_value} === 'k'`);
  const focus = await page.eval(`(async () => {
    const f = document.createElement('iframe');
    document.body.appendChild(f);
    await new Promise((r) => setTimeout(r, 100));
    f.contentWindow.focus();
    f.focus();
    const during = document.activeElement.tagName;
    await new Promise((r) => setTimeout(r, 100));
    const after = document.activeElement.tagName;
    f.remove();
    return during + '>' + after;
  })()`);
  assert.equal(focus, 'IFRAME>BODY', 'focus handed back to the page');
  await page.key('t');
  await page.wait_for(`${search_value} === 'kt'`);
  await page.key('Backspace');
  await page.wait_for(`${search_value} === 'k'`);
  await page.key('Escape');
  await page.wait_for(`${search_value} === ''`);
}));

test('shortcut help: open on first visit, ? toggles without typing, Close is remembered', () => with_page({}, async (page) => {
  assert.ok(await page.eval(help_open), 'open on a first visit');
  await page.key('?');
  await page.wait_for(`!${help_open}`);
  await page.key('?');
  await page.wait_for(help_open);
  assert.equal(await page.eval(search_value), '', '? is not typed into search');
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close').click()`);
  await page.wait_for(`!${help_open}`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.settings.v1')).seen_shortcuts === true`);
  await page.reload();
  assert.equal(await page.eval(help_open), false, 'stays closed after reload');
  await page.click('button[aria-label="Keyboard shortcuts"]');
  await page.wait_for(help_open);
}));

test('shortcut help: never opens by itself on a touch screen with no mouse; the button still opens it', () => with_page({ width: 390, height: 844 }, async (page) => {
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'hover', value: 'none' }, { name: 'pointer', value: 'coarse' }] });
  await page.reload();
  assert.equal(await page.eval(`matchMedia('(hover: none) and (pointer: coarse)').matches`), true, 'emulated phone');
  assert.equal(await page.eval(help_open), false, 'closed on a phone');
  await page.click('button[aria-label="Keyboard shortcuts"]');
  await page.wait_for(help_open);
}));

test('top hits: numbered, most viewed first, a label gets its own list, All goes back', () => with_page({}, async (page) => {
  const count = `parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10)`;
  const chip = (name) => page.eval(`[...document.querySelectorAll('.chip')].find((c) => c.textContent === '${name}').click()`);
  const badges = `[...document.querySelectorAll('.hit-badge')].map((e) => e.textContent)`;
  const codes = `[...document.querySelectorAll('.song-code-tag')].map((e) => e.textContent.replace('#', ''))`;
  await page.wait_for(`${count} > 5000`);
  await chip('🔥 Top hits');
  await page.wait_for(`${count} === 100`);
  assert.deepEqual((await page.eval(badges)).slice(0, 3), ['No. 1', 'No. 2', 'No. 3']);
  const places = new Map(JSON.parse(readFileSync(new URL('../../assets/popularity.json', import.meta.url), 'utf8')).codes.map((code, i) => [String(code), i]));
  const order = (await page.eval(codes)).map((code) => places.get(code));
  assert.deepEqual(order, [...order].sort((a, b) => a - b));
  // One label's own top list, numbered from 1
  await page.eval(`(() => { const s = document.getElementById('label_filter'); s.value = 'Smallroom Karaoke'; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await page.wait_for(`[...document.querySelectorAll('.song-artist')].every((e) => e.textContent.includes('Smallroom Karaoke')) && ${badges}[0] === 'No. 1'`);
  await page.eval(`(() => { const s = document.getElementById('label_filter'); s.value = ''; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await chip('All');
  await page.wait_for(`${count} > 5000 && ${badges}.length === 0`);
}));

test('sung most here: a song sung past its half is counted, a skipped one is not', () => with_page({}, async (page) => {
  const badges = `[...document.querySelectorAll('.sung-badge')].map((e) => e.textContent)`;
  const codes = `[...document.querySelectorAll('.song-code-tag')].map((e) => e.textContent)`;
  const play = async (code) => {
    const title = await page.eval(`(() => { const c = [...document.querySelectorAll('.song-card')].find((e) => e.querySelector('.song-code-tag').textContent === '#${code}'); c.querySelector('.play-now').click(); return c.querySelector('.song-title').textContent; })()`);
    await page.wait_for(`${now_title} === ${JSON.stringify(title)}`);
  };
  await play('10001');
  // Ten minutes pass (the page's own clock), then the next song takes the stage
  await page.eval(`(() => { const now = Date.now.bind(Date); Date.now = () => now() + 600000; })()`);
  await play('10003');
  await play('10005');
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.picks.v1')).sung.length > 0`);
  await page.eval(`[...document.querySelectorAll('.chip')].find((c) => c.textContent === '🎤 Sung most here').click()`);
  await page.wait_for(`${badges}.length > 0`);
  assert.deepEqual(await page.eval(codes), ['#10001']);
  assert.deepEqual(await page.eval(badges), ['Sung once']);
}));

test('labels and duets: pick one label, list duets, hide a label in Settings (gone from songbook and search)', () => with_page({}, async (page) => {
  const count = `parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10)`;
  await page.wait_for(`${count} > 5000`);
  const all = await page.eval(count);
  const pick = (value) => page.eval(`(() => { const s = document.getElementById('label_filter'); s.value = ${JSON.stringify(value)}; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await pick('Smallroom Karaoke');
  await page.wait_for(`${count} > 100 && ${count} < 400`);
  await pick('');
  await page.wait_for(`${count} === ${all}`);
  await page.eval(`[...document.querySelectorAll('.chip')].find((c) => c.textContent === 'Duets').click()`);
  await page.wait_for(`${count} > 100 && ${count} < 1000`);
  await page.eval(`[...document.querySelectorAll('.chip')].find((c) => c.textContent === 'All').click()`);
  // Search by label name
  await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = 'smallroom'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`${count} >= 200`);
  // Hide it in Settings
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.querySelector('.label-toggle')`);
  await page.eval(`[...document.querySelectorAll('.label-toggle')].find((b) => b.textContent.includes('Smallroom Karaoke')).click()`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.settings.v1')).hidden_channels.includes('Smallroom Karaoke')`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Songbook').click()`);
  await page.wait_for(`${count} < 200`);
  assert.equal(await page.eval(`[...document.querySelectorAll('#label_filter option')].some((o) => o.value === 'Smallroom Karaoke')`), false, 'not offered either');
  // Unofficial uploads: marked, and one switch leaves them all out
  await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = 'ไอติม'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`[...document.querySelectorAll('.song-card')].some((c) => c.textContent.includes('KIA Midi') && c.querySelector('.unofficial-badge'))`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.getElementById('unofficial_toggle')`);
  await page.eval(`document.getElementById('unofficial_toggle').click()`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.settings.v1')).hide_unofficial === true`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Songbook').click()`);
  await page.wait_for(`!!document.querySelector('.song-card') || !!document.querySelector('.missing-song')`);
  assert.equal(await page.eval(`document.querySelectorAll('.unofficial-badge').length`), 0, 'unofficial uploads left out');
}));

test('search with nothing close: offers a YouTube search for the words and the Add URL tab', () => with_page({}, async (page) => {
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  assert.equal(await page.eval(`!!document.querySelector('.missing-song')`), false, 'not without a search');
  await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = 'qxzvqxzv'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`!!document.querySelector('.missing-song a')`);
  assert.equal(await page.eval(`document.querySelector('.missing-song a').href`), 'https://www.youtube.com/results?search_query=qxzvqxzv+karaoke');
  await page.eval(`[...document.querySelectorAll('.missing-song button')].find((b) => b.textContent === 'Add URL').click()`);
  await page.wait_for(`!!document.getElementById('custom_url')`);
}));

test('song requests: a singer sends a link, the owner approves it on /approve, the booth finds it after a reload', () => with_page({}, async (page) => {
  const admin = (method, body, key = process.env.KTV_ADMIN_KEY) => fetch(new URL('/api/admin/requests', app_url), {
    method, headers: { authorization: `Bearer ${key}`, 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  assert.equal((await admin('GET', null, 'not-the-key')).status, 401, 'the queue is the owner\'s only');
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  const search = (text) => page.eval(`(() => { const i = document.getElementById('song_search'); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const ask = (link) => page.eval(`(() => { const i = document.getElementById('song_request_link'); i.value = ${JSON.stringify(link)}; i.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('.song-request button[type=submit]').click(); })()`);
  const note = `document.querySelector('.song-request-note')?.textContent ?? ''`;
  await search('qxzvqxzv');
  await page.wait_for(`!!document.getElementById('song_request_link')`);
  // A song the songbook has: it says where, nothing is sent
  await ask('https://youtu.be/vK87M5uE9mg');
  await page.wait_for(`(${note}).startsWith('Already in the songbook: #79005')`);
  await ask('not a link');
  await page.wait_for(`(${note}) === 'That is not a YouTube video link.'`);
  // Prod: no owner key here, and no test links in the real queue
  if (!process.env.KTV_ADMIN_KEY) return;
  const video = 'dQw4w9WgXcQ';
  await admin('POST', { action: 'remove', id: video });
  await admin('POST', { action: 'reject', id: video });
  // A run that stopped half-way may have left it approved: load the songbook again without it
  await page.goto();
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await search('qxzvqxzv');
  await page.wait_for(`!!document.getElementById('song_request_link')`);
  await ask(`https://www.youtube.com/watch?v=${video}`);
  await page.wait_for(`(${note}).startsWith('✓ Sent:')`, 20000);
  // The owner's page: the key from the link, kept in the browser, gone from the address bar
  await page.send('Page.navigate', { url: new URL(`/approve#key=${process.env.KTV_ADMIN_KEY}`, app_url).href });
  await page.wait_for(`!!document.querySelector('.request[data-id="${video}"]')`, 15000);
  assert.equal(await page.eval(`location.hash`), '');
  await page.eval(`(() => { const li = document.querySelector('.request[data-id="${video}"]'); li.querySelector('input[name^=title]').value = 'เพลงขอทดสอบ';
    li.querySelector('input[name^=artist]').value = 'วงทดสอบ'; li.querySelector('.approve').click(); })()`);
  await page.wait_for(`document.getElementById('status').textContent.startsWith('Approved: เพลงขอทดสอบ #')`, 10000);
  const code = await page.eval(`document.getElementById('status').textContent.match(/#(\\d+)/)[1]`);
  assert.ok(Number(code) >= 85001 && Number(code) <= 89999, code);
  await page.wait_for(`!!document.querySelector('.approved li[data-id="${video}"]')`);
  // The booth, after a reload: in the songbook with its code, marked unofficial
  await page.goto();
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await search('เพลงขอทดสอบ');
  const card = `[...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-title').textContent === 'เพลงขอทดสอบ')`;
  await page.wait_for(`!!${card}`, 10000);
  assert.equal(await page.eval(`${card}.querySelector('.song-code-tag').textContent`), `#${code}`);
  assert.equal(await page.eval(`!!${card}.querySelector('.unofficial-badge')`), true);
  await search('qxzvqxzv');
  await page.wait_for(`!!document.getElementById('song_request_link')`);
  await ask(`https://youtu.be/${video}`);
  await page.wait_for(`(${note}).startsWith('Already in the songbook: #${code}')`);
  assert.equal((await admin('POST', { action: 'remove', id: video })).status, 200);
}));

/** Seed a device-saved guide timing for the current song (optionally turning it into an Add URL song). */
const seed_saved_timing = (custom) => `(() => {
  const settings = JSON.parse(localStorage.getItem('ktv.settings.v1'));
  settings.show_timing_tools = true;
  localStorage.setItem('ktv.settings.v1', JSON.stringify(settings));
  const s = JSON.parse(localStorage.getItem('ktv.session.v1'));
  const guide = Object.assign({}, s.current.song.guide, { offset_secs: 1.5 });
  if (${custom}) {
    const song = Object.assign({}, s.current.song, { id: 'custom_e2e', code: '90001', title: 'E2E Song', youtube_id: 'AAAAAAAAAAA' });
    s.current.song = song;
    s.custom_songs = [song];
  }
  localStorage.setItem('ktv.session.v1', JSON.stringify(s));
  localStorage.setItem('ktv.guides.v1', JSON.stringify({ [s.current.song.id]: guide }));
})()`;

for (const [kind, custom, notice, status] of [
  ['built-in song', false, 'Back to the catalog timing', 'from catalog'],
  ['Add URL song', true, 'Guide removed: this song has no catalog guide', 'no guide yet'],
]) {
  test(`Revert says what it does: ${kind}`, () => with_page({}, async (page) => {
    await page.wait_for(`localStorage.getItem('ktv.session.v1') && localStorage.getItem('ktv.settings.v1')`);
    await page.eval(seed_saved_timing(custom));
    await page.reload();
    await page.wait_for(`document.querySelector('.timing-status')?.textContent === 'saved on this device'`);
    const share = await page.eval(`[...document.querySelectorAll('.guide-timing-panel a')].find((a) => a.textContent === 'Share on GitHub')?.href`);
    assert.match(share, /^https:\/\/github\.com\/ozoneRatchapon\/ktv-rs\/issues\/new\?template=guide_timing\.yml&/);
    await page.eval(`[...document.querySelectorAll('.guide-timing-panel button')].find((b) => b.textContent === 'Revert').click()`);
    await page.wait_for(`document.querySelector('.timing-notice')?.textContent === ${JSON.stringify(notice)}`);
    assert.equal(await page.eval(`document.querySelector('.timing-status').textContent`), status);
    await page.wait_for(`localStorage.getItem('ktv.guides.v1') === '{}'`);
  }));
}

for (const width of [1280, 900, 600, 375]) {
  test(`every player control is reachable at ${width}px`, () => with_page({ width, fake_mic: true }, async (page) => {
    await sleep(300);
    const clipped = await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')]
      .filter((b) => { const r = b.getBoundingClientRect(); return r.width === 0 || r.left < 0 || r.right > innerWidth; })
      .map((b) => b.textContent)`);
    assert.deepEqual(clipped, []);
    // With the mic on, the readout, note lane and Tuning score all stay inside the player card (it clips)
    await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
    await page.wait_for(`!!document.querySelector('.pitch-meter .tuning-score')`);
    const outside = await page.eval(`(() => {
      const card = document.querySelector('.player-container').getBoundingClientRect();
      // Boxes, not wrappers: a solo voice row is display: contents (no box of its own)
      return [...document.querySelectorAll('.pitch-meter > *, .pitch-meter .voice-row > *')]
        .filter((e) => getComputedStyle(e).display !== 'contents')
        .filter((e) => { const r = e.getBoundingClientRect(); return r.left < card.left || r.right > card.right; })
        .map((e) => e.className);
    })()`);
    assert.deepEqual(outside, [], 'mic meter fits the player');
    assert.ok(await page.eval(`document.querySelector('.player-main-controls-row button') !== null`), 'controls rendered');
    assert.ok(await page.eval(`document.querySelector('.song-titles').getBoundingClientRect().width >= 100`), 'title not squeezed');
    assert.ok(await page.eval(`document.documentElement.scrollWidth <= innerWidth`), 'no sideways page scroll');
  }));
}

/** Click a song card's button (Play / Insert / Queue) by keypad code; returns the song title. */
const card_action = (code, button) => `(() => {
  const card = [...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-code-tag')?.textContent === '#${code}');
  card.querySelector('.card-btn.${button}').click();
  return card.querySelector('.song-title').textContent;
})()`;
const now_title = `document.querySelector('.now-title')?.textContent`;
const queue_titles = `(async () => {
  [...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click();
  await new Promise((r) => setTimeout(r, 200));
  const titles = [...document.querySelectorAll('.item-title')].map((e) => e.textContent);
  [...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Songbook').click();
  await new Promise((r) => setTimeout(r, 200));
  return titles;
})()`;

test('queue: Queue appends, Insert goes first, Play replaces, Next Song advances, all survive reload', () => with_page({}, async (page) => {
  const start = await page.eval(queue_titles);
  assert.equal(start.length, 3, 'demo queue');
  const queued = await page.eval(card_action('10001', 'queue-add'));
  const inserted = await page.eval(card_action('10005', 'queue-next'));
  await sleep(200);
  assert.deepEqual(await page.eval(queue_titles), [inserted, ...start, queued]);
  const played = await page.eval(card_action('10008', 'play-now'));
  await page.wait_for(`${now_title} === ${JSON.stringify(played)}`);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`${now_title} === ${JSON.stringify(inserted)}`);
  assert.deepEqual(await page.eval(queue_titles), [...start, queued]);
  await page.reload();
  // The app shell mounts before the player renders its song: wait for it rather than read once
  await page.wait_for(`${now_title} === ${JSON.stringify(inserted)}`);
  assert.deepEqual(await page.eval(queue_titles), [...start, queued]);
}));

test('the same song twice in a row gets a fresh player (the finished one is not reused)', () => with_page({}, async (page) => {
  const played = await page.eval(card_action('10008', 'play-now'));
  await page.wait_for(`${now_title} === ${JSON.stringify(played)}`);
  await page.eval(card_action('10008', 'queue-next'));
  await page.eval(`document.getElementById('ktv-youtube-player').dataset.first = '1'`);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`document.getElementById('ktv-youtube-player') && !document.getElementById('ktv-youtube-player').dataset.first`);
  assert.equal(await page.eval(now_title), played);
}));

test('first visit, autoplay blocked: the clock waits, Play shows, Space starts the song', async () => {
  const real = await launch({ real_autoplay: true });
  const page = await real.new_page({});
  try {
    await page.goto();
    const time = `document.querySelector('.current-time')?.textContent`;
    const start = await page.eval(time);
    const button = `[...document.querySelectorAll('.player-main-controls-row button')].find((b) => /Playback/.test(b.title))?.textContent`;
    await page.wait_for(`${button} === 'Play'`); // the full wait: YouTube's frame can be slow on CI
    assert.equal(await page.eval(time), start, 'time did not run while the video was not playing');
    assert.equal(await page.eval(`window.KtvSync.debug().karaoke_state`), -1, 'YouTube: unstarted');
    await page.eval(`document.activeElement?.blur()`);
    await page.key(' '); // a trusted key press is the user gesture autoplay needs
    await page.wait_for(`${button} === 'Pause'`);
    // YouTube may refuse to play for a datacenter IP (CI); either way the time moves only while it plays
    const state = `window.KtvSync.debug().karaoke_state`;
    await page.wait_for(`${state} === 1 || ${button} === 'Play'`, 10000);
    if (await page.eval(`${state} === 1`)) {
      await page.wait_for(`${time} !== ${JSON.stringify(start)}`);
    } else {
      assert.equal(await page.eval(time), start, 'YouTube did not start the video: the time still waits');
    }
    assert.deepEqual(page.errors, [], 'console errors');
  } finally {
    await page.close();
    await real.close();
  }
});

test('auto next: when the karaoke video plays to its end, the next song in the queue goes on stage (exactly one)', (t) => with_page({}, async (page) => {
  // The karaoke player reports its length once, when it loads: listen from the start
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `addEventListener('message', (e) => {
    try { const d = JSON.parse(e.data); if (e.source === document.getElementById('ktv-youtube-player')?.contentWindow && d.info?.duration) window.__duration = d.info.duration; } catch {}
  });` });
  await page.reload();
  // Needs real YouTube playback: CI runners often get none, and then this is skipped, not failed
  const playing = `window.KtvSync?.debug().karaoke_state === 1 && window.__duration > 0`;
  try {
    await page.wait_for(playing, 20000);
  } catch {
    t.skip('no YouTube playback on this machine');
    return;
  }
  const first = await page.eval(now_title);
  const next = await page.eval(`(async () => {
    [...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click();
    await new Promise((r) => setTimeout(r, 200));
    return document.querySelector('.item-title')?.textContent;
  })()`);
  assert.ok(next, 'a song is waiting in the queue');
  const duration = await page.eval(`window.__duration`);
  // Near the end of the video, straight on the player (as its own scrubber would)
  await page.eval(`document.getElementById('ktv-youtube-player').contentWindow.postMessage(JSON.stringify({ event: 'command', func: 'seekTo', args: [${duration} - 12, true] }), '*')`);
  await page.wait_for(`${now_title} !== ${JSON.stringify(first)}`, 30000);
  assert.equal(await page.eval(now_title), next, 'the next queued song, not one after it');
  await sleep(3000);
  assert.equal(await page.eval(now_title), next, 'stays on it: one ending is one next song');
}));

test('volume: the slider and ↑ / ↓ set both players\' volume, which is saved and kept for the next song', () => with_page({}, async (page) => {
  const core = `window.KtvSync.debug().volume`;
  const slider = `document.getElementById('volume')`;
  await page.wait_for(`typeof window.KtvSync?.debug === 'function' && ${core} === 85`);
  assert.equal(await page.eval(`${slider}.value`), '85', 'default 85');
  // Drag the slider (a range input reports each value as it moves)
  await page.eval(`(() => { const s = ${slider}; s.value = '40'; s.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`${core} === 40`);
  assert.equal(await page.eval(`document.querySelector('.volume-value').textContent`), '40');
  // Keys work with the page focused, not while the slider (or a field) has focus
  await page.eval(`document.activeElement.blur()`);
  await page.key('ArrowUp');
  await page.wait_for(`${core} === 45 && ${slider}.value === '45'`);
  await page.key('ArrowDown');
  await page.key('ArrowDown');
  await page.wait_for(`${core} === 35`);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await sleep(500);
  assert.equal(await page.eval(core), 35, 'kept for the next song');
  await page.reload();
  await page.wait_for(`typeof window.KtvSync?.debug === 'function' && ${core} === 35 && ${slider}.value === '35'`);
}));

test('empty queue: Next Song hands over to Auto-DJ with a different song', () => with_page({}, async (page) => {
  const finished = await page.eval(now_title);
  await page.eval(`(async () => {
    [...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click();
    await new Promise((r) => setTimeout(r, 200));
    [...document.querySelectorAll('button')].find((b) => b.textContent === 'Clear Queue').click();
  })()`);
  await page.wait_for(`document.querySelectorAll('.item-title').length === 0`);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`document.querySelector('.auto-dj-toast')?.textContent.includes('Auto-DJ')`);
  const next = await page.eval(now_title);
  assert.ok(next && next !== finished, `Auto-DJ picked ${next} after ${finished}`);
}));

test('mic: room check, noise gate, held notes give a Tuning score, a phrase score and a note lane, the finished song shows a result card, named for the party leaderboard, and joins Recent scores', () => with_page({ fake_mic: true }, async (page) => {
  const sung = await page.eval(now_title);
  await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
  await page.wait_for(`!!window.__mic_gain`);
  // Noisy room during the check: sawtooth RMS = gain / sqrt(3), so 0.03 -> ~0.017 RMS -> gate ~0.035
  await page.eval(`window.__mic_gain.gain.value = 0.03`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent === 'Room check…'`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent !== 'Room check…'`, 5000);
  // ~0.023 RMS: above the detector's fixed 0.01 floor, below twice the room -> ignored
  await page.eval(`window.__mic_gain.gain.value = 0.04`);
  await sleep(400);
  assert.equal(await page.eval(`document.querySelector('.pitch-note').textContent`), '—', 'room-level sound is gated');
  await page.eval(`window.__mic_gain.gain.value = 0.3`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent === 'A3'`);
  // Four in-tune held notes (A3, B3, C4, D4), ~0.5 s each
  for (const hz of [220, 246.94, 261.63, 293.66]) {
    await page.eval(`window.__mic.frequency.value = ${hz}`);
    await sleep(500);
  }
  await page.wait_for(`/^\\d+$/.test(document.querySelector('.tuning-score .tuning-value')?.textContent ?? '')`);
  // A breath ends the phrase: it gets its own score, and the held notes sit in the lane on grid lines
  await page.eval(`window.__mic_gain.gain.value = 0`);
  await page.wait_for(`/^\\d+$/.test(document.querySelector('.note-lane-phrase .tuning-value')?.textContent ?? '')`, 3000);
  const lane = await page.eval(`JSON.stringify({
    phrase: Number(document.querySelector('.note-lane-phrase .tuning-value').textContent),
    notes: document.querySelectorAll('.note-lane-plot .lane-note').length,
    good: document.querySelectorAll('.note-lane-plot .lane-note.good').length,
  })`);
  const { phrase, notes, good } = JSON.parse(lane);
  assert.ok(phrase >= 90, `in-tune phrase scores high, got ${phrase}`);
  assert.ok(notes >= 4 && good === notes, `held notes drawn in tune: ${good}/${notes}`);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`!!document.querySelector('.score-card')`);
  const card = await page.eval(`JSON.stringify({
    value: document.querySelector('.score-card-value').textContent,
    song: document.querySelector('.score-card-song').textContent,
  })`);
  const { value, song } = JSON.parse(card);
  assert.ok(Number(value) >= 90, `sawtooth in tune scores high, got ${value}`);
  assert.ok(song.startsWith(sung), `card names the finished song: ${song}`);
  // Name the take for the party leaderboard (typing in the field does not type into the song search)
  await page.eval(`document.getElementById('singer_name').focus()`);
  for (const c of '  Pim ') await page.key(c);
  await page.key('Enter');
  await page.wait_for(`document.querySelector('.score-card-singer strong')?.textContent === 'Pim'`);
  assert.equal(await page.eval(search_value), '');
  await page.reload();
  const board = await page.eval(`(async () => {
    [...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click();
    await new Promise((r) => setTimeout(r, 200));
    return JSON.stringify({
      leaders: [...document.querySelectorAll('.leaderboard .score-row-song strong')].map((e) => e.textContent),
      recent: [...document.querySelectorAll('.score-history > .score-row .score-row-song')].map((e) => e.textContent),
    });
  })()`);
  assert.deepEqual(JSON.parse(board), { leaders: ['Pim'], recent: [`${sung} · Pim`] }, 'history and name survive reload');
}));

test('duet: two mics on one stereo receiver each get a pitch, lane and Tuning score, and each take gets its own result card and name', () => with_page({ fake_mic: 'stereo' }, async (page) => {
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Settings')).click()`);
  await page.wait_for(`!!document.getElementById('duet_toggle')`);
  await page.click('#duet_toggle');
  await page.wait_for(`document.getElementById('duet_toggle').textContent === 'ON'`);
  await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
  await page.wait_for(`!!window.__mic2_gain`);
  await page.wait_for(`document.querySelectorAll('.voice-row.duet').length === 2`);
  await page.wait_for(`[...document.querySelectorAll('.pitch-note')].every((n) => n.textContent !== 'Room check…')`, 6000);
  // Left sings A3 then B3, right sings C4 then D4, both in tune
  await page.eval(`window.__mic_gain.gain.value = 0.3; window.__mic2_gain.gain.value = 0.3`);
  await page.wait_for(`JSON.stringify([...document.querySelectorAll('.pitch-note')].map((n) => n.textContent)) === '["A3","C4"]'`);
  for (const [left, right] of [[246.94, 293.66], [220, 261.63], [246.94, 293.66], [220, 261.63]]) {
    await sleep(500);
    await page.eval(`window.__mic.frequency.value = ${left}; window.__mic2.frequency.value = ${right}`);
  }
  await page.wait_for(`[...document.querySelectorAll('.voice-row.duet .tuning-score .tuning-value')].every((v) => /^\\d+$/.test(v.textContent))`, 6000);
  assert.equal(await page.eval(`document.querySelectorAll('.voice-row.duet .tuning-score').length`), 2);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`document.querySelectorAll('.score-card').length === 2`);
  const parts = await page.eval(`JSON.stringify([...document.querySelectorAll('.score-card-part')].map((e) => e.textContent))`);
  assert.deepEqual(JSON.parse(parts), ['Duet · singer 1 (left mic)', 'Duet · singer 2 (right mic)']);
  // Each card names its own singer
  for (const [id, name] of [['singer_name', 'Pim'], ['singer_name_2', 'Ton']]) {
    await page.eval(`document.getElementById('${id}').focus()`);
    for (const c of name) await page.key(c);
    await page.key('Enter');
  }
  await page.wait_for(`JSON.stringify([...document.querySelectorAll('.score-card-singer strong')].map((e) => e.textContent)) === '["Pim","Ton"]'`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`document.querySelectorAll('.leaderboard .score-row-song strong').length === 2`);
}));

test('melody score: with a melody saved on this device, the lane draws the tune in the singer\'s octave, the right note in another octave scores high, a wrong note pulls it down, and the result card shows it', () => with_page({ fake_mic: true }, async (page) => {
  const melody_value = `document.querySelector('.melody-score .tuning-value')?.textContent ?? ''`;
  await page.wait_for(`!!localStorage.getItem('ktv.session.v1')`);
  assert.equal(await page.eval(`!!document.querySelector('.melody-score')`), false, 'no melody data, no melody score');
  // The tune: A3 through the whole song, as 10 s notes (a note is at most 30 s; no melody ships, plan 002 item 7)
  await page.eval(`(() => {
    const id = JSON.parse(localStorage.getItem('ktv.session.v1')).current.song.id;
    const notes = Array.from({ length: 90 }, (_, i) => [i * 10, i * 10 + 10, 57]);
    localStorage.setItem('ktv.melodies.v1', JSON.stringify({ [id]: notes }));
  })()`);
  await page.reload();
  // The melody score skips frames while the video clock stands still, and CI runners often get no YouTube playback:
  // a running clock for the scorer, so this checks scoring, not YouTube
  await page.wait_for(`typeof window.KtvSync?.time === 'function'`);
  await page.eval(`(() => { const t0 = performance.now(); window.KtvSync.time = () => 30 + (performance.now() - t0) / 1000; })()`);
  await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
  await page.wait_for(`!!window.__mic_gain`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent !== 'Room check…'`, 6000);
  await page.wait_for(`!!document.querySelector('.melody-score')`);
  // A4: the right note an octave up
  await page.eval(`window.__mic.frequency.value = 440; window.__mic_gain.gain.value = 0.3`);
  // The room check's silent second counts as missed tune, so the score climbs while the right note is held
  await page.wait_for(`Number(${melody_value}) >= 90`, 12000);
  const right = Number(await page.eval(melody_value));
  // A held note is drawn once it ends: take a breath
  await page.eval(`window.__mic_gain.gain.value = 0`);
  await page.wait_for(`!!document.querySelector('.note-lane-plot .lane-note')`, 3000);
  await page.eval(`window.__mic_gain.gain.value = 0.3`);
  const lane = JSON.parse(await page.eval(`JSON.stringify({
    targets: document.querySelectorAll('.note-lane-plot .lane-target').length,
    now: !!document.querySelector('.note-lane-plot .lane-now'),
    target_y: document.querySelector('.note-lane-plot .lane-target')?.getAttribute('y'),
    bar_y: document.querySelector('.note-lane-plot .lane-note')?.getAttribute('y'),
  })`));
  assert.ok(lane.targets >= 1 && lane.now, `tune drawn with a now marker: ${JSON.stringify(lane)}`);
  // Target (height 0.9 row) and sung bar (0.6 row) centred on the same row: the tune moved to the singer's octave
  assert.ok(Math.abs(Number(lane.target_y) - Number(lane.bar_y)) < 10, `same row: ${JSON.stringify(lane)}`);
  // B4: a whole tone off
  await page.eval(`window.__mic.frequency.value = 493.88`);
  await page.wait_for(`Number(${melody_value}) < ${right} - 20`, 10000);
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`!!document.querySelector('.score-card-melody')`);
  assert.match(await page.eval(`document.querySelector('.score-card-melody').textContent`), /^Melody \d+ · right notes, any octave$/);
}));

test('phone remote: the Keypad QR opens /remote, a phone sees the stage, queues by code or a saved medley, playback buttons only when the host allows, a new link sends old phones away', () => with_page({}, async (booth) => {
  const status = `document.querySelector('.phone-remote [role=status]')?.textContent ?? ''`;
  await booth.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Keypad')).click()`);
  await booth.wait_for(`!!document.querySelector('.phone-remote .toggle-btn')`);
  assert.match(await booth.eval(status), /^Off/, 'off until the host turns it on');
  await booth.click('.phone-remote .toggle-btn');
  await booth.wait_for(`${status}.startsWith('Online')`);
  const url = await booth.eval(`document.querySelector('.phone-remote-qr-link').href`);
  assert.match(url, /\/remote#r=[A-Za-z0-9_-]{22}$/);
  const on_stage = await booth.eval(now_title);
  const phone = await browser.new_page({ width: 390, height: 844 });
  try {
    await phone.send('Page.navigate', { url });
    await phone.wait_for(`document.getElementById('now_title')?.textContent === ${JSON.stringify(on_stage)}`);
    await phone.wait_for(`document.getElementById('status').textContent === 'Connected to the booth'`);
    await booth.wait_for(`${status}.includes('1 phone connected')`);
    assert.equal(await phone.eval(`getComputedStyle(document.getElementById('controls')).display`), 'none', 'queue only by default');
    assert.ok(await phone.eval(`document.querySelectorAll('#next li').length > 0`), 'up next listed');
    // Queue by code: the booth adds it and answers the phone
    await phone.eval(`(() => { const c = document.getElementById('code'); c.value = '10001'; c.dispatchEvent(new Event('input')); document.getElementById('queue').click(); })()`);
    await phone.wait_for(`document.getElementById('reply').textContent.startsWith('Queued 10001')`);
    assert.equal(await phone.eval(`document.getElementById('reply').dataset.ok`), 'true');
    await booth.wait_for(`document.querySelector('.auto-dj-toast')?.textContent.includes('📱 Queued 10001')`);
    await phone.wait_for(`[...document.querySelectorAll('#next li')].some((li) => li.textContent.startsWith('10001') && li.textContent.includes('📱 Phone'))`);
    // No song in mind: one tap lists the booth's top hits, a second tap closes them, typing replaces them
    const listed = `document.querySelectorAll('#results button').length`;
    await phone.eval(`document.getElementById('hits').click()`);
    await phone.wait_for(`${listed} === 100`);
    assert.match(await phone.eval(`document.querySelector('#results .artist').textContent`), /^No\. 1 · /);
    await phone.eval(`document.getElementById('hits').click()`);
    assert.equal(await phone.eval(listed), 0);
    await phone.eval(`document.getElementById('hits').click()`);
    await phone.wait_for(`${listed} === 100`);
    await phone.eval(`(() => { const i = document.getElementById('song_search'); i.value = 'รักไม่ไหวแล้ว'; i.dispatchEvent(new Event('input')); })()`);
    await phone.wait_for(`${listed} > 0 && ${listed} < 100 && document.getElementById('hits').getAttribute('aria-expanded') === 'false'`);
    await phone.eval(`document.getElementById('hits').click()`);
    await phone.wait_for(`${listed} === 100`);
    const hit = await phone.eval(`(() => { const b = document.querySelector('#results button'); const code = b.querySelector('.code').textContent; b.click(); return code; })()`);
    assert.deepEqual([await phone.eval(`document.getElementById('code').value`), await phone.eval(listed)], [hit, 0]);
    assert.equal(await phone.eval(`document.getElementById('queue').disabled`), false, 'ready to add (not sent: a phone may send only a few commands in a row)');
    // A code the booth does not have is refused with a reason
    await phone.eval(`(() => { const c = document.getElementById('code'); c.value = '00000'; c.dispatchEvent(new Event('input')); document.getElementById('queue').click(); })()`);
    await phone.wait_for(`document.getElementById('reply').textContent === 'No song with code 00000'`);
    // A medley saved at the booth is listed on the phone, and one tap queues all its parts
    const tab = (name) => booth.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('${name}')).click()`);
    const set_input = (id, value) => booth.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    const add = `[...document.querySelectorAll('.medley-add button')].find((b) => b.textContent === 'Add').click()`;
    assert.equal(await phone.eval(`document.getElementById('medleys_section').hidden`), true, 'no saved medleys, no list');
    await tab('Queue');
    await booth.wait_for(`!!document.getElementById('medley_code')`);
    for (const code of ['10001', '10005']) {
      await set_input('medley_code', code);
      await booth.eval(add);
    }
    await set_input('medley_title', 'Mix');
    await booth.wait_for(`document.querySelectorAll('.medley-part').length === 2`);
    await booth.eval(`[...document.querySelectorAll('.medley-actions button')].find((b) => b.textContent === 'Save').click()`);
    await phone.wait_for(`document.querySelector('#medleys li')?.textContent === 'Mix · 2 partsQueue'`);
    await phone.click('#medleys button');
    await phone.wait_for(`document.getElementById('reply').textContent === 'Queued Mix (2 parts)'`);
    await booth.wait_for(`[...document.querySelectorAll('.queue-item-card .medley-badge')].map((b) => b.textContent).join('|') === 'Medley 1/2 · Mix|Medley 2/2 · Mix'`);
    await booth.wait_for(`document.querySelector('.auto-dj-toast')?.textContent.includes('📱 Queued Mix')`);
    await tab('Keypad');
    await booth.wait_for(`!!document.getElementById('remote_allow_playback')`);
    // The host allows playback: Skip on the phone moves the booth on
    await booth.click('#remote_allow_playback');
    await phone.wait_for(`getComputedStyle(document.getElementById('controls')).display === 'grid'`);
    // Volume from the phone: +10 on the booth, and the phone shows it
    const booth_volume = Number(await booth.eval(`document.getElementById('volume').value`));
    await phone.click('#controls button[data-cmd=volume_up]');
    await booth.wait_for(`document.getElementById('volume').value === '${Math.min(100, booth_volume + 10)}'`);
    await phone.wait_for(`document.getElementById('volume').textContent === 'Vol ${Math.min(100, booth_volume + 10)}'`);
    await phone.click('#controls button[data-cmd=skip]');
    await booth.wait_for(`${now_title} !== ${JSON.stringify(on_stage)}`);
    const next_up = await booth.eval(now_title);
    await phone.wait_for(`document.getElementById('now_title').textContent === ${JSON.stringify(next_up)}`);
    // New link (two taps): the old phone is told to scan again, and the QR changes
    await booth.click('.phone-remote-options .action-btn');
    await booth.click('.phone-remote-options .action-btn');
    await phone.wait_for(`document.getElementById('status').textContent.startsWith('The booth made a new code')`);
    await booth.wait_for(`document.querySelector('.phone-remote-qr-link').href !== ${JSON.stringify(url)}`);
    await booth.wait_for(`${status}.startsWith('Online')`);
    assert.deepEqual(await phone.eval('window.__csp'), [], 'phone CSP violations');
    assert.deepEqual(phone.errors, [], 'phone console errors');
  } finally {
    await phone.close();
  }
}));

test('singers in the queue: two phones with names take fair turns, each changes only its own songs, the TV shows who sings', () => with_page({}, async (booth) => {
  const status = `document.querySelector('.phone-remote [role=status]')?.textContent ?? ''`;
  const tab = (name) => booth.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('${name}')).click()`);
  await tab('Queue');
  await booth.wait_for(`!!document.getElementById('fair_turns')`);
  await booth.click('.clear-all-btn');
  await booth.click('#fair_turns');
  await booth.wait_for(`document.getElementById('fair_turns').textContent === 'Fair turns: On'`);
  await tab('Keypad');
  await booth.wait_for(`!!document.querySelector('.phone-remote .toggle-btn')`);
  await booth.click('.phone-remote .toggle-btn');
  await booth.wait_for(`${status}.startsWith('Online')`);
  const url = await booth.eval(`document.querySelector('.phone-remote-qr-link').href`);
  const phones = [await browser.new_page({ width: 390, height: 844 }), await browser.new_page({ width: 390, height: 844 })];
  const [nan, boy] = phones;
  const type = (phone, id, value) => phone.eval(`(() => { const i = document.getElementById('${id}'); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input')); })()`);
  const ask = async (phone, code) => {
    await type(phone, 'code', code);
    await phone.click('#queue');
    await phone.wait_for(`document.getElementById('reply').textContent.includes('${code}')`);
  };
  const places = `[...document.querySelectorAll('#mine .place')].map((p) => p.textContent).join('|')`;
  try {
    // Both pages share one browser profile, so each phone gets its own memory before it loads
    for (const [i, phone] of phones.entries()) {
      // Both screens on: Chrome may call one of two tabs hidden, and a hidden phone page drops its connection
      await phone.send('Emulation.setFocusEmulationEnabled', { enabled: true });
      await phone.send('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { const kept = {}; const own = { getItem: (k) => kept[k] ?? null, setItem: (k, v) => { kept[k] = v; } }; Object.defineProperty(window, 'localStorage', { value: own }); window.__phone = ${i}; })()` });
      await phone.send('Page.navigate', { url });
      await phone.wait_for(`document.getElementById('status').textContent === 'Connected to the booth'`);
    }
    await type(nan, 'singer', 'แนน');
    await type(boy, 'singer', 'Boy');
    await ask(nan, '10001');
    await ask(nan, '10005');
    await ask(boy, '10025');
    // Boy's first song goes before Nan's second
    await nan.wait_for(`${places} === 'You are next|2 songs before yours'`);
    await boy.wait_for(`${places} === '1 song before yours'`);
    await tab('Queue');
    const cards = `[...document.querySelectorAll('.queue-item-card')].map((c) => c.querySelector('.item-code').textContent.slice(1, 6) + c.querySelector('.singer-tag').textContent).join('|')`;
    await booth.wait_for(`${cards} === '10001🎤 แนน|10025🎤 Boy|10005🎤 แนน'`);
    assert.equal(await boy.eval(`document.querySelectorAll('#mine li').length`), 1, 'only his own song is listed');
    // Change keeps the place
    await nan.click('#mine li:nth-child(2) button');
    await nan.wait_for(`document.getElementById('queue').textContent === 'Sing this instead'`);
    await type(nan, 'code', '10026');
    await nan.click('#queue');
    await nan.wait_for(`document.getElementById('reply').textContent.startsWith('Changed to 10026')`);
    await booth.wait_for(`${cards} === '10001🎤 แนน|10025🎤 Boy|10026🎤 แนน'`);
    // Remove
    await boy.eval(`[...document.querySelectorAll('#mine button')].find((b) => b.textContent === 'Remove').click()`);
    await boy.wait_for(`document.getElementById('mine_section').hidden`);
    await booth.wait_for(`${cards} === '10001🎤 แนน|10026🎤 แนน'`);
    // The host puts a name on a song
    await booth.click('.queue-item-card:last-child .singer-tag');
    await booth.wait_for(`!!document.querySelector('.singer-edit input')`);
    await booth.eval(`(() => { const i = document.querySelector('.singer-edit input'); i.value = 'Mint'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await booth.eval(`[...document.querySelectorAll('.singer-edit button')].find((b) => b.textContent === 'Save').click()`);
    await booth.wait_for(`${cards} === '10001🎤 แนน|10026🎤 Mint'`);
    // On stage: the player and the phone say so
    await booth.eval(`document.querySelector('.now-actions .skip-btn').click()`);
    await booth.wait_for(`document.querySelector('.now-singer')?.textContent === '🎤 แนน'`);
    await nan.wait_for(`${places} === '🎤 You are on now|You are next'`);
    // Favourites stay on the phone; one tap fills the code
    await type(nan, 'song_search', 'คุกเข่า');
    await nan.wait_for(`!!document.querySelector('#results button')`);
    await nan.click('#results button');
    await nan.click('#star');
    await nan.wait_for(`document.querySelectorAll('#favourites li').length === 1`);
    await type(nan, 'code', '');
    await nan.click('#favourites button.title');
    assert.equal(await nan.eval(`document.getElementById('code').value`), await nan.eval(`document.querySelector('#favourites .code').textContent`));
    for (const phone of phones) {
      assert.deepEqual(await phone.eval('window.__csp'), [], 'phone CSP violations');
      assert.deepEqual(phone.errors, [], 'phone console errors');
    }
  } finally {
    for (const phone of phones) await phone.close();
  }
}));

test('break between songs: the next singer is shown and called up, the countdown can wait, then the song starts by itself', () => with_page({}, async (page) => {
  await page.eval(`(() => { const k = 'ktv.settings.v1', s = JSON.parse(localStorage.getItem(k)); s.show_timing_tools = true; s.mc_voice = 'thai'; localStorage.setItem(k, JSON.stringify(s)); })()`);
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: `window.__spoken = []; const thai = Object.defineProperties(Object.create(SpeechSynthesisVoice.prototype), { lang: { value: 'th-TH' }, localService: { value: true } }); speechSynthesis.getVoices = () => [thai]; window.SpeechSynthesisUtterance = class { constructor(t) { this.text = t; } }; speechSynthesis.speak = (u) => window.__spoken.push(u.text);` });
  await page.reload();
  const strip = `document.querySelector('.song-break')`;
  const count = `document.querySelector('.song-break-count')?.textContent`;
  const button = (text) => page.eval(`[...document.querySelectorAll('button')].find((b) => b.textContent === '${text}').click()`);
  const next = `document.querySelector('.queue-item-card .item-title')?.textContent`;
  await page.wait_for(`!!document.querySelector('.nav-btn')`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`document.getElementById('song_break')?.textContent === 'Break: 8 s'`);
  await page.click('.queue-item-card .singer-tag');
  await page.wait_for(`!!document.querySelector('.singer-edit input')`);
  await page.eval(`(() => { const i = document.querySelector('.singer-edit input'); i.value = 'แนน'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.eval(`[...document.querySelectorAll('.singer-edit button')].find((b) => b.textContent === 'Save').click()`);
  await page.wait_for(`document.querySelector('.queue-item-card .singer-tag').textContent === '🎤 แนน'`);
  const first = await page.eval(now_title);
  const second = await page.eval(next);
  await button('End Song');
  await page.wait_for(`!!${strip}`);
  assert.equal(await page.eval(now_title), first, 'the finished song stays until the break is over');
  assert.equal(await page.eval(`document.querySelector('.song-break-singer').textContent`), '🎤 แนน');
  assert.ok((await page.eval(`document.querySelector('.song-break-song').textContent`)).startsWith(second));
  // Under the video, never over it
  assert.ok(await page.eval(`${strip}.getBoundingClientRect().top >= document.getElementById('ktv-youtube-player').getBoundingClientRect().bottom - 1`), 'below the player');
  await page.wait_for(`window.__spoken.length === 1`);
  assert.ok((await page.eval(`window.__spoken[0]`)).includes('แนน'), 'the MC calls the next singer');
  // Space holds it
  await page.eval(`document.activeElement.blur()`);
  await page.key(' ');
  await page.wait_for(`${count} === '⏸'`);
  await sleep(9000);
  assert.equal(await page.eval(now_title), first, 'held for longer than the break');
  await button('Continue');
  await page.wait_for(`${now_title} === ${JSON.stringify(second)} && !${strip}`, 12000);
  await sleep(700);
  assert.equal(await page.eval(`window.__spoken.length`), 1, 'called up once, not again on stage');
  // Start now skips the rest of the countdown
  const third = await page.eval(next);
  // The player's own ending, told twice as YouTube does: one break
  await page.eval(`(() => {
    const source = document.getElementById('ktv-youtube-player').contentWindow;
    for (const state of [1, 0, 0]) dispatchEvent(new MessageEvent('message', { source, origin: 'https://www.youtube-nocookie.com', data: JSON.stringify({ event: 'onStateChange', info: state }) }));
  })()`);
  await page.wait_for(`!!${strip}`);
  await button('Start now');
  await page.wait_for(`${now_title} === ${JSON.stringify(third)} && !${strip}`, 2000);
  // Off: straight on
  await page.click('#song_break');
  await page.click('#song_break');
  await page.wait_for(`document.getElementById('song_break').textContent === 'Break: Off'`);
  const fourth = await page.eval(next);
  await button('End Song');
  await page.wait_for(`${now_title} === ${JSON.stringify(fourth)}`, 2000);
  assert.equal(await page.eval(`!!${strip}`), false);
}));

test('tonight: songs sung are listed by singer, kept over a reload, and drawn as a picture on this device', () => with_page({}, async (page) => {
  const queue_tab = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  const rows = `[...document.querySelectorAll('.night-row')].map((r) => r.querySelector('strong').textContent + ':' + r.querySelector('.night-songs').textContent).join('|')`;
  await page.eval(queue_tab);
  await page.wait_for(`!!document.querySelector('.night-panel')`);
  assert.equal(await page.eval(`!!document.getElementById('night_picture')`), false, 'nothing sung yet');
  await page.click('.queue-item-card .singer-tag');
  await page.wait_for(`!!document.querySelector('.singer-edit input')`);
  await page.eval(`(() => { const i = document.querySelector('.singer-edit input'); i.value = 'แนน'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.eval(`[...document.querySelectorAll('.singer-edit button')].find((b) => b.textContent === 'Save').click()`);
  await page.wait_for(`document.querySelector('.queue-item-card .singer-tag').textContent === '🎤 แนน'`);
  const title = await page.eval(`document.querySelector('.queue-item-card .item-title').textContent`);
  // Each song is sung for three minutes: the clock jumps, not the test
  const skip_after_3_min = `(() => { const now = Date.now; const at = now() + 180000; Date.now = () => at + now() - (at - 180000); document.querySelector('.now-actions .skip-btn').click(); })()`;
  await page.eval(skip_after_3_min);
  await page.wait_for(`document.querySelector('.now-singer')?.textContent === '🎤 แนน'`);
  await page.eval(skip_after_3_min);
  await page.wait_for(`${rows} === ${JSON.stringify('แนน:' + title)}`);
  assert.equal(await page.eval(`document.querySelector('.night-headline').textContent`), '2 songs · 1 singer · 3 min');
  await page.reload();
  await page.wait_for(`!!document.querySelector('.nav-btn')`);
  await page.eval(queue_tab);
  await page.wait_for(`${rows} === ${JSON.stringify('แนน:' + title)}`);
  await page.click('#night_picture');
  await page.wait_for(`document.querySelector('.night-picture img')?.naturalWidth === 1080`);
  assert.ok((await page.eval(`document.querySelector('.night-picture a').href.slice(0, 22)`)) === 'data:image/png;base64,');
  // Two taps to forget
  await page.click('#night_clear');
  await page.wait_for(`document.getElementById('night_clear').textContent === 'Tap again to start over'`);
  await page.click('#night_clear');
  await page.wait_for(`!document.getElementById('night_clear')`);
  assert.equal(await page.eval(`JSON.parse(localStorage.getItem('ktv.night.v1')).songs.length`), 0);
}));

test('cheers: taps on a phone show under the video, do not use up song requests, reach tonight, and the host can turn them off', () => with_page({}, async (booth) => {
  const status = `document.querySelector('.phone-remote [role=status]')?.textContent ?? ''`;
  const tab = (name) => booth.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('${name}')).click()`);
  const counts = `[...document.querySelectorAll('.cheer-count')].map((c) => c.textContent).join('|')`;
  assert.equal(await booth.eval(`!!document.querySelector('.cheer-strip')`), false, 'no strip without phones');
  await tab('Keypad');
  await booth.wait_for(`!!document.querySelector('.phone-remote .toggle-btn')`);
  await booth.click('.phone-remote .toggle-btn');
  await booth.wait_for(`${status}.startsWith('Online')`);
  await booth.wait_for(`!!document.querySelector('.cheer-hint')`);
  const height = await booth.eval(`document.getElementById('ktv-youtube-player').getBoundingClientRect().height`);
  const url = await booth.eval(`document.querySelector('.phone-remote-qr-link').href`);
  const phone = await browser.new_page({ width: 390, height: 844 });
  try {
    await phone.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await phone.send('Page.navigate', { url });
    await phone.wait_for(`document.getElementById('status')?.textContent === 'Connected to the booth' && !document.getElementById('cheers').hidden`);
    // Eight quick taps: more than a phone may ask for songs
    await phone.eval(`(() => { for (let i = 0; i < 7; i++) document.querySelector('[data-cheer=clap]').click(); document.querySelector('[data-cheer=fire]').click(); })()`);
    await booth.wait_for(`${counts} === '👏 7|🔥 1'`);
    assert.equal(await phone.eval(`document.querySelector('[data-cheer=clap]').textContent`), '👏7');
    assert.ok(await booth.eval(`document.querySelector('.cheer-strip').getBoundingClientRect().top >= document.getElementById('ktv-youtube-player').getBoundingClientRect().bottom - 1`), 'below the player');
    assert.equal(await booth.eval(`document.getElementById('ktv-youtube-player').getBoundingClientRect().height`), height, 'the video keeps its size');
    await phone.eval(`(() => { const c = document.getElementById('code'); c.value = '10001'; c.dispatchEvent(new Event('input')); document.getElementById('queue').click(); })()`);
    await phone.wait_for(`document.getElementById('reply').textContent.startsWith('Queued 10001')`);
    // The song was sung for three minutes (the clock jumps); its cheers are in the log, the next one starts at none
    await tab('Queue');
    await booth.wait_for(`!!document.querySelector('.now-actions .skip-btn')`);
    await booth.eval(`(() => { const now = Date.now; Date.now = () => now() + 180000; document.querySelector('.now-actions .skip-btn').click(); })()`);
    await booth.wait_for(`!!document.querySelector('.cheer-hint')`);
    await booth.wait_for(`JSON.parse(localStorage.getItem('ktv.night.v1')).songs[0]?.cheers === 8`);
    await phone.wait_for(`document.querySelector('[data-cheer=clap]').textContent === '👏'`);
    // Off
    await tab('Keypad');
    await booth.wait_for(`!!document.getElementById('remote_cheers')`);
    await booth.click('#remote_cheers');
    await booth.wait_for(`!document.querySelector('.cheer-strip')`);
    await phone.wait_for(`document.getElementById('cheers').hidden`);
    assert.deepEqual(await phone.eval('window.__csp'), [], 'phone CSP violations');
    assert.deepEqual(phone.errors, [], 'phone console errors');
  } finally {
    await phone.close();
  }
}));

test('search: romanised alias and wrong keyboard layout both find Thai songs', () => with_page({}, async (page) => {
  const titles = `[...document.querySelectorAll('.song-title')].map((e) => e.textContent)`;
  for (const key of 'rak mai wai'.replace(/ /g, '')) await page.key(key);
  // Curated songs list first; the full library may add more "Rak Mai Wai..." titles after them
  await page.wait_for(`${titles}[0] === 'รักไม่ไหวแล้วโว้ย'`);
  await page.key('Escape');
  // "รัก" typed with the keyboard left on English
  for (const key of 'iyd') await page.key(key);
  await page.wait_for(`!!document.querySelector('.retyped-text')`);
  assert.equal(await page.eval(`document.querySelector('.retyped-text strong').textContent`), 'รัก');
  // Title or artist (library songs match on either)
  const cards = `[...document.querySelectorAll('.song-details')].map((e) => e.textContent)`;
  assert.ok(await page.eval(`${cards}.length > 0 && ${cards}.every((t) => t.includes('รัก'))`));
}));

test('full library: joins after first paint, capped list grows, alias search, a library song plays', () => with_page({}, async (page) => {
  const total = `parseInt(document.querySelector('.catalog-meta-row .count-text').textContent.replace(/\\D/g, ''), 10)`;
  const cards = `document.querySelectorAll('.song-card').length`;
  await page.wait_for(`${total} > 5000`);
  // The published copy (R2, plan 006) is asked first; with none (a local run) the bundled copy fills in
  const asked = await page.eval(`performance.getEntriesByType('resource').map((e) => new URL(e.name).pathname).filter((p) => p.startsWith('/api/data/')).sort()`);
  assert.deepEqual(asked, ['/api/data/chords.json', '/api/data/extras.json', '/api/data/hidden.json', '/api/data/library.json', '/api/data/mv_guides.json', '/api/data/mv_songs.json', '/api/data/popularity.json', '/api/data/timings.json']);
  assert.equal(await page.eval(cards), 60, 'only the first page of cards is rendered');
  await page.eval(`document.querySelector('.catalog-more-row button').click()`);
  await page.wait_for(`${cards} === 120`);
  // GMM's romanised title of กำก่าสกาฬสินธ์ุ
  for (const key of 'kamkasakalasin') await page.key(key);
  const card = `[...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-title').textContent === 'กำก่าสกาฬสินธ์ุ')`;
  await page.wait_for(`!!${card}`);
  await page.eval(`${card}.querySelector('.play-now').click()`);
  await page.wait_for(`document.querySelector('.sr-only[role=status]').textContent.includes('กำก่าสกาฬสินธ์ุ')`);
}));

test('Add URL: a video already in the songbook is queued as that song, not copied', () => with_page({}, async (page) => {
  await page.wait_for(`document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, '') > 5000`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Add URL').click()`);
  await page.wait_for(`!!document.getElementById('custom_url')`);
  await page.eval(`(() => {
    const input = document.getElementById('custom_url');
    input.value = 'https://youtu.be/ow7Ebs5VJjo';
    input.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await sleep(100);
  await page.eval(`[...document.querySelectorAll('.submit-btn')].find((b) => b.textContent === 'Add to Queue').click()`);
  await page.wait_for(`document.querySelector('.form-feedback')?.textContent === 'Already in the songbook: กำก่าสกาฬสินธ์ุ, keypad code 31008'`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.session.v1')).queue.some((it) => it.song.id === 'yt_ow7Ebs5VJjo')`);
  assert.deepEqual(await page.eval(`JSON.parse(localStorage.getItem('ktv.session.v1')).custom_songs`), [], 'no custom copy');
}));

test('fullscreen: typing lists songs beside the video, and one plays from there', () => with_page({ width: 1280, height: 800 }, async (page) => {
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await page.tap('.player-main-controls-row button[title="Toggle Fullscreen Cinema Mode"]');
  await page.wait_for(`document.fullscreenElement?.classList.contains('stage-player-side')`);
  // One fullscreen: YouTube's own button is off (a nested one looked like it could not be left)
  const frame = `document.getElementById('ktv-youtube-player')`;
  assert.equal(await page.eval(`${frame}.allowFullscreen`), false);
  assert.match(await page.eval(`${frame}.src`), /[?&]fs=0(&|$)/);
  await page.wait_for(`document.querySelector('.player-main-controls-row button[title="Leave fullscreen (Esc)"]')?.textContent === 'Exit Fullscreen'`);
  assert.equal(await page.eval(`!!document.querySelector('.quick-search')`), false, 'no panel before typing');
  for (const key of 'kamkasakalasin') await page.key(key);
  const panel = `document.querySelector('.stage-player-side:fullscreen > .quick-search')`;
  await page.wait_for(`${panel} && getComputedStyle(${panel}).display === 'flex'`);
  // Beside the video, not over it
  const layout = JSON.parse(await page.eval(`JSON.stringify({ video: document.querySelector('.video-stage').getBoundingClientRect(), panel: ${panel}.getBoundingClientRect() })`));
  assert.ok(layout.video.right <= layout.panel.left + 1, `video ${layout.video.right} overlaps panel ${layout.panel.left}`);
  if (process.env.KTV_SHOT) await page.screenshot(process.env.KTV_SHOT);
  const item = `[...document.querySelectorAll('.quick-search-item')].find((c) => c.querySelector('.quick-search-title').textContent === 'กำก่าสกาฬสินธ์ุ')`;
  await page.wait_for(`!!${item}`);
  await page.eval(`${item}.querySelector('.play-now').click()`);
  await page.wait_for(`document.querySelector('.now-title').textContent === 'กำก่าสกาฬสินธ์ุ'`);
  await page.eval(`document.querySelector('.quick-search .clear-search-btn').click()`);
  await page.wait_for(`!document.querySelector('.quick-search')`);
  assert.ok(await page.eval(`!!document.fullscreenElement`), 'still fullscreen');
  // Still for a few seconds (the pointer over the video, which the page cannot see): the controls fold away and the
  // video takes the screen but a thin strip; a move over that strip brings them back
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 640, y: 300 });
  await page.wait_for(`document.querySelector('.stage-player-side.fs-idle') && getComputedStyle(document.querySelector('.player-bottom-bar')).display === 'none'`, 8000);
  const video_h = await page.eval(`document.querySelector('.video-frame-wrapper').getBoundingClientRect().height`);
  assert.ok(video_h >= 800 - 30, `video ${video_h} of 800`);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 640, y: 795 });
  await page.wait_for(`!document.querySelector('.stage-player-side.fs-idle') && getComputedStyle(document.querySelector('.player-bottom-bar')).display !== 'none'`, 3000);
  await page.tap('.player-main-controls-row button[title="Leave fullscreen (Esc)"]');
  await page.wait_for(`!document.fullscreenElement && document.querySelector('.player-main-controls-row button[title="Toggle Fullscreen Cinema Mode"]')?.textContent === 'Fullscreen'`);
}));

test('library MV: timing tools offer the found official video; the timed guide sticks to the song', () => with_page({}, async (page) => {
  const loaded = `parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`;
  await page.wait_for(`localStorage.getItem('ktv.settings.v1')`);
  await page.eval(`(() => { const s = JSON.parse(localStorage.getItem('ktv.settings.v1')); s.show_timing_tools = true; localStorage.setItem('ktv.settings.v1', JSON.stringify(s)); })()`);
  await page.reload();
  await page.wait_for(loaded);
  // คนบ้านเดียวกัน - ไผ่ พงศธร (GMM Karaoke 37849): suggested official MV wv-G-kM9pUs, not timed yet
  const play_code = async () => {
    await page.eval(`document.activeElement?.blur()`);
    for (const key of '37849') await page.key(key);
    await page.wait_for(`document.querySelector('.song-card .song-code-tag')?.textContent === '#37849'`);
    await page.eval(`document.querySelector('.song-card .play-now').click()`);
    await page.wait_for(`document.querySelector('.now-title').textContent === 'คนบ้านเดียวกัน'`);
  };
  const vocal = `[...document.querySelectorAll('.player-main-controls-row button')].some((b) => b.textContent.startsWith('Vocal:'))`;
  await play_code();
  assert.equal(await page.eval(vocal), false, 'an unchecked suggestion gives no Vocal button');
  await page.wait_for(`!!document.querySelector('.timing-suggestion a[href$="wv-G-kM9pUs"]')`);
  await page.eval(`document.querySelector('.timing-suggestion button').click()`);
  await page.wait_for(`document.querySelector('.timing-status')?.textContent === 'saved on this device' && ${vocal}`);
  assert.equal(await page.eval(`JSON.parse(localStorage.getItem('ktv.guides.v1'))['yt_-x4Urp1Qrrk'].video_id`), 'wv-G-kM9pUs');
  // Another song, then this one again from the list: the timing saved on this device comes with it
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`document.querySelector('.now-title').textContent !== 'คนบ้านเดียวกัน'`);
  await page.eval(`document.querySelector('.clear-search-btn')?.click()`);
  await play_code();
  await page.wait_for(vocal);
  // Timed here for the first time (no Vocal before): it can be sent to the owner too
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent.startsWith('Vocal:')).click()`);
  const send = `[...document.querySelectorAll('.vocal-nudge button')].find((b) => b.textContent === 'Send this timing')`;
  await page.wait_for(`!!${send}`);
  // Prod: no owner key here, so nothing is sent
  if (!process.env.KTV_ADMIN_KEY) return;
  const admin = (method, body) => fetch(new URL('/api/admin/timings', app_url), {
    method, headers: { authorization: `Bearer ${process.env.KTV_ADMIN_KEY}` }, body: body ? JSON.stringify(body) : undefined,
  });
  await page.eval(`${send}.click()`);
  await page.wait_for(`[...document.querySelectorAll('.vocal-nudge-label')].some((e) => e.textContent === '✓ Sent to the owner')`);
  const { pending } = await (await admin('GET')).json();
  assert.equal(pending.find((p) => p.id === '-x4Urp1Qrrk')?.guide, 'wv-G-kM9pUs');
  await admin('POST', { action: 'reject', id: '-x4Urp1Qrrk' });
}));

test('practice: A then B loops the part, a new song clears it; Chords opens a web search for the song', () => with_page({}, async (page) => {
  const buttons = `[...document.querySelectorAll('.practice-row button')]`;
  const press = (label) => page.eval(`${buttons}.find((b) => b.textContent === ${JSON.stringify(label)}).click()`);
  assert.equal(await page.eval(`${buttons}.find((b) => b.textContent === 'B').disabled`), true, 'B waits for A');
  await press('A');
  // Move 10 s on without depending on YouTube playing (CI may not)
  await page.eval(`[...document.querySelectorAll('.player-quick-controls button')].find((b) => b.textContent === '+10s').click()`);
  await sleep(100);
  await press('B');
  await page.wait_for(`document.querySelector('.practice-label').textContent.startsWith('Looping')`);
  const loop = JSON.parse(await page.eval(`JSON.stringify(window.KtvSync.debug().loop)`));
  assert.ok(loop && loop[1] - loop[0] >= 9, `loop ${loop}`);
  const title = await page.eval(`document.querySelector('.now-title').textContent`);
  const href = await page.eval(`document.querySelector('.practice-chords').href`);
  assert.equal(decodeURIComponent(new URL(href).searchParams.get('q')).startsWith(`คอร์ด ${title} `), true, href);
  assert.equal(await page.eval(`document.querySelector('.practice-chords').rel`), 'noopener noreferrer');
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`window.KtvSync.debug().loop === null && document.querySelector('.practice-label').textContent.startsWith('Loop a part')`);
}));

test('medley: parts added by code are guessed, a nudge or A/B marks them, Play now sings them back to back (the part end moves on), saved medleys survive reload', () => with_page({}, async (page) => {
  const open_queue = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  const button = (scope, label) => `[...document.querySelectorAll(${JSON.stringify(scope)})].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const set_input = (id, value) => page.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const add_code = async (code) => {
    await set_input('medley_code', code);
    await page.eval(`${button('.medley-add button', 'Add')}.click()`);
  };
  const parts = `[...document.querySelectorAll('.medley-part')].map((p) => [p.querySelector('.item-code').textContent, p.querySelector('.medley-part-span').textContent, p.querySelector('.medley-source').textContent])`;

  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  await add_code('10001');
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 1`);
  assert.equal(await page.eval(`${button('.medley-actions button', 'Play now')}.disabled`), true, 'one part is not a medley');
  await add_code('00000');
  await page.wait_for(`document.querySelector('.medley-section [role=alert]')?.textContent === 'No song with code 00000'`);
  await add_code('10005');
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 2`);
  let rows = JSON.parse(await page.eval(`JSON.stringify(${parts})`));
  assert.deepEqual(rows.map((r) => [r[0], r[2]]), [['#10001', 'guessed'], ['#10005', 'guessed']]);
  // Nudge the first part's end: it becomes the host's own part
  await page.eval(`[...document.querySelectorAll('.medley-part')][0].querySelector('[title="End 5 s later"]').click()`);
  await page.wait_for(`document.querySelector('.medley-part .medley-source').textContent === 'marked'`);
  rows = JSON.parse(await page.eval(`JSON.stringify(${parts})`));
  const [from, to] = rows[0][1].split(' → ');
  await set_input('medley_title', 'Test medley');
  await page.eval(`${button('.medley-actions button', 'Save')}.click()`);
  await page.wait_for(`document.querySelector('.medley-saved-item:has(.queue-count-pill) .item-title')?.textContent === 'Test medley'`);

  await page.eval(`${button('.medley-actions button', 'Play now')}.click()`);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 1/2 · Test medley')`);
  const clock = (mmss) => mmss.split(':').reduce((m, s) => m * 60 + Number(s), 0);
  const part = JSON.parse(await page.eval(`JSON.stringify(window.KtvSync.debug().part)`));
  assert.equal(Math.floor(part.end), clock(to), `the sync core ends the part at its end (${to})`);
  assert.ok(await page.eval(`document.getElementById('ktv-youtube-player').src.includes('start=${clock(from)}&')`), `the player starts at the part (${from})`);
  const first = await page.eval(now_title);
  await page.wait_for(`[...document.querySelectorAll('.queue-item-card .medley-badge')][0]?.textContent === 'Medley 2/2 · Test medley'`);

  // The part's end (driven through the core, so no YouTube playback is needed): the second part goes on stage
  await page.eval(`(() => { const k = window.KtvSync; k.on_message(false, { event: 'infoDelivery', info: { currentTime: ${part.end} + 0.5, playerState: 1 } }); k.tick(); })()`);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 2/2')`);
  assert.notEqual(await page.eval(now_title), first);

  // A / B while a song plays adds a marked part to the builder
  await page.eval(`${button('.practice-row button', 'A')}.click()`);
  await page.eval(`${button('.player-quick-controls button', '+10s')}.click()`);
  await sleep(100);
  await page.eval(`${button('.practice-row button', 'B')}.click()`);
  await page.wait_for(`!!${button('.practice-row button', '+ Medley')}`);
  await page.eval(`${button('.practice-row button', '+ Medley')}.click()`);
  await page.wait_for(`document.querySelector('.practice-label').textContent === 'Added to the medley (3 parts)'`);

  await page.reload();
  await page.eval(open_queue);
  await page.wait_for(`document.querySelector('.medley-saved-item:has(.queue-count-pill) .item-title')?.textContent === 'Test medley' && document.querySelectorAll('.medley-part').length === 3`);
}));

test('medley share: Share gives a link that opens the medley in another builder (songs missing there are skipped), and the link leaves the address bar', () => with_page({}, async (page) => {
  const open_queue = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  const button = (scope, label) => `[...document.querySelectorAll(${JSON.stringify(scope)})].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const set_input = (id, value) => page.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const parts = `JSON.stringify([...document.querySelectorAll('.medley-part')].map((p) => [p.querySelector('.item-code').textContent, p.querySelector('.medley-part-span').textContent, p.querySelector('.medley-source').textContent]))`;

  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  for (const code of ['10001', '10005']) {
    await set_input('medley_code', code);
    await page.eval(`${button('.medley-add button', 'Add')}.click()`);
  }
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 2`);
  await page.eval(`[...document.querySelectorAll('.medley-part')][1].querySelector('[title="Start 5 s later"]').click()`);
  await set_input('medley_title', 'ยาวๆ & มันส์');
  await page.wait_for(`!${button('.medley-actions button', 'Share')}.disabled`);
  const built = await page.eval(parts);
  await page.eval(`${button('.medley-actions button', 'Share')}.click()`);
  await page.wait_for(`!!document.getElementById('medley_share_link')`);
  const link = await page.eval(`document.getElementById('medley_share_link').value`);
  assert.match(link, /^https?:\/\/[^/]+\/#medley=/);
  // Editing the draft hides the now stale link
  await set_input('medley_title', 'ยาวๆ & มันส์!');
  await page.wait_for(`!document.getElementById('medley_share_link')`);

  // Someone else's builder: an empty draft here, and one song of theirs this songbook does not have
  await page.eval(`${button('.medley-actions button', 'Clear')}.click()`);
  await page.send('Page.navigate', { url: 'about:blank' });
  await page.goto(link.replace('&parts=', '&parts=99999:10-40,'));
  await page.wait_for(`!!document.querySelector('.medley-shared')`);
  assert.equal(await page.eval(`location.hash`), '', 'the link leaves the address bar');
  assert.equal(await page.eval(`document.querySelector('.medley-shared .item-title').textContent`), 'ยาวๆ & มันส์');
  await page.eval(`${button('.medley-shared button', 'Open')}.click()`);
  await page.wait_for(`!document.querySelector('.medley-shared') && document.querySelectorAll('.medley-part').length === 2`);
  assert.equal(await page.eval(parts), built, 'songs, times and marked / guessed as shared');
  assert.equal(await page.eval(`document.getElementById('medley_title').value`), 'ยาวๆ & มันส์');
  assert.match(await page.eval(`document.querySelector('.medley-section [role=status]').textContent`), /1 part skipped: its song/);

  // A reload does not offer it again
  await page.reload();
  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  assert.equal(await page.eval(`!!document.querySelector('.medley-shared')`), false);
}));

test('medley key hint: with chord charts on this device, each join says same / near / far key, and Order by key makes the joins smoother', () => with_page({}, async (page) => {
  // The live site has published sheets; this test starts from none
  await page.mock_json('*/api/data/chords.json*', () => ({}));
  await page.reload();
  const open_queue = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  const button = (scope, label) => `[...document.querySelectorAll(${JSON.stringify(scope)})].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const set_input = (id, value) => page.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const codes = `JSON.stringify([...document.querySelectorAll('.medley-part .item-code')].map((c) => c.textContent))`;
  const keys = `JSON.stringify([...document.querySelectorAll('.medley-part')].map((p) => p.querySelector('.medley-key')?.textContent ?? null))`;

  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  for (const code of ['10001', '10002', '10003']) {
    await set_input('medley_code', code);
    await page.eval(`${button('.medley-add button', 'Add')}.click()`);
  }
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 3`);
  assert.equal(await page.eval(keys), '[null,null,null]', 'no chord charts: no key hint');
  assert.equal(await page.eval(`!!document.querySelector('.medley-key-order')`), false);

  // Charts for the three songs, a chord every 4 s over the whole song: C major, D major, G major
  await page.eval(`(() => {
    const ids = JSON.parse(localStorage.getItem('ktv.medleys.v1')).draft.parts.map((p) => p.song_id);
    const chart = (chords) => Array.from({ length: 80 }, (_, i) => ({ at_secs: i * 4, chord: chords[i % chords.length] }));
    const charts = { [ids[0]]: chart(['C', 'F', 'G', 'C']), [ids[1]]: chart(['D', 'G', 'A', 'D']), [ids[2]]: chart(['G', 'C', 'D', 'G']) };
    localStorage.setItem('ktv.chords.v1', JSON.stringify(charts));
  })()`);
  await page.reload();
  await page.eval(open_queue);
  await page.wait_for(`document.querySelectorAll('.medley-part .medley-key').length === 3`);
  assert.equal(await page.eval(keys), JSON.stringify(['key C', 'C → D · far key', 'D → G · near key']));
  assert.equal(await page.eval(`document.querySelector('.medley-part .medley-key.far') !== null`), true);

  // C, G, D is one step at each join; the opener stays first
  await page.eval(`${button('.medley-key-order button', 'Order by key')}.click()`);
  await page.wait_for(`!document.querySelector('.medley-key-order')`);
  assert.equal(await page.eval(codes), JSON.stringify(['#10001', '#10003', '#10002']));
  assert.equal(await page.eval(keys), JSON.stringify(['key C', 'C → G · near key', 'G → D · near key']));
}));

test('medley joins well: songs close in speed and key are offered after the last part with the reason, and Add puts one in', () => with_page({}, async (page) => {
  const mine = ['10006', '10009', '10011'];
  await page.eval(`localStorage.setItem('ktv.sheets.v1', JSON.stringify({ 10001: { key: 'Ebm', bpm: 210 }, 10006: { key: 'Ebm', bpm: 202 }, 10009: { key: 'F#', bpm: 105 }, 10011: { key: 'C', bpm: 210 } }))`);
  await page.reload();
  await page.wait_for(`!!document.querySelector('.nav-btn')`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  assert.equal(await page.eval(`!!document.querySelector('.medley-joins')`), false, 'nothing to follow yet');
  await page.eval(`(() => { const i = document.getElementById('medley_code'); i.value = '10001'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.eval(`[...document.querySelectorAll('.medley-add button')].find((b) => b.textContent === 'Add').click()`);
  await page.wait_for(`document.querySelectorAll('.medley-joins li').length >= 2`);
  // Live, published sheets are listed too: these two still lead, and the far key is never there
  const why = `[...document.querySelectorAll('.medley-join-why')].map((w) => w.textContent)`;
  assert.deepEqual((await page.eval(why)).slice(0, 2), ['Ebm · same key · 8 BPM slower · ♩ 202', 'F# · near key · half-time feel · ♩ 105']);
  assert.ok(!(await page.eval(why)).some((w) => w.startsWith('C ·')), 'a far key is left out');
  await page.click('.medley-joins li button');
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 2`);
  assert.equal(await page.eval(`document.querySelectorAll('.medley-part .item-code')[1].textContent`), `#${mine[0]}`);
  assert.equal(await page.eval(`document.querySelectorAll('.medley-part .medley-key')[1].textContent`), 'Ebm → Ebm · same key');
}));

test('medley on the beat: with tapped beat grids, parts start on a beat and last whole bars, and a later part starts a bar (plus pre-roll) early to be clicked in', () => with_page({}, async (page) => {
  // The live site has published sheets; this test starts from none
  await page.mock_json('*/api/data/chords.json*', () => ({}));
  await page.reload();
  const open_queue = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  const button = (scope, label) => `[...document.querySelectorAll(${JSON.stringify(scope)})].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const set_input = (id, value) => page.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const beats = `JSON.stringify([...document.querySelectorAll('.medley-part')].map((p) => p.querySelector('.medley-beat')?.textContent ?? null))`;

  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  for (const code of ['10001', '10005']) {
    await set_input('medley_code', code);
    await page.eval(`${button('.medley-add button', 'Add')}.click()`);
  }
  await page.wait_for(`document.querySelectorAll('.medley-part').length === 2`);
  assert.equal(await page.eval(beats), '[null,null]', 'no beat grids: played as marked');

  // 120 BPM grids (beats at 0.25 + k / 2, bars of 2 s) for both songs, as Tap would save them
  const spans = JSON.parse(await page.eval(`(() => {
    const parts = JSON.parse(localStorage.getItem('ktv.medleys.v1')).draft.parts;
    localStorage.setItem('ktv.tempo.v1', JSON.stringify(Object.fromEntries(parts.map((p) => [p.song_id, { period: 0.5, anchor: 0.25 }]))));
    return JSON.stringify(parts.map((p) => p.span));
  })()`));
  await page.reload();
  await page.eval(open_queue);
  await page.wait_for(`document.querySelectorAll('.medley-part .medley-beat').length === 2`);
  assert.equal(await page.eval(beats), JSON.stringify(['♩ 120 · on the beat', '♩ 120 · on the beat']));
  const on_beat = ({ start, end }) => {
    const s = 0.25 + Math.round((start - 0.25) / 0.5) * 0.5;
    return { start: s, end: s + Math.max(3, Math.round((end - s) / 2)) * 2 };
  };
  const [one, two] = spans.map(on_beat);

  await page.eval(`${button('.medley-actions button', 'Play now')}.click()`);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 1/2')`);
  let part = JSON.parse(await page.eval(`JSON.stringify(window.KtvSync.debug().part)`));
  assert.ok(Math.abs(part.end - one.end) < 1e-6, `part 1 ends on a bar line: ${part.end} vs ${one.end}`);
  // The first part is introduced by the MC: no lead-in, it starts at its own (beat) start
  assert.ok(await page.eval(`document.getElementById('ktv-youtube-player').src.includes('start=${Math.floor(one.start)}&')`), `part 1 starts at ${one.start}`);

  await page.eval(`(() => { const k = window.KtvSync; k.on_message(false, { event: 'infoDelivery', info: { currentTime: ${part.end} + 0.5, playerState: 1 } }); k.tick(); })()`);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 2/2')`);
  part = JSON.parse(await page.eval(`JSON.stringify(window.KtvSync.debug().part)`));
  assert.ok(Math.abs(part.end - two.end) < 1e-6, `part 2 ends on a bar line: ${part.end} vs ${two.end}`);
  // A join: one bar (4 beats, 2 s) of clicks before its first beat, and 1 s of pre-roll before that
  const lead = Math.floor(two.start - 2 - 1);
  await page.wait_for(`document.getElementById('ktv-youtube-player')?.src.includes('start=${lead}&')`);
}));

test('medley score: each part gets its own card, and after the last part the card shows the whole medley\'s total', () => with_page({ fake_mic: true }, async (page) => {
  const button = (scope, label) => `[...document.querySelectorAll(${JSON.stringify(scope)})].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const set_input = (id, value) => page.eval(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const next_song = `${button('.player-main-controls-row button', 'Next Song')}.click()`;
  const sing = async () => {
    await page.eval(`window.__mic_gain.gain.value = 0.3`);
    for (const hz of [220, 246.94, 261.63, 293.66]) {
      await page.eval(`window.__mic.frequency.value = ${hz}`);
      await sleep(500);
    }
    await page.wait_for(`/^\\d+$/.test(document.querySelector('.tuning-score .tuning-value')?.textContent ?? '')`);
    await page.eval(`window.__mic_gain.gain.value = 0.03`);
  };

  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  for (const code of ['10001', '10005']) {
    await set_input('medley_code', code);
    await page.eval(`${button('.medley-add button', 'Add')}.click()`);
  }
  await set_input('medley_title', 'Mix');
  await page.wait_for(`!${button('.medley-actions button', 'Play now')}.disabled`);
  await page.eval(`${button('.medley-actions button', 'Play now')}.click()`);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 1/2 · Mix')`);

  await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
  await page.wait_for(`!!window.__mic_gain`);
  await page.eval(`window.__mic_gain.gain.value = 0.03`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent === 'Room check…'`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent !== 'Room check…'`, 5000);
  await sing();
  await page.eval(next_song);
  await page.wait_for(`document.querySelector('.medley-banner')?.textContent.startsWith('Medley 2/2')`);
  await page.wait_for(`[...document.querySelectorAll('.score-card-detail')].some((d) => d.textContent === 'Medley 1/2 · Mix')`);
  const first = Number(await page.eval(`document.querySelector('.score-card-value').textContent`));

  await sing();
  await page.eval(next_song);
  await page.wait_for(`document.querySelector('.score-card-medley')?.textContent === 'Medley · Mix'`);
  const card = JSON.parse(await page.eval(`JSON.stringify({
    total: Number(document.querySelector('.score-card-value').textContent),
    detail: [...document.querySelectorAll('.score-card-detail')].map((d) => d.textContent),
  })`));
  const last = Number(card.detail.find((d) => d.startsWith('Mean of')).match(/last part (\d+)/)[1]);
  assert.ok(card.detail.some((d) => d.startsWith('Mean of 2 of 2 parts')), JSON.stringify(card));
  assert.equal(card.total, Math.round((first + last) / 2), `total is the mean of ${first} and ${last}`);
}));

test('count-in: tapping the beat sets the tempo (saved on this device), Count-in seeks 4 beats before the loop\'s A and runs until the part begins', () => with_page({}, async (page) => {
  // A controllable clock and a recording Replay (YouTube playback is not needed, and CI often has none)
  const install_clock = `(() => {
    window.__clock = { base: 30, at: null };
    window.__restarts = [];
    window.KtvSync.time = () => window.__clock.at === null ? window.__clock.base : window.__clock.base + (performance.now() - window.__clock.at) / 1000;
    window.KtvSync.restart = (t) => { window.__restarts.push(t); window.__clock = { base: t, at: performance.now() }; };
  })()`;
  const label = `document.querySelector('.tempo-label')?.textContent`;
  await page.wait_for(`typeof window.KtvSync?.time === 'function'`);
  await page.eval(install_clock);
  assert.equal(await page.eval(label), 'Tap the beat');
  assert.equal(await page.eval(`[...document.querySelectorAll('.tempo-tools button')].find((b) => b.textContent === 'Count-in').disabled`), true);
  for (const [i, t] of [30, 30.5, 31, 31.5, 32].entries()) {
    await page.eval(`window.__clock.base = ${t}`);
    await page.click('.tempo-tap');
    if (i < 3) await page.wait_for(`${label} === 'Tap ${3 - i} more'`);
  }
  await page.wait_for(`${label} === '♩ 120'`);
  await page.reload();
  await page.wait_for(`${label} === '♩ 120'`);
  await page.eval(install_clock);
  // Loop start A a little after the 40.0 beat: the part lands on 40.0, clicks at 38-39.5, playback from 37.0
  await page.eval(`window.__clock.base = 40.1`);
  await page.eval(`[...document.querySelectorAll('.practice-row .practice-btn')].find((b) => b.textContent === 'A').click()`);
  await page.eval(`window.__clock.base = 45`);
  await page.eval(`[...document.querySelectorAll('.tempo-tools button')].find((b) => b.textContent === 'Count-in').click()`);
  await page.wait_for(`window.__restarts.length === 1`);
  assert.equal(await page.eval(`window.__restarts[0]`), 37);
  const count_in = `[...document.querySelectorAll('.tempo-tools button')].find((b) => b.textContent === 'Count-in')`;
  await page.wait_for(`${count_in}.disabled`, 2000);
  await page.wait_for(`!${count_in}.disabled`, 6000);
  assert.ok(await page.eval(`window.KtvSync.time() >= 40`), 'busy until the part began');
}));

test('chords by ear: typed and tapped changes show as the song plays, transpose for display, saved on this device', () => with_page({}, async (page) => {
  const buttons = `[...document.querySelectorAll('.practice-row button')]`;
  const press = (label) => page.eval(`${buttons}.find((b) => b.textContent === ${JSON.stringify(label)}).click()`);
  const now_chord = `document.querySelector('.chord-now-name')?.textContent`;
  const notice = `document.querySelector('.chord-editor .timing-notice')?.textContent`;
  const type = async (text) => {
    await page.eval(`document.getElementById('chord_name').focus()`);
    for (const c of text) await page.key(c);
    await page.key('Enter');
  };
  await press('Chords by ear');
  await page.wait_for(`!!document.getElementById('chord_name')`);
  await type('Hm');
  await page.wait_for(`${notice}?.startsWith('A chord starts with a note')`);
  await page.eval(`document.getElementById('chord_name').value = ''; document.getElementById('chord_name').dispatchEvent(new Event('input', { bubbles: true }))`);
  await type('am');
  await page.wait_for(`${now_chord} === 'Am'`);
  assert.equal(await page.eval(search_value), '', 'typing a chord does not type into the song search');
  // The next change 10 s on, tapped from the palette of chords used so far
  await page.eval(`[...document.querySelectorAll('.player-quick-controls button')].find((b) => b.textContent === '-10s').click()`);
  await sleep(300);
  await page.eval(`document.querySelector('.chord-palette button').click()`);
  await page.wait_for(`document.querySelectorAll('.chord-marks li').length === 2`);
  await page.eval(`[...document.querySelectorAll('.chord-shift button')][1].click()`);
  await page.wait_for(`${now_chord} === 'A#m' && document.querySelector('.chord-shift-label').textContent === 'Key: +1'`);
  const saved = JSON.parse(await page.eval(`localStorage.getItem('ktv.chords.v1')`));
  const [chart] = Object.values(saved);
  assert.deepEqual(chart.map((m) => m.chord), ['Am', 'Am'], 'stored as entered, not transposed');
  await page.reload();
  await page.wait_for(`${now_chord} === 'Am'`);
  await press('Edit chords');
  await page.wait_for(`document.querySelectorAll('.chord-mark-remove').length === 2`);
  await page.eval(`document.querySelector('.chord-mark-remove').click()`);
  await page.eval(`document.querySelector('.chord-mark-remove').click()`);
  await page.wait_for(`!document.querySelector('.chord-now') && localStorage.getItem('ktv.chords.v1') === '{}'`);
}));

test('search: a typo still finds the song, and says it is showing close matches', () => with_page({}, async (page) => {
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await page.eval(`document.activeElement?.blur()`);
  for (const key of 'bodyslan') await page.key(key);
  await page.wait_for(`document.querySelector('.catalog-meta-row [role=status]')?.textContent.startsWith('No exact match')`);
  assert.ok(await page.eval(`[...document.querySelectorAll('.song-artist')].some((a) => /bodyslam/i.test(a.textContent))`));
}));

test('auto-timed vocal: an official-audio song has Vocal at once, ±0.5 s fixes it on this device, Reset timing undoes it, and a sent timing the owner approves reaches every screen', () => with_page({}, async (page) => {
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  const admin = (method, body) => fetch(new URL('/api/admin/timings', app_url), {
    method, headers: { authorization: `Bearer ${process.env.KTV_ADMIN_KEY}` }, body: body ? JSON.stringify(body) : undefined,
  });
  const karaoke = '4W_T9DPufmQ';
  const forget = async () => {
    await admin('POST', { action: 'remove', id: karaoke });
    await admin('POST', { action: 'reject', id: karaoke });
  };
  // Prod: no owner key here, so nothing is sent (no test reports in the real queue)
  const owner = !!process.env.KTV_ADMIN_KEY;
  // A run that stopped half-way may have left it approved: load the songbook again without it
  if (owner) {
    await forget();
    await page.reload();
    await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  }
  // ผิดตรงไหน - เบิร์ด ธงไชย (GMM Karaoke 34201): official audio StGwcpcGP7E at -18.2 s
  await page.eval(`document.activeElement?.blur()`);
  for (const key of '34201') await page.key(key);
  await page.wait_for(`document.querySelector('.song-card .song-code-tag')?.textContent === '#34201'`);
  await page.eval(`document.querySelector('.song-card .play-now').click()`);
  await page.wait_for(`document.querySelector('.now-title').textContent === 'ผิดตรงไหน'`);
  const vocal = `[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent.startsWith('Vocal:'))`;
  await page.wait_for(`!!${vocal}`);
  await page.eval(`${vocal}.click()`);
  await page.wait_for(`document.querySelector('.vocal-nudge-label')?.textContent === 'Auto-timed. Out of step?'`);
  await page.eval(`[...document.querySelectorAll('.vocal-nudge button')].find((b) => b.textContent === 'Vocal behind').click()`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.guides.v1') ?? '{}')['yt_4W_T9DPufmQ']?.offset_secs === -17.7`);
  await page.wait_for(`document.querySelector('.vocal-nudge-label')?.textContent === 'Out of step?'`);
  // Lined up: send it to the owner
  const send = `[...document.querySelectorAll('.vocal-nudge button')].find((b) => b.textContent === 'Send this timing')`;
  await page.wait_for(`!!${send}`);
  if (owner) {
    await page.eval(`${send}.click()`);
    await page.wait_for(`[...document.querySelectorAll('.vocal-nudge-label')].some((e) => e.textContent === '✓ Sent to the owner')`);
  }
  // Nudged by mistake: Reset timing goes back to the song's own timing and forgets the saved one
  await page.eval(`[...document.querySelectorAll('.vocal-nudge button')].find((b) => b.textContent === 'Vocal ahead').click()`);
  await page.eval(`[...document.querySelectorAll('.vocal-nudge button')].find((b) => b.textContent === 'Reset timing').click()`);
  await page.wait_for(`!('yt_4W_T9DPufmQ' in JSON.parse(localStorage.getItem('ktv.guides.v1') ?? '{}'))`);
  await page.wait_for(`document.querySelector('.vocal-nudge-label')?.textContent === 'Auto-timed. Out of step?' && Math.abs(window.KtvSync.debug().guide_offset - -18.2) < 0.001`);
  assert.equal(await page.eval(`[...document.querySelectorAll('.vocal-nudge button')].some((b) => b.textContent === 'Reset timing')`), false, 'nothing saved: no Reset');
  if (!owner) return;
  // The owner sees it on /approve and approves it there
  await page.send('Page.navigate', { url: new URL(`/approve#key=${process.env.KTV_ADMIN_KEY}`, app_url).href });
  const item = `document.querySelector('#timings li[data-id="${karaoke}"]')`;
  await page.wait_for(`!!${item}`);
  assert.match(await page.eval(`${item}.textContent`), /offset -17\.70 s/);
  assert.match(await page.eval(`${item}.querySelectorAll('a')[1].href`), /v=StGwcpcGP7E&t=27s/, 'the vocal at the karaoke\'s 45 s');
  await page.eval(`${item}.querySelector('.approve').click()`);
  await page.wait_for(`!!document.querySelector('#timed li[data-id="${karaoke}"]')`);
  // Every screen: the song now comes with the approved timing, no longer called auto-timed
  await page.send('Page.navigate', { url: new URL('/', app_url).href });
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await page.eval(`localStorage.clear()`);
  await page.reload();
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`);
  await page.eval(`document.activeElement?.blur()`);
  for (const key of '34201') await page.key(key);
  await page.wait_for(`document.querySelector('.song-card .song-code-tag')?.textContent === '#34201'`);
  await page.eval(`document.querySelector('.song-card .play-now').click()`);
  await page.wait_for(`!!${vocal}`);
  await page.eval(`${vocal}.click()`);
  await page.wait_for(`document.querySelector('.vocal-nudge-label')?.textContent === 'Out of step?' && Math.abs(window.KtvSync.debug().guide_offset - -17.7) < 0.001`);
  await forget();
}));

test('report video: the owner hides a reported song from every screen on /approve, and shows it again', () => with_page({}, async (page) => {
  const loaded = `parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 5000`;
  const owner = !!process.env.KTV_ADMIN_KEY;
  const video = 'T4_xJA89DB4'; // #38483 หัวใจหล่นหาย (GMM Karaoke)
  const admin = (action) => fetch(new URL('/api/admin/videos', app_url), {
    method: 'POST', headers: { authorization: `Bearer ${process.env.KTV_ADMIN_KEY}` }, body: JSON.stringify({ action, id: video }) });
  const forget = async () => {
    await admin('show');
    await admin('dismiss');
  };
  if (owner) {
    await forget();
    await page.reload();
  }
  const search = async (code) => {
    await page.wait_for(loaded);
    await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = '${code}'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  };
  await search('38483');
  await page.wait_for(`document.querySelector('.song-card .song-code-tag')?.textContent === '#38483'`);
  await page.eval(`document.querySelector('.song-card .play-now').click()`);
  await page.wait_for(`document.querySelector('.now-title').textContent === 'หัวใจหล่นหาย'`);
  await page.eval(`document.querySelector('button.report-video').click()`);
  const reason = `[...document.querySelectorAll('.report-video button')].find((b) => b.textContent === 'Copyright problem')`;
  await page.wait_for(`!!${reason}`);
  // Prod: no owner key here, so nothing is sent (no test reports in the real list)
  if (!owner) return;
  await page.eval(`${reason}.click()`);
  await page.wait_for(`document.querySelector('span.report-video')?.textContent === '✓ Sent to the owner'`);

  const approve_page = () => page.send('Page.navigate', { url: new URL(`/approve#key=${process.env.KTV_ADMIN_KEY}`, app_url).href });
  await approve_page();
  const item = `document.querySelector('#reports li[data-id="${video}"]')`;
  await page.wait_for(`!!${item}`);
  assert.match(await page.eval(`${item}.textContent`), /#38483 หัวใจหล่นหาย.*Copyright problem ×1/);
  await page.eval(`${item}.querySelector('.hide').click()`);
  const hidden = `document.querySelector('#hidden_songs li[data-id="${video}"]')`;
  await page.wait_for(`!!${hidden}`);
  // Every screen: gone from the songbook
  await page.send('Page.navigate', { url: new URL('/', app_url).href });
  await search('38483');
  await page.wait_for(`!!document.querySelector('.missing-song')`);
  assert.equal(await page.eval(`[...document.querySelectorAll('.song-code-tag')].some((t) => t.textContent === '#38483')`), false);
  await approve_page();
  await page.wait_for(`!!${hidden}`);
  await page.eval(`${hidden}.querySelector('.show').click()`);
  await page.wait_for(`!${hidden}`);
  await forget();
}));

test('a song with only its MV is found, marked, and can be asked for; the owner sees the wish on /approve', () => with_page({}, async (page) => {
  const owner = !!process.env.KTV_ADMIN_KEY;
  const video = '8yBFm0EKHvk';
  const row = JSON.parse(readFileSync(new URL('../../assets/mv_songs.json', import.meta.url), 'utf8')).channels[0].songs.find((s) => s[0] === video);
  const admin = (action) => fetch(new URL('/api/admin/videos', app_url), {
    method: 'POST', headers: { authorization: `Bearer ${process.env.KTV_ADMIN_KEY}` }, body: JSON.stringify({ action, id: video }) });
  if (owner) await admin('dismiss');
  await page.wait_for(`parseInt(document.querySelector('.catalog-meta-row .count-text')?.textContent.replace(/\\D/g, ''), 10) > 12000`);
  await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = '${row[1]}'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`document.querySelector('.song-card .song-code-tag')?.textContent === '#${row[1]}'`);
  assert.equal(await page.eval(`document.querySelector('.song-card .mv-badge').textContent`), 'MV · no karaoke yet');
  await page.eval(`document.querySelector('.song-card .play-now').click()`);
  await page.wait_for(`!!document.querySelector('.want-karaoke button')`);
  if (!owner) return;
  await page.eval(`document.querySelector('.want-karaoke button').click()`);
  await page.wait_for(`document.querySelector('.want-karaoke [role=status]')?.textContent === '✓ Sent to the owner'`);
  assert.equal(await page.eval(`document.querySelector('button.report-video')?.textContent`), 'Report video', 'a problem can still be reported');
  await page.send('Page.navigate', { url: new URL(`/approve#key=${process.env.KTV_ADMIN_KEY}`, app_url).href });
  const item = `document.querySelector('#wanted li[data-id="${video}"]')`;
  await page.wait_for(`!!${item}`);
  assert.match(await page.eval(`${item}.textContent`), /Karaoke wanted ×1/);
  assert.equal(await page.eval(`document.querySelector('#reports li[data-id="${video}"]')`), null, 'not among the problems');
  await admin('dismiss');
}));

test('band sheet: the medley builder links it; all parts in one key, sections left out, kept over a reload; a song without a sheet says so', () => with_page({}, async (page) => {
  await page.eval(`localStorage.setItem('ktv.sheets.v1', JSON.stringify({
    10003: { key: 'G', bpm: 90, beats: 4, start_secs: null, text: '[Verse]\\nG D | Em\\n[Chorus] x2\\nC | D', title: 'หนึ่ง', theme: 'longing' },
    10004: { key: 'Am', bpm: 94, beats: 4, start_secs: null, text: '[Verse]\\nAm F | G', title: 'สอง', theme: 'heartbreak' } }))`);
  await page.reload();
  await page.wait_for(`!!document.querySelector('.nav-btn')`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  const add = async (code, n) => {
    await page.eval(`(() => { const i = document.getElementById('medley_code'); i.value = '${code}'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await page.eval(`[...document.querySelectorAll('.medley-add button')].find((b) => b.textContent === 'Add').click()`);
    await page.wait_for(`document.querySelectorAll('.medley-part').length === ${n}`);
  };
  await add('10003', 1);
  assert.equal(await page.eval(`!!document.querySelector('.medley-band')`), false, 'one part is no medley');
  await page.wait_for(`[...document.querySelectorAll('.medley-join-why')].some((e) => e.textContent.includes('the story goes on: heartbreak'))`);
  await add('10004', 2);
  await add('10001', 3);
  const href = await page.eval(`document.querySelector('.medley-band').href`);
  await page.send('Page.navigate', { url: href });
  const bars = `[...document.querySelectorAll('.bar')].map((b) => [...b.children].map((s) => s.textContent).join(' ')).join('|')`;
  await page.wait_for(`${bars} === 'G D|Em|C|D|Am F|G'`);
  assert.equal(await page.eval(`document.querySelectorAll('.part').length`), 3);
  assert.match(await page.eval(`document.querySelectorAll('.part')[2].textContent`), /No chords for this song yet/);
  assert.equal(await page.eval(`document.querySelector('.join').textContent`), '↓ G → Am · 90 → 94 BPM (+4)');
  // Everything with C's notes: G goes up a fourth, Am stays
  await page.eval(`(() => { const s = document.getElementById('target'); s.value = '0'; s.dispatchEvent(new Event('change')); })()`);
  await page.wait_for(`${bars} === 'C G|Am|F|G|Am F|G'`);
  await page.eval(`document.querySelector('.section_name').click()`);
  await page.wait_for(`${bars} === 'F|G|Am F|G'`);
  await page.eval(`window.__before = true`);
  await page.send('Page.reload');
  await page.wait_for(`!window.__before && ${bars} === 'F|G|Am F|G'`);
  await page.eval(`document.getElementById('reset').click()`);
  await page.wait_for(`${bars} === 'G D|Em|C|D|Am F|G'`);
  assert.deepEqual(await page.eval('window.__csp'), [], 'CSP violations');
}));

test('chords on another device: the phone page links them, the song on stage comes up, a tap on the bar heard now makes them follow, pause and the next song too', () => with_page({}, async (booth) => {
  const tab = (name) => booth.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('${name}')).click()`);
  const status = `document.querySelector('.phone-remote [role=status]')?.textContent ?? ''`;
  const play = (code) => booth.eval(`[...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-code-tag').textContent === '#${code}').querySelector('.play-now').click()`);
  await play('10005');
  // The song's clock without YouTube: a steady one the test can stop
  await booth.eval(`(() => { window.__clock = { secs: 40, at: performance.now(), moving: true }; window.KtvSync.time = () => { const c = window.__clock; return c.secs + (c.moving ? (performance.now() - c.at) / 1000 : 0); }; })()`);
  await tab('Keypad');
  await booth.wait_for(`!!document.querySelector('.phone-remote .toggle-btn')`);
  await booth.click('.phone-remote .toggle-btn');
  await booth.wait_for(`${status}.startsWith('Online')`);
  const url = await booth.eval(`document.querySelector('.phone-remote-qr-link').href`);
  const screen = await browser.new_page({ width: 390, height: 844 });
  try {
    await screen.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await screen.send('Page.navigate', { url });
    await screen.wait_for(`document.getElementById('status')?.textContent === 'Connected to the booth'`);
    const chords = await screen.eval(`document.getElementById('band').href`);
    assert.equal(chords, url.replace('/remote', '/chords'));
    // 10005: 60 BPM, a bar is 4 s; 10001: no chords yet
    await screen.eval(`localStorage.setItem('ktv.sheets.v1', JSON.stringify({ 10005: { key: 'G', bpm: 60, beats: 4, start_secs: null, title: 'x', text: '[Verse] x2\\nG | D | Em | C\\n[Chorus] x8\\nAm | F' } }))`);
    await screen.send('Page.navigate', { url: chords });
    const bars = `[...document.querySelectorAll('.bar')].map((b) => b.textContent).join('|')`;
    await screen.wait_for(`${bars} === 'G|D|Em|C|Am|F'`);
    await booth.wait_for(`${status} === 'Online · 1 chord screen connected'`);
    await screen.wait_for(`document.getElementById('booth_status').textContent.startsWith('Following the booth')`);
    await screen.wait_for(`document.getElementById('note').textContent.startsWith('Tap the bar you hear now')`);
    assert.equal(await screen.eval(`document.querySelectorAll('.bar.now').length`), 0);
    // "D sounds now" (its position has arrived once Follow can count): the bars go on by themselves from there
    await screen.wait_for(`(document.querySelectorAll('.bar')[1].click(), document.querySelector('.bar.now')?.textContent === 'D')`);
    assert.match(await screen.eval(`document.getElementById('note').textContent`), /^Following from this bar/);
    await screen.wait_for(`document.querySelector('.bar.now')?.textContent === 'Em'`);
    // Paused on the booth: the bar stays; a jump of 8 s is two bars on
    await booth.eval(`window.__clock = { secs: window.KtvSync.time(), at: 0, moving: false }`);
    await sleep(1200);
    const held = await screen.eval(`document.getElementById('count').textContent + document.querySelector('.bar.now').textContent`);
    await sleep(1500);
    assert.equal(await screen.eval(`document.getElementById('count').textContent + document.querySelector('.bar.now').textContent`), held);
    await booth.eval(`window.__clock.secs += 8`);
    await screen.wait_for(`document.querySelector('.bar.now')?.textContent === 'G'`);
    // The tap is kept on this device
    await screen.eval(`window.__before = true`);
    await screen.send('Page.reload');
    await screen.wait_for(`!window.__before && document.querySelector('.bar.now')?.textContent === 'G'`);
    // The next song comes up by itself, and says it has no chords
    await tab('Song');
    await booth.wait_for(`document.querySelectorAll('.song-card').length > 0`);
    await play('10001');
    await screen.wait_for(`document.getElementById('song_title').textContent.startsWith('รักแล้วยอมได้')`);
    assert.equal(await screen.eval(`document.getElementById('editor').hidden`), true);
    // Looking at another song stops following until asked back
    await screen.click('#close');
    await screen.wait_for(`!document.getElementById('booth_song').hidden`);
    await screen.click('#booth_song');
    await screen.wait_for(`!document.getElementById('song').hidden && document.getElementById('booth_song').hidden`);
    assert.deepEqual(await screen.eval('window.__csp'), [], 'CSP violations');
    assert.deepEqual(screen.errors, [], 'console errors');
  } finally {
    await screen.close();
  }
}));

test('chord sheet: written on /chords, moved to another key, played by tempo, follows the player, and the owner\'s approval gives it to every screen', () => with_page({}, async (page) => {
  const owner = !!process.env.KTV_ADMIN_KEY;
  const code = '10001';
  const admin = (method, body) => fetch(new URL('/api/admin/chords', app_url), {
    method, headers: { authorization: `Bearer ${process.env.KTV_ADMIN_KEY}` }, body: body ? JSON.stringify(body) : undefined });
  const forget = async () => {
    await admin('POST', { action: 'remove', code });
    await admin('POST', { action: 'reject', code });
  };
  if (owner) await forget();
  const go = (path) => page.send('Page.navigate', { url: new URL(path, app_url).href });
  const click = (id) => page.eval(`document.getElementById('${id}').click()`);
  const set = (id, value) => page.eval(`(() => { const i = document.getElementById('${id}'); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const bars = `[...document.querySelectorAll('.bar')].map((b) => [...b.children].map((s) => s.textContent).join(' ')).join('|')`;
  const note = `document.getElementById('note').textContent`;

  // Find the song and write its sheet; the sheet draws as it is typed
  await go('/chords');
  await page.wait_for(`!!document.getElementById('written_count')?.textContent`);
  await set('song_search', code);
  await page.wait_for(`document.querySelector('#results .code')?.textContent === '${code}'`);
  await page.eval(`document.querySelector('#results button').click()`);
  await page.wait_for(`!document.getElementById('editor').hidden`);
  await set('text', '[Intro]\nG D/F# | Em\n[Verse] x2\nรักเธอ');
  assert.match(await page.eval(note), /^Line 4: .*not a chord/);
  await set('text', '[Intro]\nG D/F# | Em\n[Verse] x2\nC D');
  await page.wait_for(`${bars} === 'G D/F#|Em|C|D'`);
  await page.wait_for(`document.getElementById('use_guess').textContent.startsWith('Sounds like G')`);
  await click('use_guess');
  await set('bpm', '240');
  await click('save');
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.sheets.v1') ?? '{}')['${code}']?.key === 'G'`);
  assert.equal(await page.eval(`document.getElementById('key').textContent`), 'G');

  // Another key: up three is Bb, spelled with flats; the size is remembered too
  for (let i = 0; i < 3; i += 1) await click('higher');
  assert.equal(await page.eval(bars), 'Bb F/A|Gm|Eb|F');
  assert.equal(await page.eval(`document.getElementById('key').textContent`), 'Bb');
  await page.send('Page.reload');
  await page.wait_for(`${bars} === 'Bb F/A|Gm|Eb|F'`);
  await click('original');
  assert.equal(await page.eval(bars), 'G D/F#|Em|C|D');

  // Play by tempo: a bar of 1 s counted in, then the bars light up in order, the verse twice, and it stops by itself
  await page.eval(`(() => { globalThis.seen = []; new MutationObserver(() => { const now = document.querySelector('.bar.now')?.textContent; if (now && seen.at(-1) !== now) seen.push(now); }).observe(document.getElementById('sheet'), { subtree: true, attributes: true, attributeFilter: ['class'] }); })()`);
  await click('play');
  await page.wait_for(`document.getElementById('count').textContent !== '' && !document.querySelector('.bar.now')`);
  await page.wait_for(`document.getElementById('play').textContent === '▶ Play'`);
  assert.equal(await page.eval(`seen.join('|')`), 'GD/F#|Em|C|D|C|D');

  // Follows the player in another window of this browser: the bar under its position lights up
  await click('edit');
  await set('start', '10');
  await click('save');
  await click('follow');
  const tell = (secs) => page.eval(`new BroadcastChannel('ktv.stage').postMessage(JSON.stringify({ code: '${code}', secs: ${secs} }))`);
  await tell(12.1);
  await page.wait_for(`!document.getElementById('follow').hidden`);
  await page.eval(`document.getElementById('follow').getAttribute('aria-pressed') === 'true' || document.getElementById('follow').click()`);
  await tell(12.1);
  await page.wait_for(`document.querySelector('.bar.now')?.textContent === 'C'`);

  // The medley builder knows the song's key and tempo from the sheet
  await go('/');
  await page.wait_for(`!!document.querySelector('.practice-sheet')`);
  const open_queue = `[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`;
  await page.eval(open_queue);
  await page.wait_for(`!!document.getElementById('medley_code')`);
  await set('medley_code', code);
  await page.eval(`[...document.querySelectorAll('.medley-add button')].find((b) => b.textContent === 'Add').click()`);
  await page.wait_for(`document.querySelector('.medley-part .medley-key')?.textContent === 'key G'`);
  assert.equal(await page.eval(`document.querySelector('.medley-part .medley-beat').textContent`), '♩ 240');

  // Prod: no owner key here, so nothing is sent (no test sheets in the real list)
  if (!owner) return;
  await go(`/chords#${code}`);
  await page.wait_for(`${bars} === 'G D/F#|Em|C|D'`);
  await click('edit');
  await click('send');
  await page.wait_for(`${note}.startsWith('Sent to the owner')`);
  await go(`/approve#key=${process.env.KTV_ADMIN_KEY}`);
  const item = `document.querySelector('#sheets li[data-code="${code}"]')`;
  await page.wait_for(`!!${item}`);
  assert.match(await page.eval(`${item}.textContent`), /key G · 240 BPM · bar 1 at 10 s/);
  await page.eval(`${item}.querySelector('.approve').click()`);
  await page.wait_for(`!!document.querySelector('#sheeted li[data-code="${code}"]')`);
  // Every screen: a browser that never saw it has the sheet, and the player's link says so
  await page.eval(`localStorage.clear()`);
  await go('/chords');
  await page.wait_for(`[...document.querySelectorAll('#written .code')].some((c) => c.textContent === '${code}')`);
  await go(`/chords#${code}`);
  await page.wait_for(`${bars} === 'G D/F#|Em|C|D'`);
  // With the owner key in the browser, a change is published at once
  await page.eval(`localStorage.setItem('ktv.admin_key', ${JSON.stringify(process.env.KTV_ADMIN_KEY)})`);
  await page.send('Page.reload');
  await page.wait_for(`${bars} === 'G D/F#|Em|C|D'`);
  await click('edit');
  await set('bpm', '88');
  await click('send');
  await page.wait_for(`${note}.startsWith('Published')`);
  const live = await fetch(new URL('/api/data/chords.json', app_url)).then((r) => r.json());
  assert.equal(live[code].bpm, 88);
  // The owner sets what it is about from the list, and the sheet itself stays as it was
  await click('close');
  await page.wait_for(`!!document.querySelector('select[name=theme_${code}]')`);
  await page.eval(`(() => { const s = document.querySelector('select[name=theme_${code}]'); s.value = 'love'; s.dispatchEvent(new Event('change')); })()`);
  await page.wait_for(`${note}.startsWith('Saved: ')`);
  const themed = await fetch(new URL('/api/data/chords.json', app_url)).then((r) => r.json());
  assert.deepEqual(themed[code], { ...live[code], theme: 'love' });
  await forget();
}));

test('favourites and recently sung shelves', () => with_page({}, async (page) => {
  const chip = (label) => `[...document.querySelectorAll('.chip')].find((c) => c.textContent === ${JSON.stringify(label)})`;
  const titles = `[...document.querySelectorAll('.song-title')].map((e) => e.textContent)`;
  const starred = await page.eval(`(() => {
    const card = [...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-code-tag').textContent === '#10005');
    card.querySelector('.fav-btn').click();
    return card.querySelector('.song-title').textContent;
  })()`);
  await page.eval(`${chip('★ Favourites')}.click()`);
  await page.wait_for(`JSON.stringify(${titles}) === ${JSON.stringify(JSON.stringify([starred]))}`);
  // Recently sung: newest first (seeded; a real entry needs 30 s on stage)
  await page.eval(`localStorage.setItem('ktv.picks.v1', JSON.stringify({ favourites: ['gmm_005'], recent: ['gmm_003', 'gmm_001'] }))`);
  await page.reload();
  await page.eval(`${chip('Recently sung')}.click()`);
  await page.wait_for(`${titles}.length === 2`);
  assert.deepEqual(await page.eval(`[...document.querySelectorAll('.song-code-tag')].map((e) => e.textContent)`), ['#10003', '#10001']);
  await page.eval(`${chip('★ Favourites')}.click()`);
  await page.wait_for(`JSON.stringify(${titles}) === ${JSON.stringify(JSON.stringify([starred]))}`);
}));

test('keyboard: a keyboard-focused button takes Space; after a mouse click Space stays the pause key', () => with_page({}, async (page) => {
  const card = (code) => `[...document.querySelectorAll('.song-card')].find((c) => c.querySelector('.song-code-tag').textContent === '#${code}')`;
  // Keyboard user: focus lands on Play without a pointer press, Space plays that song
  const title = await page.eval(`(() => { const c = ${card('10005')}; c.querySelector('.play-now').focus(); return c.querySelector('.song-title').textContent; })()`);
  await page.key(' ');
  await page.wait_for(`${now_title} === ${JSON.stringify(title)}`);
  await page.wait_for(`document.querySelector('.sr-only[role=status]').textContent.startsWith('Now singing: ' + ${JSON.stringify(title)})`);
  // Mouse user: a real click on ☆, then Space must not click it again (it would un-star the song)
  // Scrolled into view first: a real click lands at on-screen coordinates
  const rect = await page.eval(`(() => { const b = ${card('10001')}.querySelector('.fav-btn'); b.scrollIntoView({ block: 'center' }); return JSON.stringify(b.getBoundingClientRect()); })()`);
  const { x, y, width, height } = JSON.parse(rect);
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: x + width / 2, y: y + height / 2, button: 'left', clickCount: 1 });
  }
  await page.wait_for(`${card('10001')}.querySelector('.fav-btn').classList.contains('on')`);
  await page.key(' ');
  await sleep(300);
  assert.ok(await page.eval(`${card('10001')}.querySelector('.fav-btn').classList.contains('on')`), 'still starred');
}));

test('booth input: a typed code + Enter queues it, an unknown code says so; a game controller pauses and skips', () => with_page({}, async (page) => {
  await page.eval(`document.activeElement?.blur()`);
  const start = await page.eval(queue_titles);
  for (const c of '10001') await page.key(c);
  await page.wait_for(`${search_value} === '10001'`);
  await page.key('Enter');
  await page.wait_for(`${search_value} === ''`);
  await page.wait_for(`document.querySelector('.auto-dj-toast')?.textContent.includes('Queued 10001')`);
  assert.deepEqual(await page.eval(queue_titles), [...start, 'รักแล้วยอมได้']);
  await page.eval(`document.activeElement?.blur()`);
  for (const c of '89999') await page.key(c);
  await page.key('Enter');
  await page.wait_for(`document.querySelector('.auto-dj-toast')?.textContent.includes('No song with code 89999')`);
  assert.equal(await page.eval(search_value), '89999', 'kept so it can be corrected');
  // Notices close themselves (6 s) instead of sitting over the search box until someone clicks ✕
  await page.wait_for(`!document.querySelector('.auto-dj-toast')`, 9000);
  await page.key('Escape');

  // A standard-mapping controller (the Gamepad API cannot be driven from CDP, so the page's pad list is stubbed)
  // Browsers poll pads (and run animation frames) only in the visible tab
  await page.send('Page.bringToFront');
  await page.wait_for(`document.visibilityState === 'visible'`);
  await page.eval(`(() => {
    const buttons = Array.from({ length: 17 }, () => ({ pressed: false }));
    window.__pad = { index: 0, connected: true, mapping: 'standard', buttons };
    window.__polls = 0;
    navigator.getGamepads = () => { window.__polls += 1; return [window.__pad]; };
    window.dispatchEvent(new Event('gamepadconnected'));
  })()`);
  // A button already down on the first poll counts as held, not pressed: start pressing once polling runs
  await page.wait_for(`window.__polls > 1`);
  const press = async (i) => {
    await page.eval(`window.__pad.buttons[${i}].pressed = true`);
    await sleep(100);
    await page.eval(`window.__pad.buttons[${i}].pressed = false`);
    await sleep(100);
  };
  const paused = `window.KtvSync.debug().paused`;
  const was_paused = await page.eval(paused);
  await press(0);
  await page.wait_for(`${paused} === ${!was_paused}`);
  const before = await page.eval(now_title);
  await press(9);
  await page.wait_for(`${now_title} !== ${JSON.stringify(before)}`);
}));

test('stem mixer: Settings links the page; it waits for the helper, sends a dropped file, and mixes the stems (solo, play, A-B loop, half speed, download, duet turns)', () => with_page({}, async (page) => {
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`document.querySelector('a.stem-mixer-link')?.getAttribute('href') === '/stems.html'`);
  // Chrome asks the user before a website reaches a loopback address (Local Network Access). Refused, the page
  // says how to allow it; headless cannot answer the prompt, so the test then grants it.
  const origin = new URL(app_url).origin;
  const { targetInfo: { browserContextId } } = await page.send('Target.getTargetInfo', {});
  const loopback = (setting) => page.send('Browser.setPermission', { origin, browserContextId, permission: { name: 'loopback-network' }, setting });
  await loopback('denied');
  await page.send('Page.navigate', { url: new URL('/stems.html', app_url).href });
  await page.wait_for(`document.getElementById('helper')?.dataset.state === 'missing' && !document.getElementById('refused').hidden`);
  assert.equal(await page.eval(`document.getElementById('file').disabled`), true, 'no file until the helper runs');
  await loopback('granted');
  await page.wait_for(`document.getElementById('refused').hidden`, 8000);
  const helper = await fake_stems_helper(origin);
  try {
    await page.wait_for(`document.getElementById('helper').dataset.state === 'ready'`, 8000);
    await page.eval(`(() => {
      const dt = new DataTransfer();
      dt.items.add(new File(['fake song bytes'], 'My Song.mp3', { type: 'audio/mpeg' }));
      document.getElementById('drop').dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }));
    })()`);
    await page.wait_for(`!document.getElementById('mixer').hidden || !document.getElementById('error').hidden`);
    assert.equal(await page.eval(`document.getElementById('error').textContent`), '');
    assert.deepEqual(helper.seen.uploads, ['fake song bytes']);
    assert.equal(await page.eval(`getComputedStyle(document.getElementById('progress_row')).display`), 'none', 'progress gone once loaded');
    assert.equal(await page.eval(`document.getElementById('song_name').textContent`), 'My Song.mp3');
    const shown = `[...document.querySelectorAll('.stem')].filter((r) => !r.hidden)`;
    assert.deepEqual(await page.eval(`${shown}.map((r) => r.querySelector('.name').textContent)`), ['Lead vocal', 'Backing vocals', 'Drums', 'Bass', 'Other (guitars, keys…)']);
    assert.equal(await page.eval(`document.getElementById('time').textContent`), '0:00 / 0:02');
    // Solo the backing: the other two go quiet
    await page.eval(`${shown}[1].querySelectorAll('button')[1].click()`);
    assert.deepEqual(await page.eval(`${shown}.map((r) => r.classList.contains('silent'))`), [true, false, true, true, true]);
    await page.eval(`${shown}[1].querySelectorAll('button')[1].click()`); // solo off again
    await page.tap('#play');
    await page.wait_for(`document.getElementById('play').textContent === '⏸ Pause'`);
    await sleep(700);
    await page.eval(`document.getElementById('set_a').click()`);
    await sleep(500);
    await page.eval(`document.getElementById('set_b').click()`);
    await page.wait_for(`!document.getElementById('loop').disabled`);
    await page.eval(`document.getElementById('loop').click()`);
    assert.equal(await page.eval(`document.getElementById('loop').getAttribute('aria-pressed')`), 'true');
    assert.match(await page.eval(`document.getElementById('loop_text').textContent`), /^0:00 – 0:01$/);
    await sleep(1500);
    assert.equal(await page.eval(`document.getElementById('play').textContent`), '⏸ Pause', 'still looping past the song end');
    await page.eval(`${shown}.forEach((r) => r.querySelector('.download').click())`);
    assert.ok(await page.eval(`${shown}.every((r) => r.querySelector('.download').href.startsWith('blob:') && r.querySelector('.download').download.startsWith('My Song - '))`));
    await page.tap('#play');
    await page.wait_for(`document.getElementById('play').textContent === '▶ Play'`);
    // Half speed (same pitch, stretched in a worker): song time runs at half the listening time
    assert.deepEqual(await page.eval(`[...document.querySelectorAll('#speeds button')].map((b) => b.textContent)`), ['100%', '90%', '80%', '70%', '60%', '50%']);
    await page.eval(`document.getElementById('loop').click()`); // loop off
    await page.eval(`document.getElementById('seek').value = '0'; document.getElementById('seek').dispatchEvent(new Event('input'))`);
    await page.eval(`document.querySelector('#speeds [data-rate="0.5"]').click()`);
    await page.wait_for(`document.querySelector('#speeds [data-rate="0.5"]').getAttribute('aria-pressed') === 'true'`);
    assert.equal(await page.eval(`document.getElementById('time').textContent`), '0:00 / 0:02', 'same song length');
    await page.tap('#play');
    await page.wait_for(`Number(document.getElementById('time').dataset.at) > 0`);
    const [t0, s0] = [Date.now(), Number(await page.eval(`document.getElementById('time').dataset.at`))];
    await sleep(1000);
    const [t1, s1] = [Date.now(), Number(await page.eval(`document.getElementById('time').dataset.at`))];
    const pace = (s1 - s0) / ((t1 - t0) / 1000);
    assert.ok(pace > 0.35 && pace < 0.65, `song time at ${pace.toFixed(2)}x`);
    await page.tap('#play');
    // Key: two half steps up (a button, then the ] key) at the same half speed, then back to the original key
    assert.equal(await page.eval(`document.getElementById('key_text').textContent`), 'Original key');
    await page.eval(`document.getElementById('key_up').click()`);
    await page.key(']');
    await page.wait_for(`document.getElementById('key_text').dataset.semitones === '2'`);
    assert.equal(await page.eval(`document.getElementById('key_text').textContent`), '+2');
    assert.equal(await page.eval(`document.querySelector('#speeds [data-rate="0.5"]').getAttribute('aria-pressed')`), 'true', 'speed kept');
    assert.equal(await page.eval(`document.getElementById('time').textContent`), '0:00 / 0:02', 'same song length');
    await page.eval(`document.getElementById('key_reset').click()`);
    await page.wait_for(`document.getElementById('key_text').dataset.semitones === '0'`);
    // Save the mix as heard (Rust in the worker): the whole song at half speed, 16-bit stereo, so 4 s of samples
    await page.eval(`document.getElementById('save_wav').click()`);
    await page.wait_for(`document.getElementById('save_text').textContent.startsWith('Saved')`);
    assert.match(await page.eval(`document.getElementById('save_text').textContent`), /^Saved My Song - mix \(50%\)\.wav \(0\.\d MB\)$/);
    const wav_bytes = Number(await page.eval(`document.getElementById('save_text').dataset.bytes`));
    assert.ok(wav_bytes > 44 + 4 * 4 * 44100 * 0.99 && wav_bytes < 44 + 4 * 4 * 48000 * 1.01, `wav ${wav_bytes}`);
    await page.eval(`document.getElementById('save_flac').click()`);
    await page.wait_for(`document.getElementById('save_text').textContent.includes('.flac')`);
    const flac_bytes = Number(await page.eval(`document.getElementById('save_text').dataset.bytes`));
    assert.ok(flac_bytes > 1000 && flac_bytes < wav_bytes, `flac ${flac_bytes}, wav ${wav_bytes}`);
    // Duet: singer 2 takes over from 1 s (key 2 while paused there), the lead row splits in two, and a click on the
    // lane gives the turn back; the turns are kept for this song on this device
    await page.eval(`document.getElementById('seek').value = '0.5'; document.getElementById('seek').dispatchEvent(new Event('input'))`);
    await page.key('2');
    await page.wait_for(`${shown}.length === 6`);
    assert.deepEqual(await page.eval(`${shown}.slice(0, 2).map((r) => r.querySelector('.name').textContent)`), ['Lead – singer 1', 'Lead – singer 2']);
    assert.deepEqual(await page.eval(`Object.values(JSON.parse(localStorage.getItem('ktv.stems.duet.v1')))[0]`), [{ at: 0, singer: 1 }, { at: 1, singer: 2 }]);
    // Singer 2's part is silent before the turn and carries the lead after it
    const levels = await page.eval(`(() => {
      const r = ${shown}[1];
      return [r.peaks[100], r.peaks[500], ${shown}[0].peaks[100], ${shown}[0].peaks[500]];
    })()`);
    assert.ok(levels[0] === 0 && levels[1] > 0.2 && levels[2] > 0.2 && levels[3] === 0, JSON.stringify(levels));
    await page.eval(`(() => {
      const lane = document.getElementById('duet_lane').getBoundingClientRect();
      document.getElementById('duet_lane').dispatchEvent(new MouseEvent('click', { clientX: lane.left + lane.width * 0.9, clientY: lane.top + 5 }));
    })()`);
    await page.wait_for(`${shown}.length === 5`);
    assert.equal(await page.eval(`${shown}[0].querySelector('.name').textContent`), 'Lead vocal');
    // Guitar and piano too, offered because the helper has the model: two more rows
    await page.wait_for(`!document.getElementById('guitar_piano_row').hidden`);
    await page.eval(`document.getElementById('guitar_piano').click()`);
    await page.eval(`(() => {
      const dt = new DataTransfer();
      dt.items.add(new File(['second song'], 'Band.mp3', { type: 'audio/mpeg' }));
      document.getElementById('drop').dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true }));
    })()`);
    await page.wait_for(`document.getElementById('song_name').textContent === 'Band.mp3' || !document.getElementById('error').hidden`);
    assert.equal(await page.eval(`document.getElementById('error').textContent`), '');
    assert.deepEqual(helper.seen.jobs.map((j) => j.guitar_piano), [false, true]);
    assert.deepEqual(await page.eval(`${shown}.map((r) => r.querySelector('.name').textContent)`), ['Lead vocal', 'Backing vocals', 'Drums', 'Bass', 'Guitar', 'Piano', 'Other (keys, strings, synths…)']);
    assert.deepEqual([...helper.seen.origins], [origin], 'only the page called the helper');
  } finally {
    await helper.close();
  }
}));

test('privacy: the note is served, and Clear my data (two taps) resets this device', () => with_page({}, async (page) => {
  assert.match(await page.eval(`fetch('/privacy.html').then((r) => r.status + ' ' + r.headers.get('content-type'))`), /^200 text\/html/);
  await page.eval(`document.querySelectorAll('.fav-btn')[0].click()`);
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close').click()`);
  await page.wait_for(`JSON.parse(localStorage.getItem('ktv.picks.v1') || '{}').favourites?.length === 1`);
  await page.eval(`localStorage.setItem('_ktv_seek_lead', '0.25'); localStorage.setItem('other.site', 'keep')`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  const clear = `[...document.querySelectorAll('.clear-data-row button')]`;
  await page.wait_for(`${clear}.length === 1`);
  await page.eval(`${clear}[0].click()`);
  await page.wait_for(`${clear}[0].textContent === 'Tap again to clear everything'`);
  assert.ok(await page.eval(`!!localStorage.getItem('ktv.picks.v1')`), 'first tap only asks');
  await page.eval(`${clear}[0].click()`);
  await sleep(300);
  await page.wait_for(`!!document.querySelector('.ktv-app-wrapper')`);
  await page.wait_for(`!!document.querySelector('.shortcut-help')`);
  assert.equal(await page.eval(`document.querySelectorAll('.fav-btn.on').length`), 0, 'favourites gone');
  assert.equal(await page.eval(`localStorage.getItem('_ktv_seek_lead')`), null);
  assert.equal(await page.eval(`localStorage.getItem('other.site')`), 'keep', 'other keys untouched');
}));

test('installable: manifest parses, icons load, Chrome reports no installability errors', () => with_page({}, async (page) => {
  const manifest = await page.send('Page.getAppManifest');
  assert.deepEqual(manifest.errors, [], 'manifest parse errors');
  const parsed = JSON.parse(manifest.data);
  assert.equal(parsed.display, 'standalone');
  for (const icon of parsed.icons) {
    assert.equal(await page.eval(`fetch(${JSON.stringify(icon.src)}).then((r) => r.status + ' ' + r.headers.get('content-type'))`), '200 image/png', icon.src);
  }
  const { installabilityErrors } = await page.send('Page.getInstallabilityErrors');
  // Each test runs in a fresh (incognito-like) browser context, where Chrome never offers install
  assert.deepEqual(installabilityErrors.map((e) => e.errorId).filter((id) => id !== 'in-incognito'), []);
}));

test('desktop: player and songbook side by side in one screen (no page scroll)', () => with_page({ width: 1280, height: 800 }, async (page) => {
  assert.equal(await page.eval(`getComputedStyle(document.querySelector('.ktv-split-stage')).display`), 'grid');
  assert.equal(await page.eval(`document.documentElement.scrollHeight <= innerHeight`), true);
  const [player, songbook] = JSON.parse(await page.eval(`JSON.stringify(['.stage-player-side', '.stage-control-side'].map((s) => document.querySelector(s).getBoundingClientRect().left))`));
  assert.ok(songbook > player + 400, 'songbook column to the right of the player');
}));

test('TV mode: toggle is remembered, shows Up next, still fits one 1080p screen', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'TV').click()`);
  await page.wait_for(`document.querySelector('.ktv-app-wrapper').classList.contains('tv-mode')`);
  assert.equal(await page.eval(`document.querySelectorAll('.up-next-item').length`), 3);
  assert.equal(await page.eval(`document.documentElement.scrollHeight <= innerHeight`), true, 'fits the screen');
  assert.equal(await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].filter((b) => b.getBoundingClientRect().bottom > innerHeight).length`), 0, 'controls on screen');
  await page.reload();
  await page.wait_for(`document.querySelector('.ktv-app-wrapper').classList.contains('tv-mode')`);
}));

// A real devnet USDC transfer (0.001 USDC to `tip_wallet`, with a memo). The mock RPC replays it for each "payment":
// its first account key becomes the paid reference, and the memo and amount are set per payment.
const tip_tx = JSON.parse(readFileSync(new URL('../fixtures/tip/devnet_usdc_transfer_with_memo.json', import.meta.url)));
const tip_wallet = '75AjMdh7Gn1TLigfze541AVJGJ4TyqBEaRZk3pozfBza';

/** 32-bit float stereo WAV of a sine, like the helper's stems. */
function float_wav(hz, secs = 2, rate = 44100) {
  const frames = secs * rate;
  const out = Buffer.alloc(44 + frames * 8);
  out.write('RIFF', 0); out.writeUInt32LE(36 + frames * 8, 4); out.write('WAVE', 8);
  out.write('fmt ', 12); out.writeUInt32LE(16, 16); out.writeUInt16LE(3, 20); out.writeUInt16LE(2, 22);
  out.writeUInt32LE(rate, 24); out.writeUInt32LE(rate * 8, 28); out.writeUInt16LE(8, 32); out.writeUInt16LE(32, 34);
  out.write('data', 36); out.writeUInt32LE(frames * 8, 40);
  for (let i = 0; i < frames; i++) {
    const v = Math.sin((2 * Math.PI * hz * i) / rate) * 0.3;
    out.writeFloatLE(v, 44 + i * 8);
    out.writeFloatLE(v, 48 + i * 8);
  }
  return out;
}

/** Stand-in for `stems serve --guitar-piano` on its real port: same routes and CORS, answers only the app's origin.
 *  A job runs through queued -> voices -> lead -> drums -> bass -> done, one step per poll (with `?guitar_piano=1`:
 *  queued -> voices -> lead -> guitar -> done, and guitar and piano among the files). */
async function fake_stems_helper(origin) {
  const seen = { uploads: [], origins: new Set(), jobs: [] };
  let polls = 0;
  const running = (names) => [{ state: 'queued' }, ...names.map((step) => ({ state: 'running', step, done: 6, total: 6 }))];
  const wavs = Object.fromEntries(['lead', 'backing', 'drums', 'bass', 'guitar', 'piano', 'other'].map((name, i) => [`${name}.wav`, float_wav(220 * (i + 1))]));
  const quick = Object.keys(wavs).filter((f) => !['guitar.wav', 'piano.wav'].includes(f));
  const server = createServer((req, res) => {
    seen.origins.add(req.headers.origin);
    if (req.headers.origin !== origin) return res.writeHead(403).end();
    res.setHeader('Access-Control-Allow-Origin', origin);
    res.setHeader('Access-Control-Allow-Private-Network', 'true');
    res.setHeader('Access-Control-Allow-Methods', 'GET, POST, OPTIONS');
    res.setHeader('Access-Control-Allow-Headers', 'Content-Type');
    const id = seen.jobs.length;
    const job = seen.jobs[id - 1];
    const file = req.url.match(new RegExp(`^/jobs/${id}/(\\w+\\.wav)$`))?.[1];
    if (req.method === 'OPTIONS') return res.writeHead(204).end();
    if (req.url === '/health') return res.end(JSON.stringify({ stems: '0.1.0', guitar_piano: true }));
    if (req.method === 'POST' && req.url.startsWith('/jobs')) {
      const chunks = [];
      req.on('data', (c) => chunks.push(c));
      req.on('end', () => {
        seen.uploads.push(Buffer.concat(chunks).toString());
        const guitar_piano = req.url === '/jobs?guitar_piano=1';
        seen.jobs.push({ guitar_piano, steps: running(guitar_piano ? ['voices', 'lead', 'guitar'] : ['voices', 'lead', 'drums', 'bass']) });
        polls = 0;
        res.writeHead(202).end(JSON.stringify({ id: seen.jobs.length }));
      });
      return;
    }
    if (job && req.url === `/jobs/${id}`) {
      return res.end(JSON.stringify(job.steps[polls++] ?? { state: 'done', secs: 2, files: job.guitar_piano ? Object.keys(wavs) : quick }));
    }
    if (file && (job.guitar_piano ? Object.keys(wavs) : quick).includes(file)) {
      return res.writeHead(200, { 'Content-Type': 'audio/wav' }).end(wavs[file]);
    }
    res.writeHead(404).end();
  });
  await new Promise((done, fail) => server.once('error', fail).listen(7878, '127.0.0.1', done));
  // The browser keeps its connections open: drop them, or close() waits for ever
  return { seen, close: () => new Promise((done) => { server.close(done); server.closeAllConnections(); }) };
}

/** Mock devnet RPC: nothing is paid until `pay(reference, { signature, memo, amount })`. `calls`: methods asked. */
async function mock_devnet(page) {
  const payments = new Map(); // signature -> payment
  const calls = [];
  await page.mock_json('https://api.devnet.solana.com*', (request) => {
    const call = JSON.parse(request.postData);
    calls.push(call.method);
    switch (call.method) {
      case 'getSignaturesForAddress': {
        const paid = [...payments].filter(([, p]) => p.reference === call.params[0]);
        return { jsonrpc: '2.0', id: call.id, result: paid.map(([signature]) => ({ signature, err: null })) };
      }
      case 'getTransaction': {
        const { reference, memo, amount } = payments.get(call.params[0]);
        const tx = structuredClone(tip_tx);
        tx.result.transaction.message.accountKeys[0].pubkey = reference;
        tx.result.transaction.message.instructions.find((ix) => ix.program === 'spl-memo').parsed = memo;
        const pre = tx.result.meta.preTokenBalances.find((b) => b.owner === tip_wallet).uiTokenAmount.amount;
        tx.result.meta.postTokenBalances.find((b) => b.owner === tip_wallet).uiTokenAmount.amount = String(BigInt(pre) + BigInt(amount));
        return tx;
      }
      default:
        return { jsonrpc: '2.0', id: call.id, error: { code: -32601, message: 'not mocked' } };
    }
  });
  return { calls, pay: (reference, { signature, memo, amount }) => payments.set(signature, { reference, memo, amount }) };
}

const set_tip_wallet = async (page, wallet) => {
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.getElementById('tip_wallet')`);
  await page.eval(`(() => { const i = document.getElementById('tip_wallet'); i.value = ${JSON.stringify(wallet)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
};

test('tip QR: a wallet in Settings shows a Solana Pay code under the player that decodes to the link, fits TV and desktop; a tip on-chain shows under it', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  const wallet = tip_wallet;
  const rpc = await mock_devnet(page);
  assert.equal(await page.eval(`document.querySelectorAll('.tip-strip').length`), 0, 'off until a wallet is set');
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close').click()`);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.getElementById('tip_wallet')`);
  await page.eval(`(() => { const i = document.getElementById('tip_wallet'); i.value = 'not a wallet'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await sleep(200);
  assert.equal(await page.eval(`document.querySelectorAll('.tip-strip').length`), 0, 'an invalid address shows no code');
  await page.eval(`(() => { const i = document.getElementById('tip_wallet'); i.value = ' ${wallet} '; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await page.wait_for(`!!document.querySelector('.tip-qr')`);
  const href = await page.eval(`document.querySelector('.tip-qr-link').getAttribute('href')`);
  assert.match(href, new RegExp(`^solana:${wallet}\\?spl-token=4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU&reference=[1-9A-HJ-NP-Za-km-z]{43,44}&label=[^&]+&message=Tip%20%23\\d+&memo=ktv%3A\\d+$`), 'devnet USDC by default');
  // The code itself decodes to the same link (BarcodeDetector exists on macOS / Android / ChromeOS Chrome, not Linux)
  const decoded = await page.eval(`(async () => {
    if (!('BarcodeDetector' in window)) return null;
    const svg = new XMLSerializer().serializeToString(document.querySelector('.tip-qr'));
    const img = new Image();
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 600;
    canvas.getContext('2d').drawImage(img, 0, 0, 600, 600);
    const [code] = await new BarcodeDetector({ formats: ['qr_code'] }).detect(canvas);
    return code?.rawValue ?? 'not found';
  })()`);
  if (decoded !== null) assert.equal(decoded, href, 'QR decodes to the Solana Pay link');
  // S2: a guest pays; the booth finds it on-chain by the song's reference and shows it
  assert.equal(await page.eval(`document.querySelector('.tip-received').textContent`), '', 'no tip yet');
  const song_reference = new URL(href.replace('solana:', 'https://x/')).searchParams.get('reference');
  rpc.pay(song_reference, { signature: 'song-tip-1', memo: 'ktv:00001', amount: 1000 });
  await page.wait_for(`document.querySelector('.tip-received').textContent === '✓ Tip received: 0.001 USDC'`, 20000);
  assert.ok(rpc.calls.includes('getTransaction'));
  assert.match(await page.eval(`document.querySelector('.tip-toast').textContent`), /Garland for the singer! \+0\.001 USDC/);
  assert.equal(await page.eval(`document.querySelector('.tip-received').getAttribute('role')`), 'status');
  // A new song gets a new reference (each tip is matched to the song it was for)
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`);
  await page.wait_for(`document.querySelector('.tip-qr-link')?.getAttribute('href') !== ${JSON.stringify(href)}`);
  assert.equal(await page.eval(`document.querySelector('.tip-received').textContent`), '', 'tips belong to the song they were for');
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'TV').click()`);
  await page.wait_for(`document.querySelector('.ktv-app-wrapper').classList.contains('tv-mode')`);
  assert.equal(await page.eval(`document.documentElement.scrollHeight <= innerHeight`), true, 'TV mode still fits 1080p');
  assert.equal(await page.eval(`[...document.querySelectorAll('.player-main-controls-row button, .tip-qr')].filter((b) => b.getBoundingClientRect().bottom > innerHeight).length`), 0, 'controls and code on screen');
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'TV').click()`);
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await sleep(300);
  assert.equal(await page.eval(`document.documentElement.scrollHeight <= innerHeight`), true, 'desktop 1280x800 still fits');
}));

test('tip request: the room QR opens the phone page; a paid request plays next as ★ TIP with a garland, once', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  const rpc = await mock_devnet(page);
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close').click()`);
  await set_tip_wallet(page, tip_wallet);
  await page.wait_for(`!!document.querySelector('.tip-request-qr')`);
  const request_page = await page.eval(`document.querySelector('.tip-request').href`);
  assert.ok(request_page.startsWith(`${await page.eval('location.origin')}/request#to=${tip_wallet}&c=devnet&ref=`), request_page);
  const room_reference = new URLSearchParams(new URL(request_page).hash.slice(1)).get('ref');
  assert.equal(await page.eval(`document.documentElement.scrollHeight <= innerHeight`), true, 'both QRs fit 1080p');

  // A guest pays 1 USDC with the request memo for a catalog song
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Songbook').click()`);
  await page.wait_for(`document.querySelectorAll('.song-code-tag').length > 0`);
  const code = (await page.eval(`[...document.querySelectorAll('.song-code-tag')].at(-1).textContent`)).replace('#', '');
  rpc.pay(room_reference, { signature: 'request-1', memo: `ktv:req:${code}`, amount: 1_000_000 });
  await page.wait_for(`document.querySelector('.tip-toast')?.textContent.includes('★ TIP 1.00 USDC')`, 20000);
  assert.match(await page.eval(`document.querySelector('.tip-toast').textContent`), /plays next/);
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent.startsWith('Queue')).click()`);
  await page.wait_for(`!!document.querySelector('.queue-item-card .tip-badge')`);
  assert.equal(await page.eval(`document.querySelector('.queue-item-card .item-code').textContent`), `#${code}★ TIP`, 'first in the queue');
  // The next polls see the same signature again: it is not queued twice
  await page.click('.tip-toast .toast-close-btn');
  await sleep(6000);
  assert.equal(await page.eval(`document.querySelectorAll('.queue-item-card .tip-badge').length`), 1, 'acted on once');
  assert.equal(await page.eval(`!!document.querySelector('.tip-toast')`), false, 'no second toast');

  // The phone page builds the Solana Pay link for that room
  await page.send('Page.navigate', { url: request_page });
  await page.wait_for(`document.getElementById('form')?.hidden === false`);
  assert.equal(await page.eval(`document.getElementById('pay').getAttribute('aria-disabled')`), 'true', 'no code yet');
  await page.eval(`(() => { const i = document.getElementById('code'); i.value = '${code}x'; i.dispatchEvent(new Event('input')); })()`);
  await page.eval(`[...document.querySelectorAll('.amounts button')].find((b) => b.textContent === '2').click()`);
  assert.equal(await page.eval(`document.getElementById('pay').getAttribute('href')`),
    `solana:${tip_wallet}?amount=2&spl-token=4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU&reference=${room_reference}`
    + `&label=${encodeURIComponent('VIP ROOM 07')}&message=Request%20%23${code}&memo=ktv%3Areq%3A${code}`);
  assert.equal(await page.eval(`document.getElementById('test_badge').hidden`), false, 'devnet is marked');
  // Or find the song by name: the index loads on first search, with the booth's codes
  await page.eval(`(() => { const i = document.getElementById('song_search'); i.value = 'รักไมไหวแลว'; i.dispatchEvent(new Event('input')); })()`);
  await page.wait_for(`document.querySelectorAll('#results button').length > 0`);
  assert.match(await page.eval(`document.querySelector('#results button').textContent`), /^10004รักไม่ไหวแล้วโว้ย/);
  await page.eval(`document.querySelector('#results button').click()`);
  assert.equal(await page.eval(`document.getElementById('code').value`), '10004');
  assert.match(await page.eval(`document.getElementById('pay').getAttribute('href')`), /&memo=ktv%3Areq%3A10004$/);
  assert.equal(await page.eval(`document.querySelectorAll('#results li').length`), 0, 'results close on pick');
  await page.eval(`document.getElementById('hits').click()`);
  await page.wait_for(`document.querySelectorAll('#results button').length === 100`);
  const hit = await page.eval(`(() => { const b = document.querySelector('#results button'); b.click(); return b.querySelector('.code').textContent; })()`);
  assert.match(await page.eval(`document.getElementById('pay').getAttribute('href')`), new RegExp(`&memo=ktv%3Areq%3A${hit}$`));
}));

test('MC voice + mic: while the MC talks the mic scores nothing (its voice is not singing), then listens again', () => with_page({ fake_mic: true }, async (page) => {
  await page.wait_for(`!!localStorage.getItem('ktv.settings.v1')`);
  await page.eval(`(() => { const s = JSON.parse(localStorage.getItem('ktv.settings.v1')); s.mc_voice = 'english'; localStorage.setItem('ktv.settings.v1', JSON.stringify(s)); })()`);
  await page.reload();
  // The MC "talks" while window.__talking is set (headless Chrome has no voices)
  await page.eval(`(() => { window.__talking = true; Object.defineProperty(speechSynthesis, 'speaking', { get: () => window.__talking }); })()`);
  await page.eval(`[...document.querySelectorAll('.pitch-meter button')].find((b) => b.textContent.startsWith('Mic')).click()`);
  await page.wait_for(`!!window.__mic_gain`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent === 'Room check…'`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent !== 'Room check…'`, 6000);
  await page.eval(`window.__mic_gain.gain.value = 0.3`);
  await sleep(800);
  assert.equal(await page.eval(`document.querySelector('.pitch-note').textContent`), '—', 'not read while the MC talks');
  await page.eval(`window.__talking = false`);
  await page.wait_for(`document.querySelector('.pitch-note')?.textContent === 'A3'`, 3000);
}));

test('MC voice: off by default; when on, each new song is announced once in the chosen language', () => with_page({}, async (page) => {
  // Record instead of speaking; headless Chrome has no voices, so the test supplies them (network-only at first)
  await page.eval(`(() => {
    const voice = (lang, localService) => Object.defineProperties(Object.create(SpeechSynthesisVoice.prototype), {
      lang: { value: lang }, localService: { value: localService }, name: { value: lang }, voiceURI: { value: lang }, default: { value: false } });
    window.__voices = [voice('en-US', false)];
    window.__local_voices = () => { window.__voices = [voice('en-US', false), voice('th-TH', true), voice('en-US', true)]; };
    speechSynthesis.getVoices = () => window.__voices;
    // The real utterance only takes a real voice; a plain one takes the stub
    window.SpeechSynthesisUtterance = class { constructor(text) { this.text = text; } };
    window.__spoken = [];
    speechSynthesis.speak = (u) => window.__spoken.push({ lang: u.lang, text: u.text, local: u.voice?.localService });
  })()`);
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close').click()`);
  const next_song = `[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Next Song').click()`;
  await page.eval(next_song);
  await sleep(1000);
  assert.deepEqual(await page.eval('window.__spoken'), [], 'silent until chosen');

  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.getElementById('mc_voice')`);
  await page.click('#mc_voice');
  await page.wait_for(`document.getElementById('mc_voice').textContent === 'ไทย'`);
  // No Thai voice on the device: silent, never a network voice
  await page.eval(next_song);
  await sleep(1000);
  assert.deepEqual(await page.eval('window.__spoken'), [], 'no local voice, nothing said');
  await page.eval('window.__local_voices()');
  await page.eval(next_song);
  await page.wait_for('window.__spoken.length === 1');
  const title = await page.eval(`document.querySelector('.now-title').textContent`);
  const [said] = await page.eval('window.__spoken');
  assert.equal(said.lang, 'th-TH');
  assert.equal(said.local, true, 'an on-device voice');
  assert.ok(said.text.includes(title), `"${said.text}" names the song on stage, "${title}"`);
  // A replay is the same song: not announced again
  await page.eval(`[...document.querySelectorAll('.player-main-controls-row button')].find((b) => b.textContent === 'Replay').click()`);
  await sleep(1000);
  assert.equal(await page.eval('window.__spoken.length'), 1, 'replay is not re-announced');

  await page.click('#mc_voice');
  await page.wait_for(`document.getElementById('mc_voice').textContent === 'English'`);
  await page.eval(next_song);
  await page.wait_for('window.__spoken.length === 2');
  assert.equal(await page.eval('window.__spoken[1].lang'), 'en-US');
}));

test('band tip backdrop: a PromptPay number shows a full-screen QR with the band name, remembered after a reload; bad numbers are refused', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  await page.send('Page.navigate', { url: new URL('/tip.html', app_url).href });
  await page.wait_for(`document.title.startsWith('Tip the band') && document.getElementById('show')?.disabled === false`);
  assert.equal(await page.eval(`document.getElementById('board').hidden`), true, 'setup first');
  const fill = (number) => page.eval(`(() => {
    document.getElementById('number').value = ${JSON.stringify(number)};
    document.getElementById('band').value = 'วงทดสอบ';
    document.getElementById('message').value = 'Thank you!';
    document.getElementById('show').click();
  })()`);
  await fill('12345');
  await page.wait_for(`document.getElementById('setup_error').textContent !== ''`);
  assert.equal(await page.eval(`document.getElementById('board').hidden`), true, 'a short number shows no QR');
  await fill('081-234-5678');
  await page.wait_for(`!document.getElementById('board').hidden`);
  assert.equal(await page.eval(`document.getElementById('board_band').textContent`), 'วงทดสอบ');
  assert.equal(await page.eval(`document.getElementById('board_number').textContent`), '···5678');
  const qr = `document.querySelector('#qr svg')`;
  const box = await page.eval(`(() => { const r = ${qr}.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, r.width]; })()`);
  assert.ok(box[0] >= 0 && box[1] >= 0 && box[2] <= 1920 && box[3] <= 1080, `QR on screen: ${box}`);
  assert.ok(box[4] >= 500, `QR big enough to scan from the room: ${box[4]}px`);
  // The code decodes to a PromptPay payload for that number (BarcodeDetector exists on macOS Chrome, not Linux)
  const decoded = await page.eval(`(async () => {
    if (!('BarcodeDetector' in window)) return null;
    const img = new Image();
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(${qr}));
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 600;
    canvas.getContext('2d').drawImage(img, 0, 0, 600, 600);
    const [code] = await new BarcodeDetector({ formats: ['qr_code'] }).detect(canvas);
    return code?.rawValue ?? 'not found';
  })()`);
  if (decoded !== null) assert.match(decoded, /^00020101021129370016A0000006770101110113006681234567858/);
  // The main app's page.reload() waits for its own wrapper; this page has none
  await page.send('Page.reload');
  await sleep(300);
  await page.wait_for(`!document.getElementById('board')?.hidden && !!document.querySelector('#qr svg')`);
  // Offline copy (public/tip_sw.js): every file the backdrop needs is kept, so a reload without network still works
  await page.wait_for(`!document.getElementById('offline').hidden`, 15000);
  const kept = await page.eval(`caches.open('ktv-tip-v1').then((c) => c.keys()).then((k) => k.map((r) => new URL(r.url).pathname).sort())`);
  assert.deepEqual(kept, ['/favicon.ico', '/fonts/kanit-400-latin.woff2', '/fonts/kanit-400-thai.woff2', '/fonts/kanit-700-latin.woff2', '/fonts/kanit-700-thai.woff2', '/tip', '/tip.js', '/tipqr.wasm']);
  // `ready` (the "Saved on this device" line) comes while the worker activates; it takes this page over just after
  // (`clients.claim()`). On a cold prod edge that claim has missed the page once in a while; what matters on stage is
  // the next reload, which always goes through the worker. So: report how it stood, and require the next reload
  const controlled = `navigator.serviceWorker.controller?.scriptURL.endsWith('/tip_sw.js') ?? false`;
  const claimed = await page.wait_for(controlled, 10000).then(() => true, () => false);
  if (!claimed) {
    const state = await page.eval(`navigator.serviceWorker.getRegistration('/tip').then((r) => JSON.stringify({
      controller: navigator.serviceWorker.controller?.state ?? null, active: r?.active?.state ?? null,
      waiting: r?.waiting?.state ?? null, installing: r?.installing?.state ?? null, url: location.pathname }))`);
    console.log(`tip offline copy: the claim missed this page (${state}); reloading once`);
    await page.send('Page.reload');
    await sleep(300);
    await page.wait_for(controlled, 10000).catch(() => assert.fail(`a reload after the copy was kept is not served by it: ${state}`));
  }
  assert.deepEqual(await page.eval(`window.__csp`), [], 'no CSP violations');
  assert.deepEqual(page.errors, []);
}));

test('band tip thank-you: an SCB money-received email posted with the screen key shows the amount on the backdrop once; a wrong key or another email shows nothing', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  await page.send('Page.navigate', { url: new URL('/tip.html', app_url).href });
  await page.wait_for(`document.title.startsWith('Tip the band') && document.getElementById('show')?.disabled === false`);
  await page.eval(`(() => { document.getElementById('number').value = '0812345678'; document.getElementById('show').click(); })()`);
  await page.wait_for(`!document.getElementById('board').hidden && !document.getElementById('live').hidden`, 15000);
  const key = await page.eval(`localStorage.getItem('ktv.tip_key')`);
  assert.match(key, /^[A-Za-z0-9_-]{43}$/);
  assert.ok((await page.eval(`document.getElementById('script').value`)).includes(`const KTV_KEY = '${key}';`), 'the script carries the key');
  const subject = 'SCB Easy App: คุณได้รับเงินผ่านรายการพร้อมเพย์';
  const body = 'เรียน คุณสมมติ ทดสอบ\n\nจาก: KBANK / xxxxxx1234\nจำนวน (บาท): 100.00\nเข้าบัญชี: xxxxxx5678\n';
  const post = (msg) => fetch(new URL('/api/tip', app_url), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(msg) });
  const wrong = await post({ key: 'W'.repeat(43), id: 'e2e-wrong', subject, body });
  assert.deepEqual(await wrong.json(), { shown: 0 }, 'another key reaches no screen');
  assert.equal((await post({ key, id: 'e2e-other', subject: 'SCB Easy App: login', body })).status, 422);
  assert.equal((await post({ key: 'short', id: 'x', subject, body })).status, 400);
  const id = `e2e-${Date.now()}`;
  const answer = await post({ key, id, subject, body });
  assert.deepEqual(await answer.json(), { shown: 1 });
  await page.wait_for(`!document.getElementById('thanks').hidden`, 5000);
  assert.equal(await page.eval(`document.getElementById('thanks_amount').textContent`), '฿100');
  assert.equal(await page.eval(`document.getElementById('thanks_from').textContent`), 'จาก KBANK');
  await sleep(700); // the pop-in animation
  const covers_qr = await page.eval(`(() => { const a = document.querySelector('.thanks-card').getBoundingClientRect(), q = document.getElementById('qr').getBoundingClientRect();
    return !(a.right <= q.left || a.left >= q.right || a.bottom <= q.top || a.top >= q.bottom); })()`);
  assert.equal(covers_qr, false, 'the thank-you never covers the QR: people may be scanning');
  // The same email again (the script retried) is not thanked twice
  await post({ key, id, subject, body });
  await page.wait_for(`document.getElementById('thanks').hidden`, 15000);
  await sleep(1500);
  assert.equal(await page.eval(`document.getElementById('thanks').hidden`), true);
}));

test('band tip names and share link: a payer\'s note names their tip by amount; a note alone shows nothing; a share link sets up another screen with the same key', () => with_page({ width: 1920, height: 1080 }, async (page) => {
  await page.send('Page.navigate', { url: new URL('/tip.html', app_url).href });
  await page.wait_for(`document.title.startsWith('Tip the band') && document.getElementById('show')?.disabled === false`);
  await page.eval(`(() => { localStorage.clear(); })()`);
  await page.send('Page.reload', {});
  await page.wait_for(`document.title.startsWith('Tip the band') && document.getElementById('show')?.disabled === false`);
  await page.eval(`(() => { document.getElementById('number').value = '0812345678'; document.getElementById('band').value = 'วงทดสอบ'; document.getElementById('show').click(); })()`);
  await page.wait_for(`!document.getElementById('board').hidden && !document.getElementById('live').hidden && !!document.querySelector('#note_qr svg')`, 15000);
  const key = await page.eval(`localStorage.getItem('ktv.tip_key')`);
  // The small QR is the payer's page for this screen's room (public), not the key
  const room = await page.eval(`(async () => { const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(${JSON.stringify(key)}));
    return btoa(String.fromCharCode(...new Uint8Array(d))).replace(/\\+/g, '-').replace(/\\//g, '_').slice(0, 22); })()`);
  const qr_box = await page.eval(`(() => { const r = document.getElementById('qr').getBoundingClientRect(), n = document.getElementById('note_qr').getBoundingClientRect();
    return { qr: r.width, note: n.width, below: n.top >= r.bottom, on_screen: n.bottom <= innerHeight }; })()`);
  assert.ok(qr_box.note < qr_box.qr / 3 && qr_box.below && qr_box.on_screen, JSON.stringify(qr_box));
  // A socket that knows only the room id hears nothing
  const eavesdrop = await page.eval(`new Promise((done) => { const ws = new WebSocket(\`\${location.protocol === 'https:' ? 'wss' : 'ws'}://\${location.host}/api/room/${room}?role=board\`);
    ws.onopen = () => ws.send(JSON.stringify({ t: 'hello', key: 'W'.repeat(43) })); ws.onclose = (e) => done(e.code); setTimeout(() => done('open'), 5000); })`);
  assert.equal(eavesdrop, 4003, 'a wrong key is closed');
  const note = (fields) => page.eval(`fetch('/api/tip_note', { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify(${JSON.stringify({ room, message: '', ...fields })}) }).then((r) => r.status)`);
  // The spoken thank-you: what the screen says (a headless browser has no voice to hear)
  await page.eval(`(() => { window.__said = []; speechSynthesis.speak = (u) => { window.__said.push(u.text); setTimeout(() => u.onend?.(), 10); }; })()`);
  assert.equal(await note({ name: '', amount: '100' }), 400);
  assert.equal(await note({ name: 'คุณเอ', amount: '100', message: 'สุขสันต์วันคริสต์มาส' }), 200);
  await sleep(1500);
  assert.equal(await page.eval(`document.getElementById('thanks').hidden`), true, 'a note alone shows nothing');
  const subject = 'SCB Easy App: คุณได้รับเงินผ่านรายการพร้อมเพย์';
  const body = 'จาก: KBANK / xxxxxx1234\nจำนวน (บาท): 100.00\n';
  const bank_tip = () => fetch(new URL('/api/tip', app_url), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ key, id: `e2e-name-${Date.now()}`, subject, body }) });
  assert.deepEqual(await (await bank_tip()).json(), { shown: 1 });
  await page.wait_for(`!document.getElementById('thanks').hidden`, 5000);
  assert.equal(await page.eval(`document.getElementById('thanks_title').textContent`), 'ขอบคุณ คุณเอ 🎉');
  assert.equal(await page.eval(`document.getElementById('thanks_message').textContent`), '“สุขสันต์วันคริสต์มาส”');
  assert.equal(await page.eval(`document.getElementById('thanks_amount').textContent`), '฿100');
  assert.match(await page.eval(`document.getElementById('wall').hidden ? '' : document.getElementById('wall_names').textContent`), /คุณเอ/, 'the thank-you strip');
  assert.deepEqual(await page.eval(`window.__said`), ['ขอบคุณ คุณเอ สำหรับทิป 100 บาท คุณเอ บอกว่า สุขสันต์วันคริสต์มาส']);
  // A scripted click is no real tap, so the hint asks for one; a tap anywhere takes it away
  assert.equal(await page.eval(`document.getElementById('sound_hint').hidden`), false, 'no tap yet: the hint shows');
  await page.eval(`document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))`);
  assert.equal(await page.eval(`document.getElementById('sound_hint').hidden`), true, 'tapped: no hint');
  // A name and message the stage filter stops: the thank-you shows (and says) the amount only
  assert.equal(await note({ name: 'ไอ้เหี้ย', amount: '30', message: 'แอดไลน์ line.me/ti/p/x' }), 200);
  await fetch(new URL('/api/tip', app_url), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ key, id: `e2e-bad-${Date.now()}`, subject, body: 'จาก: KBANK / xxxxxx1234\nจำนวน (บาท): 30.00\n' }) });
  await page.wait_for(`!document.getElementById('thanks').hidden && document.getElementById('thanks_amount').textContent === '฿30'`, 15000);
  assert.equal(await page.eval(`document.getElementById('thanks_title').textContent`), 'ขอบคุณสำหรับทิป 🎉');
  assert.equal(await page.eval(`document.getElementById('thanks_message').hidden`), true);
  assert.equal(await page.eval(`window.__said.at(-1)`), 'ขอบคุณสำหรับทิป 30 บาท');
  assert.doesNotMatch(await page.eval(`document.getElementById('wall_names').textContent`), /เหี้ย/);
  // The payer's page, from the small QR: name and amount, then the amount to pay with a QR that has it filled in,
  // and a status that turns to "on the screen" when the tip arrives
  const note_link = await page.eval(`note_link(location.origin, ${JSON.stringify(room)}, { number: '0812345678', band: 'วงทดสอบ' })`);
  assert.ok(note_link.includes('/tipnote#r=') && note_link.includes('n=0812345678'), note_link);
  await page.send('Page.navigate', { url: note_link });
  // The scripts run after the form is parsed: wait for them (the band name goes into the intro)
  await page.wait_for(`document.getElementById('intro')?.textContent.startsWith('ทิปให้ วงทดสอบ')`);
  await page.eval(`(() => { document.getElementById('name').value = 'บี'; document.querySelector('[data-amount="100"]').click(); document.getElementById('send').click(); })()`);
  await page.wait_for(`!document.getElementById('pay').hidden && document.getElementById('pay_qr').src.startsWith('data:image/png')`, 10000);
  assert.equal(await page.eval(`document.getElementById('pay_amount').textContent`), '฿100');
  assert.equal(await page.eval(`document.getElementById('pay_extra').hidden`), true, 'nobody else on ฿100: no satang');
  assert.match(await page.eval(`document.getElementById('status').textContent`), /รอยอด ฿100 เข้า/);
  // Back to fix the amount: the first one is replaced (so the same payer never gets satang against themselves)
  await page.eval(`document.getElementById('back').click()`);
  await page.wait_for(`!document.getElementById('note_form').hidden`);
  await page.eval(`(() => { document.querySelector('[data-amount="50"]').click(); document.getElementById('send').click(); })()`);
  await page.wait_for(`!document.getElementById('pay').hidden && document.getElementById('pay_amount').textContent === '฿50'`, 10000);
  await page.eval(`document.getElementById('back').click()`);
  await page.eval(`(() => { document.querySelector('[data-amount="100"]').click(); document.getElementById('send').click(); })()`);
  await page.wait_for(`!document.getElementById('pay').hidden && document.getElementById('pay_amount').textContent === '฿100'`, 10000);
  assert.equal(await page.eval(`document.getElementById('pay_extra').hidden`), true, 'its own earlier ฿100 was replaced: no satang');
  assert.equal((await bank_tip()).status, 200);
  await page.wait_for(`document.getElementById('status').classList.contains('shown')`, 12000);
  // Share link: a fresh screen opens it and gets the same backdrop and key, and the link leaves the address bar
  await page.send('Page.navigate', { url: new URL('/tip.html', app_url).href });
  await page.wait_for(`document.title.startsWith('Tip the band') && document.getElementById('show')?.disabled === false && !document.getElementById('board').hidden`, 15000);
  await page.eval(`document.getElementById('edit').click()`);
  await page.eval(`(() => { const d = document.getElementById('share'); d.open = true; d.dispatchEvent(new Event('toggle')); })()`);
  await page.wait_for(`document.getElementById('share_link').value.includes('/tip#setup=') && !!document.querySelector('#share_qr svg')`);
  const link = await page.eval(`document.getElementById('share_link').value`);
  await page.eval(`localStorage.clear()`);
  await page.send('Page.navigate', { url: 'about:blank' });
  await page.send('Page.navigate', { url: link });
  await page.wait_for(`document.title.startsWith('Tip the band') && !document.getElementById('board').hidden`, 15000);
  assert.equal(await page.eval(`localStorage.getItem('ktv.tip_key')`), key, 'same key: the same thank-yous');
  assert.equal(await page.eval(`document.getElementById('board_band').textContent`), 'วงทดสอบ');
  assert.equal(await page.eval(`location.hash`), '', 'the key does not stay in the address bar');
  // After the sound check: "Clear test tips" empties the thank-you names, here and after a reload
  await page.wait_for(`!document.getElementById('wall').hidden && document.getElementById('live').hidden === false`, 10000);
  await page.eval(`document.getElementById('edit').click()`);
  // After the show: the summary lists every tip with its payer's name and message, and the total
  await page.eval(`(() => { const d = document.getElementById('summary'); d.open = true; d.dispatchEvent(new Event('toggle')); })()`);
  await page.wait_for(`document.querySelectorAll('#summary_list li').length >= 2`, 5000);
  const listed = await page.eval(`document.getElementById('summary_list').textContent`);
  assert.ok(listed.includes('คุณเอ') && listed.includes('สุขสันต์วันคริสต์มาส') && listed.includes('บี'), listed);
  assert.match(await page.eval(`document.getElementById('summary_total').textContent`), /฿230 \(3 tips\)/);
  // The Apps Script's nightly email reads the same summary with the key; without it, nothing
  const by_key = (body) => fetch(new URL('/api/tip_summary', app_url), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  const mailed = await (await by_key({ key })).json();
  // The summary keeps what the screen left out: the band decides
  assert.deepEqual(mailed.tips.map((t) => t.name).sort(), ['คุณเอ', 'บี', 'ไอ้เหี้ย'].sort());
  assert.equal(mailed.total, 23000);
  assert.equal((await by_key({ key: 'short' })).status, 400);
  assert.deepEqual((await (await by_key({ key: 'Q'.repeat(43) })).json()).tips, [], 'another key: another (empty) room');
  // One press only arms it (the summary goes too)
  await page.eval(`document.getElementById('clear_tips').click()`);
  await sleep(300);
  assert.equal(await page.eval(`document.getElementById('wall').hidden`), false, 'one press clears nothing');
  await page.eval(`document.getElementById('clear_tips').click()`);
  await page.wait_for(`document.getElementById('wall').hidden && document.querySelectorAll('#summary_list li').length === 0`, 5000);
  await page.send('Page.navigate', { url: new URL('/tip.html', app_url).href });
  await page.wait_for(`!document.getElementById('board').hidden && document.getElementById('live').hidden === false`, 15000);
  await new Promise((resolve) => setTimeout(resolve, 500));
  assert.equal(await page.eval(`document.getElementById('wall').hidden`), true, 'the room forgot the names');
}));

test('booth PromptPay tip: a number in Settings shows a Thai QR under the player that scans to the PromptPay payload; a bad number shows none', () => with_page({ width: 1566, height: 900 }, async (page) => {
  await page.eval(`[...document.querySelectorAll('.shortcut-help button')].find((b) => b.textContent === 'Close')?.click()`);
  assert.equal(await page.eval(`document.querySelectorAll('.promptpay-strip').length`), 0, 'off until a number is set');
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Settings').click()`);
  await page.wait_for(`!!document.getElementById('tip_promptpay')`);
  const type = (value) => page.eval(`(() => { const i = document.getElementById('tip_promptpay'); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await type('12345');
  await sleep(200);
  assert.equal(await page.eval(`document.querySelectorAll('.promptpay-strip').length`), 0, 'a short number shows no QR');
  // One key at a time, as a person types: every partial number must leave the app working (v0.56.0 panicked on "0")
  await type('');
  const number = '080-123-4567';
  for (let end = 1; end <= number.length; end += 1) await type(number.slice(0, end));
  await page.wait_for(`!!document.querySelector('.promptpay-strip .promptpay-qr')`);
  // The app still answers: another tab opens
  await page.eval(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Keypad').click()`);
  await page.wait_for(`[...document.querySelectorAll('.nav-btn')].find((b) => b.textContent === 'Keypad')?.classList.contains('active')`);
  // Under the video, never over it (YouTube embed policy)
  const layout = JSON.parse(await page.eval(`JSON.stringify({ video: document.querySelector('.video-stage').getBoundingClientRect(), strip: document.querySelector('.promptpay-strip').getBoundingClientRect() })`));
  assert.ok(layout.strip.top >= layout.video.bottom - 1, `strip ${layout.strip.top} over video ${layout.video.bottom}`);
  const decoded = await page.eval(`(async () => {
    if (!('BarcodeDetector' in window)) return null;
    const img = new Image();
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(document.querySelector('.promptpay-qr')));
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 600;
    canvas.getContext('2d').drawImage(img, 0, 0, 600, 600);
    const [code] = await new BarcodeDetector({ formats: ['qr_code'] }).detect(canvas);
    return code?.rawValue ?? 'not found';
  })()`);
  if (decoded !== null) assert.equal(decoded, '00020101021129370016A000000677010111011300668012345675802TH530376463046197');
}));

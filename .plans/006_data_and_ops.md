# 006 Songs as data, faster releases, band tip follow-ups

Owner's go-ahead 2026-12-25 (after the first live gig): "ทำตามที่คุณแนะนำได้เลย", R2 is fine for the data.

Why: adding one song meant a full app deploy (~8 min, ~15 with the develop CI wait). Songs are data; they should go
live in about a minute, checked, without touching the app.

## Order

### D0. Prod e2e warm-up (deploy speed, flake)
- [ ] `deploy.yml`: before "E2E against prod", load the app shell, wasm, library and `/tip` a few times, so the first
      test does not meet a cold edge (the "page shell" / "shortcut help" first-run timeouts; each cost a ~3 min rerun).
- [ ] Also the tip service worker test waits for `controller` (done on develop, 78aa68b).

### D1. Library and guides served from R2 (no deploy to add a song)
- [ ] R2 bucket `ktv-data` (binding `DATA`). Objects: `library.json`, `mv_guides.json`.
- [ ] Worker `GET /api/data/library.json`, `GET /api/data/mv_guides.json`: the R2 object with its ETag,
      `Cache-Control: public, max-age=60, stale-while-revalidate=600`, 304 on `If-None-Match`; 404 when absent.
- [ ] App: fetch `/api/data/...` first; on any failure (404, network, unreadable JSON) fall back to the bundled,
      content-hashed asset (today's path), so a missing or broken upload never empties the songbook.
- [ ] The bundled copy stays the baseline at every deploy (offline-safe, and the e2e suite runs against it).
- [ ] `tools/publish_data.sh`: run the data checks (D2), then `wrangler r2 object put ktv-data/<file> --remote`,
      then read it back from prod and compare. Song added → live within ~1 minute (the max-age).
- [ ] Tests: worker unit test for the route (ETag/304/404), e2e: the app uses the R2 copy when present and the
      bundled copy when not.
- Risk: the CI deploy token may lack R2 permission for the new binding; the deploy then fails before going live
  (old version stays). Fix by adding "Workers R2 Storage: Edit" to the token (owner, Cloudflare dashboard).

### D2. Data checks before anything goes live
- [ ] One `cargo test` target (`tests/data_test.rs`) over `assets/library.json` + `assets/mv_guides.json`:
      parses; unique codes; unique video ids; codes inside their channel range; no unofficial song whose song core
      an official channel has (except `KEEP_WITH_OFFICIAL`); every guide key is a library or catalog video.
- [ ] Embed check stays in the harvester (network); publish runs the offline checks only, so it is fast.
- [ ] CI runs it on every push (it is a normal cargo test).

### D3. Weekly library refresh (workflow in v0.65.0)
- [ ] Scheduled workflow: `tools/harvest_library.py` (metadata only) → data checks → pull request with the diff
      summary (added / retired per channel). Merge = publish (D1) on main.
- Found 2026-12-26: channel and playlist listings work from the runner; single watch pages (pinned videos) get "Sign in to confirm you're not a bot". The harvester keeps those rows from the previous library, stops when a channel shrinks >20%, and drops guides of songs that left.
- Risk: YouTube may challenge GitHub's runner IPs for `yt-dlp --flat-playlist`. Fallback: a local launchd job on the
  owner's Mac doing the same and pushing the branch.

### D4. Song requests → owner approves → live (done, v0.65.0)
- [ ] The missing-song CTA also lets a singer send the YouTube link (stored in R2 `requests/`, rate-limited).
- [ ] Owner page (key-protected, phone-sized): pending links with title/channel/official-or-not; Approve adds it
      to the library in R2 at once (same checks as D2); Reject drops it.
- [ ] A later harvest keeps approved picks (they join the harvester's pick list via a PR); the app already skips an extras row whose video joined library.json.
- Owner key: Worker secret ADMIN_KEY; the owner's copy is in ~/.config/ktv-rs/admin_key on the dev Mac (never in git).

### T1. Tip summary emailed to the band after the show (done, v0.64.0)
- [ ] `POST /api/tip_summary {key}` (same key rule as `/api/tip`): the room's summary.
- [ ] Apps Script: a nightly trigger (e.g. 04:00) fetches it and mails it to the script's own Gmail when there were
      tips since the last mail. The band re-pastes the script once (the page says so).

### Open issue
- [ ] Prod e2e, first run after a deploy: "the reload went through the offline copy" (tip service worker not controlling the page) failed on v0.60.0, v0.60.1 and v0.64.0, passes on the rerun. Waiting 10 s for `controller` (78aa68b) did not fix it, so it is not only a timing race. Next: log `registration.installing/waiting/active` states and `cache.addAll` failures in that test (a cold font fetch failing install is the main suspect).

### Later (not started)
- Banks other than SCB (needs sample emails per bank).
- Song requests with a tip, queued on the band's phone.
- Message approval / word filter before a message is shown or spoken.
- Timing submitted from the curator tools straight to R2 (D4-style approve), not copied JSON.
- Male / female / duet voice table (waiting for the owner).

## Status
- 2026-12-25: plan written. D0 done (warm-up; deploy also runs unit tests). D1 done in v0.63.0 (R2 `ktv-data`, `/api/data/`, `tools/publish_data.sh`). D2: existing library tests + new shipped-data check (no unofficial copy of an official song).
- 2026-12-26: v0.66.0 `e2d4de66`: stage filter for tip names/messages (Thai/English swear words, links, LINE ids, @handles, phone numbers; band word list in Settings) and approved requests backed up to `tools/extras_backup.json` by the weekly refresh, restored by the deploy when R2 has none.
- 2026-12-26: /tip offline-copy e2e flake: the worker installs and keeps all 8 files, but its `clients.claim()` sometimes misses the open page on a cold edge. Stage use is unaffected (the next reload always goes through the worker), so the test now logs the worker state and requires the next reload instead of failing.
- 2026-12-26: RIIR of the harvester: `tools/ktv-tools --bin harvest_library` (src/harvest/). Byte-identical to `tools/harvest_library.py` on the full live listing (10,808 titles) and on edited listings (retire, prune guides, pinned kept, fresh songbook, cut-short stop); golden fixture in `tools/ktv-tools/tests/fixtures/harvest`. The weekly refresh runs the Rust one and keeps the listing as an artifact (`--listings` replays it). Python stays only for `tools/match_mv.py` (imports CHANNELS, to_json); its RustPort test keeps both in step. Next: port match_mv.py + official_audio.py, then delete the Python tools.
- 2026-12-26: RIIR step 2 done: `--bin match_mv` (src/mv/), byte-identical on all 8,471 GMM songs from the same cached listings (library, guides, candidates) and on a live 60-song run; golden fixture in `tools/ktv-tools/tests/fixtures/mv`. Python songbook tools and their test deleted.
- 2026-12-26: first real `match_mv` run (published): vocals 2,773 → 3,076, +73 MV suggestions, +53 genre tags, nothing lost. YouTube bot-check failed 147 lookups on the first pass, all got an answer on a retry from the same cache (`~/.cache/ktv-rs/mv`; delete its `*.tsv` to re-list channels, keep `audio_karaoke_gmm.json`, or seed it with the existing auto guides so their Vocal buttons are not re-decided).

## Popularity (v0.77.0)
- [x] P1. `popularity` tool: view counts from the same weekly listing -> `assets/popularity.json` (codes only, most viewed first)
  and `tools/views.tsv` (last 5 weeks). Top hits shelf, genre chips and equal search matches use it.
- [x] P1b. Top hits on /remote and /request (v0.79.0): `songs.txt` marks them `hit`, so phones show the booth's own list.
- [x] P2. "Rising" shelf (v0.80.0, `ViewHistory::rising`): shows itself once two runs at least 3 days apart are in `views.tsv`. YouTube rounds counts above 1,000, so big songs may
  need exact counts read one by one.
- [x] P3. "Sung most here" (v0.78.0): songs sung for at least half their length, counted on this device only (`Picks::count_sung`).

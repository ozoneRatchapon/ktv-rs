# Changelog

User-visible changes per release. Live at https://ktv-rs.solana-thailand.workers.dev (Cloudflare Worker version in brackets).
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [SemVer](https://semver.org/) (0.x: anything may change).

## [0.81.0] - 2026-12-31 (`a129c0de`)
### Added
- **Chords on the band's own phones and tablets** (plan 010): scan the booth's **Phone remote** code and tap **🎸 Chords for the band**. The song on stage comes up with its chords, changes with the queue, and says what is next and in which key. Up to 8 chord screens per booth; they only listen.
- **Tap the bar you hear now**: while a chord sheet follows the player, one tap on a bar tells it where the song is. From there the bars follow the song, through pauses and jumps, with no need to know the second of bar 1. Kept on that device.
### Changed
- A sheet with a tempo but no bar 1 can be played by tempo while following, and the next song still comes up by itself.

## [0.80.0] - 2026-12-31 (`9e100f19`)
### Added
- **Band sheet** (plan 010): **Band sheet ↗** in the medley builder opens every part's chords on one page for a live band, with what changes between the songs (key and speed). Put the whole medley in one key, move a single song, leave sections out, make it bigger or print it. A share link's medley works too: it stays in the address and never reaches the server.
- **Themes** (plan 010): a chord sheet can say what its song is about (falling in love, in love, missing someone, one-sided love, heartbreak, comfort, fun). **Joins well** uses it after speed and key, and says when the story goes on. The owner sets themes in the list on `/chords`.
- **📈 Rising** in the songbook: karaoke whose views grew fastest lately. It appears by itself after the second weekly count.

## [0.79.0] - 2026-12-31 (`187bbf01`)
### Added
- **🔥 Top hits on the phone**: the phone remote and the tip request page list the booth's 100 top hits with one tap, for a guest with no song in mind.

## [0.78.0] - 2026-12-31 (`263444c7`)
### Added
- **🎤 Sung most here** in the songbook: the songs sung most often on this device, with how many times. A song counts once at least half of it was sung; songs Auto-DJ played by itself and parts of a medley do not. Counting starts with this version. Kept on this device only; **Clear my data** removes it.
### Fixed
- **Recently sung** missed a song when another one was started over it with **Play**.

## [0.77.0] - 2026-12-31 (`89bf7898`)
### Added
- **🔥 Top hits** in the songbook: the 100 most viewed karaoke videos, numbered, up to 3 songs per artist. Pick a label to see that label's own list. The order comes from the labels' YouTube view counts and is refreshed with the weekly songbook update; the counts themselves are not shown.
### Changed
- **Search** lists the more viewed song first when several match equally well, also on the phone pages. A closer match still comes first.
- The genre chips list the most viewed songs first.

## [0.76.0] - 2026-12-31 (`d7ee94a5`)
### Added
- **Joins well** in the medley builder (plan 010): under the last part, up to five songs close to it in speed and key, each with the reason ("same key · 4 BPM slower") and **Add**. It knows only songs with a chord sheet, and says so when a speed is unknown.

## [0.75.0] - 2026-12-31 (`6bca1ecd`)
### Added
- **Cheers from phones** (plan 011): guests on the phone remote tap 👏 ❤️ 🔥 for the singer, and the counts show in a strip under the video, also in fullscreen and during the break. Tapping fast never uses up a guest's song requests. The host can turn it off under **Keypad → Phone remote**. **Tonight** and its picture name the most cheered singer.

## [0.74.0] - 2026-12-31 (`996af9ec`)
### Added
- **Tonight** (Queue tab, plan 011): who sang what, with each singer's best score when the mic was on. **Make a picture** draws a summary to save and share, **Copy as text** makes a message for a chat, and **Start over** forgets the songs so far (after a sound check, say). It works without the mic. Songs cut off within half a minute and songs Auto-DJ played by itself are left out. Kept on this device only.

## [0.73.0] - 2026-12-31 (`cb26b4bc`)
### Added
- **A break between songs** (plan 011): when a song ends and another is waiting, the next singer's name and song show under the video with a countdown, so the mic can change hands. **Wait** (or Space) holds it, **Start now** skips it. The spoken MC calls the singer up during the break instead of over the intro. 8 seconds by default; the Queue tab's **Break** button changes it to 10, off or 5. No break inside a medley, after a skip, or when the queue is empty.
### Changed
- The mic does not score between songs.

## [0.72.0] - 2026-12-31 (`9b38a210`)
### Added
- **Singers' names in the queue** (plan 011): a guest types their name once on the phone remote, or the host taps **＋ Singer** on a queue card. The name shows in the queue, TV mode's Up next and under the player, the spoken MC calls the singer up, and a solo score gets the name by itself.
- **Fair turns** (Queue tab, off by default): singers take turns, so one person asking for five songs does not make the others wait for all five. A medley is one turn; tips and "queue next" stay in front.
- **Your songs** on the phone remote: each guest sees how many songs go before theirs and can remove a song or change it for another in the same place. A phone can only change songs it asked for.
- **Favourites on the phone**: ☆ keeps a song on that phone for next time.
### Changed
- Names typed on phones pass through the site's server with the queue and are deleted with it, within a day after the booth closes (privacy page updated).

## [0.71.0] - 2026-12-30 (`47d2b2e9`)
### Added
- **Chord sheets** (`/chords`, plan 010): a song's key, tempo and chords by section, in big type for a music stand or tablet. Move it to any key (chords are respelled for the new key), play it by tempo with a bar counted in, or let it follow the KTV-RS player open in another window of the same browser. **Chord sheet ↗** under the player opens the song's sheet.
- Write a sheet in plain text (`[Verse] x2`, `Am | F | C . . G | %`), tap the tempo, and send it: the owner approves it on **/approve** and every screen has it after a reload, no deploy. With the owner key in the browser it is published at once. A key and a tempo alone are enough. Only chords are accepted, never lyrics.
- The medley builder shows a part's key and tempo from its chord sheet when the song has no chords by ear on this device, so key hints and **Order by key** work on every screen.

## [0.70.1] - 2026-12-30 (`1bd8cc3e`)
### Changed
- Dependency updates (#7, #9, #10, #12, #13): qrcode 0.15.0 (app and tip backdrop), sha2 0.11.3, serde 1.0.230, serde_json 1.0.157, and the pinned GitHub Actions. QR codes are the same as before, module for module (1,598 codes compared, all read back by a separate decoder).

## [0.70.0] - 2026-12-30 (`44dbebef`)
### Added
- **4,875 more songs can be found** (plan 009): songs with an official MV but no karaoke upload yet, from 13 label channels (GMM's six, RS, Smallroom, What The Duck, SpicyDisc, LOVEiS, TERO, BOXX). They are marked **MV · no karaoke yet**, come after karaoke in search and are never picked by Auto-DJ. The singer's voice is on them, and often no lyrics.
- **Ask for karaoke** in the player while such a song plays: the owner sees the most wanted songs on **/approve**, finds a karaoke upload and pastes its link there.

## [0.69.0] - 2026-12-29 (`5e68f715`)
### Added
- **Report video** (plan 008): a button in the player says a video is a copyright problem, does not play, or is the wrong song. The owner sees it on **/approve** and can **Hide** the song from every screen and the phone search (after a reload, no deploy), show it again, or dismiss the report. Hidden songs are backed up to git like approved songs.
- **Terms of use** (`/terms.html`, Thai and English): the app gives no music licence; venues, paid gigs and public events need the rights holders' permission, and YouTube's for its videos.
- 12 new songs from the labels' channels (published to prod as data on 2026-12-29).
### Changed
- The legal text in Settings no longer calls the app "non-commercial" or every use "in compliance with YouTube Terms": it says what is allowed and what is not.
- The privacy note lists what song requests, timings and video reports send.

## [0.68.0] - 2026-12-26 (`fc1f253b`)
### Changed
- **Send this timing** also shows for a song timed on this device for the first time (the Guide Timing Tools with the suggested MV), not only for nudges of an existing Vocal. One person timing it gives every screen the Vocal button, after the owner approves.

## [0.67.1] - 2026-12-26 (`2b9d030a`)
### Fixed
- 0.67.0 was rolled back automatically: its new test sent a report on prod, where the test has no owner key. Same app as 0.67.0.

## [0.67.0] - 2026-12-26 (rolled back)
### Added
- **Send this timing** (plan 007): after nudging a library song's original vocal until it lines up, one tap sends the timing to the owner. **/approve** lists the fixes with a link to each video at the same moment; Approve gives the timing to every screen (after a reload), no deploy. Approved timings are backed up to git like approved songs.
- **303 more GMM songs have the Vocal button** (2,773 → 3,076, auto-timed from official audio, not checked by ear) and 73 more have a suggested MV to line up. Published to prod as data on 2026-12-26, no app release.
### Changed
- The songbook tools are Rust now (`tools/ktv-tools`: `harvest_library`, `match_mv`); the Python versions are gone.
### Fixed
- A `match_mv` run no longer drops the guides of songs it did not check.

## [0.66.0] - 2026-12-26 (`e2d4de66`)
### Added
- **Stage filter** on the band tip screen: a name or message with a swear word (Thai or English), a link, a LINE id, an @handle or a phone number is not shown on the backdrop or spoken; the tip amount still is. Settings has "Words to keep off the screen" for the band's own list (carried by the share link). The after-show summary still lists everything.
- **Approved song requests are backed up into git**: the weekly refresh copies R2 `extras.json` into `tools/extras_backup.json`, and a deploy puts it back if the R2 copy is ever missing.

## [0.65.0] - 2026-12-26 (`e4d24921`)
### Added
- **Song requests** (plan 006 D4): under "Not in the songbook?" a singer pastes a YouTube link and sends it to the owner (a song the songbook already has says where it is instead; a video that cannot be embedded is refused at once). The owner approves on **/approve** (phone-sized, owner key): edit the title and artist, mark it unofficial or not, Approve. It joins the songbook at once with a code from 85001 (a reload on the booth shows it, the phone request page finds it too), no deploy. Reject drops a link; Remove takes an approved song out again. Approved songs live in R2 `extras.json`, which deploys never overwrite.
- **Weekly library refresh** workflow (plan 006 D3): lists the label channels every Monday 03:00, runs the songbook data checks, and pushes a branch for develop with the changes.
### Changed
- The harvester keeps a pinned video it cannot read right now, and stops without writing when a channel comes back much smaller than before (a cut-short listing no longer retires songs).

## [0.64.0] - 2026-12-25 (`687ffe3f`)
### Added
- **Tip summary by email** (plan 006 T1): the band's Apps Script now also mails its Gmail the night's tips every morning at 04:00 Bangkok time (time, amount, name, message, bank, total), only when there are new ones; `mail_summary` can be run by hand too. It reads `POST /api/tip_summary` with the screen key. A script pasted before this release does not mail: paste it again and Run **setup** once.

## [0.63.0] - 2026-12-25 (`61f3670f`)
### Added
- **Songs without an app deploy** (plan 006 D1): the songbook, its original-vocal guides and the phone page's song index are also served from R2 (`/api/data/…`). The app reads that copy first and falls back to the one bundled in its build when it is missing or unreadable, so a bad upload never empties the songbook. `tools/publish_data.sh` checks the data, uploads it and reads it back: a song added is live about a minute later. Every deploy publishes its own copy first.
### Fixed
- Release checks: the deploy run also runs the unit and songbook-data tests (v0.62.0 shipped with a stale unit test because only e2e ran there), and warms prod up before its e2e (first-run timeouts on a fresh deploy).

## [0.62.0] - 2026-12-25 (`06eb02de`)
### Added
- Band backdrop: the thank-you is **said out loud** in Thai through the screen's speakers: "ขอบคุณ คุณเอ สำหรับทิป 100 บาท", then the payer's message when messages are on; just the amount ("ขอบคุณสำหรับทิป 100 บาท") when there is no name. Satang are read too ("100 บาท 37 สตางค์"). The card stays up until the voice is done. Setting **Say the thank-you out loud** (on by default, carried by the share link). A screen opened by a reload shows "แตะจอหนึ่งครั้งเพื่อเปิดเสียงขอบคุณ" until someone taps it, since browsers may not speak before a tap.

## [0.61.1] - 2026-12-25 (`d596e1f2`)
### Added
- ตกหลุมรักรอบที่ล้าน (love u 1m) - Kinkaworn x Bell Warisara (unofficial upload, KaraROCK Project; no label karaoke of it yet), with its official MV as an original-vocal suggestion (to be lined up by ear).
### Changed
- Library 9,549 → 9,550 songs.

## [0.61.0] - 2026-12-25 (`91fb823d`)
### Added
- Band backdrop (`/tip`) setup: **Tips (last 3 days)**, the after-show summary. Every tip the screens were told about, newest first, with time, amount, bank, and the payer's name and message when they left one, plus the total and **Copy the list** (tab-separated, pastes into a sheet). It updates live while open. Kept in the band's room for 3 days, then deleted; only screens holding the key can read it. The payer's page now says the band sees their name, message and tip, kept 3 days.
### Changed
- **Clear test tips** also empties the summary, so it needs two presses.

## [0.60.1] - 2026-12-25 (`50ccc006`)
### Added
- Band backdrop (`/tip`) setup: **Clear test tips** empties the thank-you names on every screen and forgets payers' names still waiting for a tip, for a sound check before the show. (Unmatched names were already forgotten after 15 minutes; the names on screen stayed for a day.)
- ลบไม่ได้ช่วยให้ลืม, the INK WARUNTORN X BILLKIN duet version (unofficial upload), next to the official solo karaoke: kept on purpose, the only song exempt from "official wins".
### Changed
- Library 9,548 → 9,549 songs.

## [0.60.0] - 2026-12-25 (`91ba87a9`)
### Added
- **Unofficial uploads** (the owner's call): fan and MIDI karaoke channels fill in songs no label has an official karaoke of. SINGTHAI +162 and KIA Midi +215, plus single picks from Karaoke ดนตรีต้นฉบับ, จอฟ้าคาราโอเกะ, พัชรมัย แมนเมือง and Like Music Studio. A song that any official channel (or the curated catalog) already has is never taken from them (38 skipped this time); key-shifted copies are skipped too. They carry a yellow **Unofficial** tag. Settings → **Unofficial uploads** turns them all off on a device, and they also appear in the label list as "(unofficial)".
- **Lipta** (official channel): 4 karaoke songs.
- Original-vocal suggestion for ไอติม (Skibidi) - JUEPAK, its official MV. It still needs lining up by ear in the timing tools before singers can switch to it.
### Changed
- Library 9,163 → 9,548 songs.

## [0.59.1] - 2026-12-25 (`524b3d19`)
### Changed
- Tip name page, clearer: one form ("ส่งชื่อ", before or after paying), then a status at the top ("⏳ รอยอด ฿100 เข้า…" → "✓ ชื่อคุณขึ้นจอแล้ว") and two plain lines: not paid yet, scan the big stage QR and pay this amount; paid already, nothing to do. The QR with the amount filled in is folded under "หรือใช้ QR ในมือถือนี้". Its **Save the picture** button opens the phone's share sheet (on an iPhone, "Save Image" puts it straight in Photos), or says to press and hold the picture where sharing files is not possible. No more file download into the browser.
- **← Change name or amount** goes back to the form; sending again replaces the earlier name, so it no longer holds that amount.
- The backdrop's small QR now reads "อยากให้ชื่อขึ้นจอ? 📷 สแกนด้วยกล้อง" (scan with the camera, not the bank app).
### Fixed
- Guests on the same venue Wi-Fi share one internet address, so the old limit of one name per address every 15 seconds would have refused friends sending names together. Now one address may send 4 names at once, then one every 10 seconds, and a room 20 at once, then one every 3 seconds.

## [0.59.0] - 2026-12-25 (`522cc958`)
### Added
- Tip backdrop, **name first, then pay**: the small QR's page asks for a name and a tip (with ฿20 / ฿50 / ฿100 / ฿200 buttons). It answers with the exact amount to pay and a PromptPay QR with that amount filled in, to save and open from the photos in any bank app, or the payer scans the stage QR and types the amount. The amount is what they typed. Only when someone else is paying the same amount at that moment are a few satang added (for example ฿100.37), with a line saying why, so the two payments cannot be mixed up. The page then shows **"✓ ชื่อคุณขึ้นจอแล้ว"** when the screen has thanked them. Paying first and typing the name within 15 minutes still works.
- Tip backdrop **thank-you strip**: the last names thanked ("ขอบคุณ · Thank you: เอ · บี"), kept by the room so a reloaded screen gets them back.
- Tip backdrop **names only** option: hides payers' messages (nobody checks them before they show).
- Songbook **label picker** ("All labels" beside the chips), a **Duets** chip (songs whose artist names a guest or a pair: "x", "ft.", "feat.", "&"), and **search by label** ("smallroom" lists that label's songs after anything that matches a song itself; three letters or more).
- Settings **Labels in the songbook**: hide a label's songs from the songbook and search on this device (a typed code still plays them).
### Changed
- Names and tips are now paired in the room on the server, not on each screen, so every screen shows the same names.

## [0.58.0] - 2026-12-25 (`d92248e1`)
### Added
- Library refresh, 9,057 → 9,163 songs. New uploads from the official channels already in the library: GMM Karaoke +95, Muzik Move +4, Whattheduck +2 (its playlist had stopped being updated, so newer "[Official Karaoke]" uploads on the channel are now added one by one). New official channels: **MEAN** (4 songs, including a female-key version of ตัวแถม) and **Believe Records** (สิงโต นำโชค - อยู่ต่อเลยได้ไหม).
### Removed
- 3 GMM uploads whose owner turned off embedding (they can no longer play here): ไหนว่าจะไม่หลอกกัน (Silly Fools, another upload is still in the library), คนไม่เอาถ่าน (Big Ass), นักเลงเก่า (TaitosmitH). Their keypad codes are retired, never reused.

## [0.57.1] - 2026-12-24 (`279a995d`)
### Fixed
- Release of 0.57.0 (which was rolled back automatically: a new test opened `ws://` from the https site, which browsers refuse; the app itself was fine). Same features as 0.57.0 below.

## [0.57.0] - 2026-12-24 (not deployed: rolled back on a test bug)
### Added
- Tip backdrop **Use on another screen**: a link and QR in the setup form open the same backdrop on another screen with nothing to set up. It carries the same private key, so every screen shows the thank-yous. Give it only to the band; **New key** makes old links stop working. The link is dropped from the address bar once it has been opened.
- Tip backdrop **payer names**: a small second QR inside the card ("โอนแล้ว? สแกนใส่ชื่อขึ้นจอ") opens a page where the payer types their name, the amount and a short message. When a tip of that amount arrives within 15 minutes, before or after the note, the thank-you says "ขอบคุณ คุณ<name> 🎉" with the message. A note alone never shows, so only a real payment puts text on the screen. Names and messages are cleaned and capped, notes are rate-limited, and nothing is stored. It can be turned off in the setup form.
- A search with nothing close offers **Find it on YouTube ↗** (a search for the words plus "karaoke") and **Add URL**.
### Changed
- Fullscreen: after 3 seconds without a mouse move, the controls fold away so the video gets the whole screen except a thin **▲ Controls** strip. Moving the mouse onto the strip, or a tap, brings them back. Nothing is drawn over the YouTube player.
- Keyboard shortcuts no longer open by themselves on a touch screen with no mouse (the **?** button still opens them).
- Phones: less frame around the player and songbook, song buttons on their own row, no "Intro" tags, and the sideways-scrolling tabs and genre chips fade at the edge to show there is more.
### Security
- Tip backdrop screens now prove the key when they connect: the room id in the name QR is public, but only key holders hear the tips.

## [0.56.1] - 2026-12-24 (`78728832`)
### Fixed
- Typing a PromptPay number in Settings froze the whole app at the first digit (nothing could be clicked, and it froze again on every reload while that digit was saved). Every partial number is now fine. The `/tip` backdrop had the same fault for a one-digit number.

## [0.56.0] - 2026-12-24 (`03229f81`)
### Added
- **Tip PromptPay (Thai QR)** in Settings: type a PromptPay number and a QR for tips in baht shows in a corner under the player (never over the video); guests scan it with any Thai bank app and type the amount. Same QR code as the `/tip` band backdrop.
### Fixed
- Notices under the header (Auto-DJ's pick, phone requests, a queued code) now close by themselves after 6 seconds instead of staying until someone clicks ✕.
- Fullscreen could not be left after pressing both the booth's **Fullscreen** and YouTube's own full-screen button: YouTube's button is now off, so there is one fullscreen, and its button reads **Exit Fullscreen** while it is on (Esc works too).
- The **Count-in** button no longer runs under **Chords** on mid-size screens; the row wraps instead.
- The mic button says what went wrong (**Mic: Blocked ↻**, **Mic: None ↻**, **Mic: Busy ↻**) instead of "Mic: Error"; its tooltip says how to allow the microphone.

## [0.55.0] - 2026-12-24 (`68202061`)
### Added
- Tip backdrop **thank-you on screen**: about a minute after someone tips, the screen shows "ขอบคุณสำหรับทิป 🎉 ฿100" and the payer's bank, beside the QR (never over it), one tip at a time. It works from SCB Easy's "you received money" email: the setup form gives a Google Apps Script to paste at script.google.com in the Gmail that gets those emails, with steps. The script holds this screen's private key, so only it can post to the screen (**New key** cuts an old script off). The email goes to this site only to read the amount; nothing is stored. SCB's email has no payer name, so none is shown. **● Tips live** in the corner says the screen is listening.

## [0.54.0] - 2026-12-24 (`ded3b8e4`)
### Added
- The tip backdrop works without internet once opened: the page keeps its own copy on the device (it says so under the form), so a reload on stage with the venue's Wi-Fi down, or slower than 4 seconds, still shows the QR. With internet it loads the latest version as before. Only `/tip` is affected; the rest of the app is unchanged.

## [0.53.0] - 2026-12-24 (`5b6f769e`)
### Added
- **Tip the band** backdrop (`/tip.html`): a full-screen PromptPay QR for a live band, to show on a TV or projector behind the stage. Type the PromptPay number (mobile, national ID or e-wallet), the band name and a message once; the page shows them big over a slow moving background with a QR anyone can scan with a Thai bank app, and the payer types the amount. **Full screen** and **Edit** fade away with the mouse, the screen is kept awake, and the page opens straight to the backdrop next time. Everything typed stays in that browser. The QR is made in the browser by Rust (WebAssembly, `tipqr/`).
### Changed
- `stems eval` can score lead and backing vocals, guitar and piano on MoisesDB (read from its zip in place), and compares the Mel-Band RoFormer karaoke model with the current one. That model now runs from its fp32 file, about twice as fast on a Mac's CPU.

## [0.52.0] - 2026-12-23 (`434f31f9`)
### Changed
- Cleaner stems, measured: the separation is now scored on the 50 MUSDB18 test songs, whose real stems are known (`stems eval`). With these scores:
  - Every split: the vocal model now goes over the song twice, overlapping, for slightly cleaner voices and music (+0.1 to +0.3 dB; a 3-minute song takes 21 s instead of 20).
  - A helper started with `--guitar-piano` now also uses its better model (Demucs) for the drums and bass of every song, not only when guitar and piano are ticked: drums +2.7 dB, bass +1.6 dB, other +1.1 dB.
### Added
- `--best-vocals` for the helper (`cargo run --release -- serve --best-vocals`): a newer vocal model (Mel-Band RoFormer) takes the voices out, about 1 dB cleaner, so the lead, backing and music stems are cleaner too. Slower: a 3-minute song takes about 80 s, and the model is 464 MB to download once. The page shows which models the helper uses.

## [0.51.0] - 2026-12-23 (`f6e3509f`)
### Added
- Stem mixer **Save what you hear**: **FLAC** or **WAV** downloads the mix exactly as it plays: your mutes, solos and volumes, the speed and key, the duet parts, and only the A-B part while the loop is on. Practise with it anywhere, without the helper. It is made in the browser by Rust (WebAssembly), with a FLAC encoder written for it: lossless, about three quarters of the WAV size, and a 3-minute mix takes under half a second. A mix louder than full scale is turned down as a whole rather than clipped.
- The page now says, above the drop box, what the mixer can do once a song is split (the speed, key, loop and duet controls only appear then).

## [0.50.0] - 2026-12-23 (`ffd0751c`)
### Added
- Stem mixer key change: **♭ Lower** / **♯ Higher** (or the `[` and `]` keys) move the whole song half a step at a time, up to 6 each way, without changing its speed, so you can sing it in your own range or practise a part in another key. Works together with the slower speeds, and all parts stay in time with each other. Runs in Rust (WebAssembly) in the browser; a 3-minute song is ready in about a second.

## [0.49.0] - 2026-12-23 (`497aff3f`)
### Changed
- Stem mixer speed: the slow-down at the same pitch is now Rust, run in the browser as WebAssembly (`stretch/`, 27 KB), instead of JavaScript. It sounds the same and is about 1.7 times as fast (a 3-minute song's three stems at 50 %: 0.46 s, was 0.77 s).

## [0.48.0] - 2026-12-23 (`d27880da`)
### Added
- Stem mixer guitar and piano: start the helper with `cargo run --release -- serve --guitar-piano` and tick **Guitar and piano too** before dropping a song. Guitar and piano get their own rows next to drums and bass, so you can mute the guitar and play it yourself. It is slower (a 3-minute song takes about a minute and a quarter) and downloads one more model (258 MB) on first use. Everything still runs in Rust on your own computer, with no Python.

### Fixed
- The `stems` tool's `--cpu` now really runs on the CPU only (before, ONNX Runtime still used Core ML on a Mac by itself).

## [0.47.0] - 2026-12-22 (`6b05dd51`)
### Added
- Stem mixer duets: when two people share the lead vocal, press **1** or **2** as each one starts singing (or use *Singer 1 / 2 from here*). The lead splits into *Lead – singer 1* and *Lead – singer 2*, so you can mute one singer and sing that part yourself while the other singer's lines still play. Click a turn on the lane to give it to the other singer. Turns are remembered for the song on this device. Who sings when is marked by you: on the test duet both singers sing in the same range, so it could not be told apart reliably from the sound.

## [0.46.0] - 2026-12-22 (`133f3076`)
### Added
- Stem mixer: drums and bass now have their own rows, next to lead vocal and backing vocals, and the rest of the music (guitars, keys…) is a fifth row. Mute the bass to play the bass line yourself, or solo the drums to learn a groove. The helper downloads two more models (60 MB) on its next start; a 3-minute song now takes about 15 seconds to split.

## [0.45.0] - 2026-12-22 (`f44ba47f`)
### Added
- Stem mixer speed: play the stems at 90, 80, 70, 60 or 50 % at the same pitch, to catch a fast harmony line. All parts slow down together and stay in time with each other; the A-B loop and the place in the song are kept. A 3-minute song is ready at a new speed in about a second.

## [0.44.0] - 2026-12-22 (`1dc92385`)
### Added
- Stem mixer (**Settings → Stem Mixer → Open**, `/stems.html`): drop a song file you own and it is split into lead vocal, backing vocals and music, then played back together with **Mute**, **Solo** and volume per part, a waveform to click through, an A-B loop that loops every part together, and a WAV download of each. Mute the lead to sing it yourself, or solo the backing to learn a harmony. The split runs on your own computer in the `stems` helper (`cd stems && cargo run --release -- serve`, see `docs/STEMS.md`); the file never leaves it, and the site only talks to the helper at `127.0.0.1`. Chrome asks once whether the site may reach apps on this device.

## [0.43.0] - 2026-12-05 (`5ad338a8`)
### Added
- 434 new official karaoke songs from the labels' channels since the last refresh (GMM Karaoke 419, Muzik Move Karaoke 15): 9,009 songs in the songbook, all checked to play in the embedded player.

### Fixed
- Eight song titles started with a stray Thai vowel or tone mark and the word "คาราโอเกะ" (for example "ึคาราโอเกะ ไม่แน่ใจ"), so a search for the title missed them; they now read as the title alone. One of them was a second upload of "ใครสักคน" (PARADOX, still 30291), so its extra code 35315 is retired.
- When a label uploads a song again, the song keeps its keypad code (and with it any timings and scores on the upload): the upload that already has a code stays in the songbook. Before, the newest upload replaced it and the code stopped working.

## [0.42.0] - 2026-12-01 (`b9261ae2`)
### Added
- Medley on the beat: when a song's beat has been tapped on this device (**Tap** in the practice row), its medley part is played on the beat. The part starts on the nearest beat and lasts a whole number of bars (the song is assumed to be in 4). A later part starts a bar early, and four clicks count it in, so the join lands on the beat. The medley builder marks these parts "♩ 120 · on the beat". Parts without a tapped beat play exactly as marked, and the saved medley is never changed.

## [0.41.0] - 2026-09-29 (`cc56e4fe`)
### Added
- Medley key hint: for songs with a chord chart entered on this device (Chords by ear), the medley builder shows each part's key, worked out from the chords inside the part, and whether each join moves to the same, a near or a far key (circle of fifths). When another order would join the keys more smoothly, **Order by key** reorders the parts, keeping the opener first where it can. It is a hint only: nothing is transposed.

## [0.40.0] - 2026-09-29 (`d1fca604`)
### Added
- Phone remote: the booth's saved medleys are listed on guests' phones (up to 12, title and number of parts), and one tap on **Queue** adds the whole medley to the end of the booth's queue, marked 📱 Phone. Like queuing a song, this works without the host allowing playback control.

## [0.39.0] - 2026-09-29 (`04c89ab5`)
### Added
- Medley total: with the mic on, the result card after a medley's last part shows the whole medley's score (the average of its parts that got a score, "Mean of 3 of 4 parts") and the spoken MC says it. Each earlier part's card says which part it was ("Medley 2/4 · title"). In a duet each singer gets their own total, and a part sung again (Replay) counts once, with its latest take.

## [0.38.0] - 2026-09-29 (`548e92f9`)
### Added
- Share a medley by link: **Share** in the medley builder copies a link (and shows it, for copying by hand). Whoever opens it lands on the Queue tab with the medley offered: **Open** puts it in their builder with the same songs, times and title, ready to play, save or nudge. Songs their songbook does not have are skipped, and the app says how many. The medley travels in the part of the address after `#`, which browsers never send to a server, and it leaves the address bar once read, so a reload does not offer it again.

### Fixed
- Copy buttons (Copy chart, the curator's Copy JSON) said "Copied" even when the browser refused the copy (it needs https). They now say when the copy was blocked.

## [0.37.1] - 2026-09-29 (`b4867817`)
### Fixed
- Pressing "Vocal ahead" / "Vocal behind" by mistake had no simple way back: the original timing could only be restored from the curator's Guide Timing Tools. A **Reset timing** button now sits next to them whenever a nudge is saved on this device; it goes back to the song's own timing at once and forgets the saved one.

## [0.37.0] - 2026-09-29 (`c9a2b3ca`)
### Added
- Medley: sing parts of several songs back to back as one queue entry (Queue tab → Medley). Add a song by its code and the app guesses its part (after the intro, about a verse and a chorus; nothing listens to the song, so it says "guessed"), then nudge the start and end 5 s at a time. Or, while a song plays, mark A and B in the practice row and press **+ Medley**: that part is used every time the song is added again. Save medleys on this device, play one now or queue it.
- Each part fades in from silence, fades out over its last 2.5 s and moves straight on to the next part. The player shows "Medley 2/4 · title" with the part's times, the queue marks each part, each part gets its own score, and the spoken MC talks only before the first part.
- A song requested "next" (Insert, ★ TIP) while a medley is being sung waits until the medley ends, so a medley is never split.

### Fixed
- The same song queued twice in a row did not start again from the top when its turn came: the app kept the first one's player instead of loading a new one. Every queue entry now gets a fresh player.

## [0.36.0] - 2026-09-28 (`18f43541`)
### Added
- Volume control: a slider in the player bar (0-100, saved on this device, 85 to start), ↑ / ↓ on the keyboard (5 a press) and a controller's D-pad up / down. It sets both the karaoke and the original-vocal players, stays the same for every next song, and switching Vocal no longer jumps it to full.
- Phone remote: 🔉 − / 🔊 + buttons (10 a tap) with the booth's volume shown, when the host lets phones control playback.

### Changed
- ↑ / ↓ no longer scroll the page (they change the volume); Page Up / Page Down and the mouse wheel still scroll the song list.

## [0.35.1] - 2026-09-28 (`7773e73e`)
### Fixed
- A song that played to its end did not move on to the next one (you had to press Next Song). YouTube only sends "state changed" events to a page that asks for them, and the app never asked, so it never heard that the video ended. The app now asks each karaoke player for them and also reads the end from the player's regular status reports, and one ending moves on exactly one song (a late second report of the same end no longer skips the song after it). Auto-DJ takes over at the end of the queue as before.

## [0.35.0] - 2026-09-28 (`ecfa7929`)
### Added
- Scrubb's official karaoke (8 songs: 72001-72007 from the band's channel, รอยยิ้ม 73001 from TERO MUSIC), under Indie. "Soulmate" finds คู่กัน.
- one31's drama songs with official karaoke (5 songs, 71001-71005: สองใจ, พิง, กลางหัวใจ, รักแท้, ฉันมันเป็นคนแบบนี้). The drama's name works as a search word ("วันทอง" finds สองใจ). These were every karaoke upload on one31's channel (its search and all 3,624 playlists); its other results are MVs and show clips.

## [0.34.0] - 2026-09-28 (`8f7a53b5`)
### Added
- PiXXiE's official karaoke (15 songs, codes 70001-70015) from the group's own channel and LIT Entertainment, under Pop. English titles work as search words ("deep talk" finds สนทนา), and the piano version of ติดฝน is listed as "(Piano Ver.)". The library refresh also added 6 new GMM Karaoke uploads.

## [0.33.1] - 2026-09-28 (`8eea12f8`)
### Changed
- With the spoken MC on, the mic ignores the moments the MC is talking, so its voice is never read or scored as singing (some systems play speech past the browser's echo cancellation).

## [0.33.0] - 2026-09-28 (`a793a873`)
### Added
- Duet (Settings → Duet): with a two-mic wireless receiver plugged in as one stereo device, the left mic is singer 1 and the right is singer 2. Each gets its own pitch readout, note lane, phrase and Tuning score (and Melody, where a song has melody data), its own result card and its own name for the party leaderboard. Echo cancellation is off in duet mode, because browsers merge it to one channel, so keep speakers away from the mics. Turn the mic on again after switching.

## [0.32.0] - 2026-09-28 (`7fcba75b`)
### Added
- Count-in for practising (musician tools row): tap **Tap** along with the beat four times or more and the song's tempo is saved on this device (♩ 96). **Count-in** then jumps to four beats before the loop's A (or before where the song is) and clicks them in, a higher click on the first, so the part starts on the beat. Taps that slip or skip a beat do not bend the tempo; a pause of two seconds starts the tapping over.

### Fixed
- Setting a loop's B jumped back to A rounded down to the whole second; it now jumps to A exactly.

## [0.31.0] - 2026-09-28 (`c5a20bec`)
### Added
- Melody score, for songs that have melody data on this device: how much of the tune you sang on the right note, in any octave (so low and high voices score alike), 100 at 80% of the tune's notes. It shows as **Melody** beside Tuning and on the result card. The note lane then also draws the tune (grey bars, moved to your octave) with 2 seconds of what is coming and a marker for now. No melody data ships yet: where it comes from is still being decided, so on every song today only Tuning shows.

### Changed
- The note lane follows the song's clock: it stands still while the video is paused and starts clean after seeking back or Replay.
- The mic reads the video clock through a lighter call (47 times a second, it no longer builds the whole sync snapshot).

### Fixed
- Phone remote server: a message to a phone or booth that was just disconnecting raised an error in the room (seen in CI logs); sends now skip closing connections.

## [0.30.0] - 2026-09-28 (`ed91d65e`)
### Added
- Phone remote (Keypad → Phone remote, off until the host turns it on). Guests scan the QR with a phone camera and get a page with the song on stage, the next five, song search and a 5-digit code box: *Add to the queue* puts the song at the back, marked 📱 Phone, and the phone is told what happened ("Queued 10001: …" or "No song with code …"). Skip, pause and replay buttons appear on phones only if the host ticks *Phones may skip, pause and replay*. The booth shows how many phones are connected; *New link* (two taps) makes a new code and sends phones on the old one away.
- How it works: the site now runs a small Cloudflare Worker with one Durable Object per room that relays commands and the song list; the booth holds the room's secret key on this device and the server stores no key, no names and no history (the last song list is kept a day, or until *New link*). Phones close their connection while the page is hidden. Limits: 32 phones per room, a few commands in a burst then one every 10 s.

### Changed
- The request page (`/request`) and the new remote page share one song search script (`/song_search.js`).
- Privacy page: the phone remote is the one feature that sends data through this site's server, and what it sends.

## [0.29.1] - 2026-09-28 (`1f92489e`)
### Fixed
- Phones: with the mic on, the Tuning score (and on narrow phones the note lane) ran off the right edge of the player and was cut off. The mic row now wraps inside the player at any width.

## [0.29.0] - 2026-09-28 (`a39a2669`)
### Added
- Note lane beside the mic readout: your held notes from the last 8 seconds on a semitone grid (a bar on a line is in tune, between lines is off; cyan / amber / red repeat it at a glance). It sits in the player bar, never over the video.
- Phrase score: after each breath (about half a second of quiet) the phrase you just sang gets its own tuning score, on the same 0-100 scale as the song. It needs two held notes. Like the song score it cannot know the melody, so it measures tuning, not the right notes.

## [0.28.0] - 2026-09-28 (`e1cf5a1f`)
### Added
- Phone request page search: type a title, an artist or a romanised name (Thai without tone marks works) and tap the song; no need to read its code off the booth. The song index (`/songs.txt`, ≈200 KB compressed, fetched only on first search) is built at release from the booth's own library, so codes always match, and it is ranked the same way as the booth search.
- Spoken MC (Settings → MC Voice: Off / ไทย / English). It announces each song as it goes on stage, with its own line for a ★ TIP request, and reads the tuning score when a take ends. Template lines (no LLM), three wordings per song, the same one each time for a given song. Only on-device voices are used: Chrome's network voices would send the text to Google, so with no local voice the MC stays silent. Off by default. It does not re-announce a replay or the song restored on load.

### Changed
- Search ranks results: a keypad code first, then titles that are the query, start with it or contain it, then artists, then romanised aliases. Before, matches came in songbook order.
- The request QR links `/request` directly: one fewer redirect on the guest's phone.
- Search finds "artist title" typed together (`ภูวศิษฐ์ รักไม่ไหว`): when the whole query is in no single field, every word must match somewhere in the song.

## [0.27.0] - 2026-09-28 (`0138c8af`)
### Added
- Request a song with a tip: a second, smaller QR beside the tip code opens a phone page (`/request.html`, plain HTML + JS, no wasm). The guest types the 5-digit song code, picks 0.5 / 1 / 2 / 5 USDC and pays in Phantom or Solflare. The booth finds the payment by the room's `reference`, and a request memo (`ktv:req:<code>`) with at least 0.10 USDC plays that song next, marked **★ TIP** in the queue and Up next. The room details ride in the link's `#fragment`, so no server logs them.
- Garland toast when a tip lands: "Garland for the singer! +1.50 USDC", or the requested song. It sits bottom right, never over the video, and closes after 8 s. Each on-chain payment is acted on once.
- Tips confirmed on-chain: while a song plays, the booth asks the Solana RPC for payments carrying that song's `reference` and shows "✓ Tip received: 1.50 USDC" under the QR (a screen-reader status line). A payment counts only if it succeeded and the singer's USDC balance went up; each is counted once. Devnet uses the free public RPC; Mainnet needs a Helius URL under Settings → Tip RPC, because the public mainnet RPC refuses browsers. Polls every 5 s and backs off to 60 s when offline or rate limited.

## [0.26.0] - 2026-09-28 (`39bae859`)
### Added
- Tip the singer: set a Solana wallet under Settings → Tip Wallet and a Solana Pay QR code shows under the player. Guests pay USDC from their phone wallet at an amount they choose. Each song gets a fresh `reference` and the memo `ktv:<code>`. Devnet (test USDC) by default, Mainnet is opt-in. The QR is built in Rust/wasm as one SVG path, uses level L error correction for a bigger module size, and sits beside the video, never over it.
- Privacy note and README: what a Solana tip makes public.

## [0.25.0] - 2026-09-28 (`b9024944`)
### Added
- If the original-vocal video stops following the song (an ad before it, or a stalled stream), the app switches to the karaoke audio after about 5 seconds and says so ("Original vocal is catching up"), then brings the original singer back as soon as it is in step again. Before, you could hear the ad, or silence, instead of the song.
### Changed
- Documentation links work on GitHub (they pointed at local file paths).
- CI: every job has `timeout-minutes: 25` and e2e runs with `--test-timeout=120000`, so a hung headless run now fails with logs instead of blocking for 6 hours.

## [0.24.0] - 2026-09-28 (`d0f7a8af`)
### Added
- **Vocal (original singer) for 2,415 more GMM Karaoke songs** (2,774 in all), timed automatically from the label's official audio track as in 0.23.0. Official original-vocal videos are also found for 3,130 more library songs, waiting to be lined up by ear in Guide Timing Tools (was 533).
- **Booth input**: Enter queues the song when the search box holds a 5-digit code (USB number pads); media keys ⏯ / ⏭; a standard game controller (A pause/play, B clear search, D-pad seek, Start next song).
- **Chords by ear** (in the practice row): type a chord at each change while the song plays, or tap one already used; shows the chord now and the next, with a display transpose (capo). Saved per song on this device; Copy chart exports it.
- **Party leaderboard**: name who sang on the result card; Queue → Party leaderboard ranks each singer's best take of the last 12 hours. Names stay on this device (privacy note updated).
### Changed
- The song-to-video guide list loads with the library after the first paint instead of inside the app bundle, so the app still starts as fast as before despite the ~7x bigger list.

## [0.23.0] - 2026-09-27 (`f6d03a90`)
### Added
- **Vocal (original singer) for 359 more songs**, timed automatically: for GMM Karaoke songs the app now uses the label's official audio track, which lines up at a fixed offset after GMM's 18-second intro (checked against the hand-timed songs: within 0.3 s for 11 of 12). Found by title and length only; no audio is analysed.
- With Vocal on, **Vocal ahead / Vocal behind** shift the singer by 0.5 s if a song is slightly off; the fix is saved on this device.

## [0.22.0] - 2026-09-27 (`6f7ad715`)
### Added
- Search forgives typos: when nothing matches as typed (or on the other keyboard layout), songs one typo away (two for longer queries) are listed, closest first, with a note saying so. "bodyslan" finds Bodyslam, "รักไม่ไวแล้ว" finds รักไม่ไหวแล้วโว้ย.

## [0.21.0] - 2026-09-27 (`393cd275`)
### Added
- Genres for ~2,100 library songs, taken from the label that publishes the song's official video: **Luk Thung** (GRAMMY GOLD, 1,367 songs), **Rock** (Genie Records, 512) and **Indie** (all of Smallroom, 250). The genre chips and Auto-DJ's "your usual genre" now include them. Songs from labels that mix genres stay without one rather than get a guess.
### Changed
- The weekly link check covers every video the app plays (9,459: curated, full library, official MVs), not only the 43 curated songs.

## [0.20.0] - 2026-09-27 (`30a9f845`)
### Added
- Musician tools under the time bar: a **practice loop** (A at the start of a part, B at its end: it replays A→B until ✕ or the next song) and **Chords ↗**, a web search for the song's chords in a new tab.
### Fixed
- The time under the player waits until the video has really started (it could run a second or two ahead while a slow video loaded) and settles on the right second when the browser blocks autoplay.

## [0.19.0] - 2026-09-27 (`6f016748`)
### Added
- **RS** (100 songs, keypad 60001+) and **Smallroom** (250 songs, 65001+) official karaoke playlists: 8,542 songs in all. Smallroom's English titles are searchable too.
- Official original-vocal videos found for 831 of the 1,000 most-sung songs (was 159 of 200), now also from GMM's GeneLab, White Music and We Records channels. As before, each one reaches singers once it is lined up by ear in Guide Timing Tools.

## [0.18.0] - 2026-09-27 (`0d73df0a`)
### Removed
- The key (♭/♯, KEY TRANSPOSE) buttons: they only changed a label, because a web page cannot change the pitch of the audio inside a YouTube player. (A browser extension such as Transpose can, on youtube.com.)
### Added
- Official original-vocal videos found for 159 of the 200 most-sung library songs. They get the **Vocal** button once they are lined up by ear: with Guide Timing Tools on, the timing panel offers the found video (**Use suggested MV**).
### Fixed
- A guide timed on this device for a library song now comes back every time the song is picked (it was lost when the song was queued again from the list or by Auto-DJ).

## [0.17.3] - 2026-09-27 (`f1913264`)
### Changed
- Faster start: preparing the full songbook for search takes ~30x less time (25 ms → 0.8 ms natively), which removes a brief freeze on slower phones a few seconds after the page opens.
### Fixed
- The highlighted **Play** button (shown when the browser blocked autoplay) had low-contrast white text; it is now dark on amber (WCAG AA).

## [0.17.2] - 2026-09-27 (`90bad3d8`)
### Added
- Link previews: sharing the site in LINE, Facebook, X or Discord shows a KTV-RS card with a Thai title and description. The search description is now in Thai and English.
### Changed
- Fullscreen search only works while the player is actually fullscreen (it no longer searches twice in the normal view).
### Security
- Every GitHub Action is pinned to an exact commit, so a moved tag cannot change what builds and deploys the site; Dependabot proposes updates weekly.

## [0.17.1] - 2026-09-27 (`6b2dd495`)
### Fixed
- On opening the site with autoplay blocked, the time under the player could still jump to 00:00; it now stays at the song's start until the video plays.

## [0.17.0] - 2026-09-27 (not deployed: its release check caught the fix above)
### Added
- Search in **Fullscreen**: type while the player is fullscreen and the matching songs list beside the video (top 8), each with **Play**, **Insert** and **Queue**; ✕ clears the search and keeps fullscreen.

## [0.16.2] - 2026-09-27 (`655085ed`)
### Fixed
- On opening the site, when the browser blocks the video from starting by itself (browsers do until you tap or press a key), the time under the player no longer runs on while the video stands still. After a moment the button shows **Play**: press it (or Space), or YouTube's play button, and the song starts with the time in step. The time also holds while a video is buffering.

## [0.16.1] - 2026-09-27 (`bc761993`)
### Changed
- The code is now licensed under the GNU AGPL v3.0 (it said MIT with no license file). Settings links the source code as AGPL-3.0.
- Settings credits Muzik Move alongside the other labels.
- Releases now deploy from GitHub Actions after the owner approves them.

## [0.16.0] - 2026-09-27 (`f0bbb862`)
### Added
- Auto-DJ now picks from the whole songbook, not only the curated songs: sing an artist through and their other songs come up next.
- 11 more GMM Karaoke songs whose titles were written slightly differently (8,189 songs in all).
### Fixed
- **Add URL** with a video that is already in the songbook queues that song (its own keypad code and intro skip) instead of adding a duplicate, and says so.
- About 160 library songs showed "Original Karaoke" or a stray bracket after the artist name, or a "(ซนซน 40 ปี GMM GRAMMY)" tag in the title; they read cleanly now and search better.
- A skipped library song no longer stops Auto-DJ from choosing any other library song.

## [0.15.0] - 2026-09-27 (`44dc6a23`)
### Added
- Full songbook: every official karaoke upload from **GMM Karaoke** (~7,900 songs), **Whattheduck** and **Muzik Move Karaoke**, ~8,200 songs in all. It loads in the background after the page opens; search, keypad codes, favourites and the queue all work with it. GMM's romanised titles are searchable ("kam ka sa ka la sin").
- The song list shows 60 songs at a time with **Show more** (type to narrow it down).

## [0.14.0] - 2026-09-27
### Added
- **TV** mode (header button): bigger text and player for a booth or TV screen, with **Up next** under the video.
### Fixed
- Desktop layout: player and songbook now sit side by side on one screen as designed (a broken CSS rule had stacked them since the first release). Phones are unchanged.

## [0.13.0] - 2026-09-27
### Added
- Install as an app (Add to Home Screen / Install): opens in its own window, handy for a karaoke booth or TV.
- New microphone app icon and favicon.

## [0.12.1] - 2026-09-27
### Fixed
- Songbook count says "1 Song", not "1 Songs".
### Added
- README screenshots, CI and prod-check badges; scheduled prod check (e2e against the live site every 6 hours).

## [0.12.0] - 2026-09-27 (`8b2f2f96`)
### Security
- Content-Security-Policy no longer allows `'unsafe-eval'`: the player-sync and keyboard scripts load as normal files and are called directly from Rust.

## [0.11.0] - 2026-09-27 (`84fb0e8d`)
### Added
- Privacy note (`/privacy.html`) listing everything stored on the device.
- Settings → **Clear my data on this device** (two taps).

## [0.10.0] - 2026-09-27 (`b7cf346a`)
### Fixed
- Pressing Space to pause after clicking a button (e.g. Next Song) no longer clicks that button again.
### Added
- Visible keyboard focus ring; a button reached with Tab takes Space/Enter.
- Reduced motion when the system asks for it; screen readers announce the song now singing.

## [0.9.0] - 2026-09-27 (`a9242b31`)
### Changed
- First paint on phones 4.3 s → 1.4 s (Lighthouse performance 54 → 88): stylesheet and fonts load with the page, loading screen while the app starts.
- Text contrast meets WCAG AA (Lighthouse accessibility 100); smaller favicon; `robots.txt`.

## [0.8.0] - 2026-09-27 (`99ac50e2`)
### Added
- Guide Timing Tools: **Share on GitHub** opens a pre-filled guide-timing issue; issue forms for guide timings and song requests.
### Changed
- 14% smaller app download (link-time optimisation).

## [0.7.0] - 2026-09-27 (`154394f1`)
### Added
- Thai-friendly search: tone marks and spaces optional, romanised titles (`rak mai wai`), and queries typed on the wrong keyboard layout are retried.
- ☆ Favourites and **Recently sung** shelves in the songbook.

## [0.6.0] - 2026-09-27 (`389e53dc`)
### Added
- Result card with the tuning score when a song ends; **Recent scores** in the Queue tab.
- Mic room check: the first second measures the room, quieter sound is ignored.
### Changed
- The Queue tab's End Song test button only shows with Guide Timing Tools on.

## [0.5.0] - 2026-09-27 (`c8d6a9b2`)
### Changed
- Queue and keyboard handling rewritten as tested modules; the unused BLAKE3 badge in Auto-DJ is gone.

## [0.4.0] - 2026-09-27 (`20981dfb`)
### Added
- Keyboard shortcut list (`?` or the header's **?** button), open on a first visit.
### Changed
- UI text in English throughout; song titles and artists marked as Thai for screen readers.

## [0.3.0] - 2026-09-27 (`4b6f9408`)
### Fixed
- Clicking inside a video no longer stops Type-to-Search.
- Phones and narrow windows: every player control stays reachable (they were cut off below ~900 px).
- Revert says what it does for songs added by URL.

## [0.2.0] - 2026-09-26 (`684e2638`)
### Added
- Guide Timing Tools: line up the original-vocal video by ear, save per device, copy JSON.
- Tuning score explanation on touch screens.
### Fixed
- Changing key no longer switches the vocal back to Karaoke.

## [0.1.0] - 2026-09-26 (`f1fb63c8`)
- First public release.

[0.14.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.12.1...v0.13.0
[0.12.1]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/ozoneRatchapon/ktv-rs/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/ozoneRatchapon/ktv-rs/releases/tag/v0.1.0

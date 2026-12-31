# 010: Chord sheets for the stage, and medleys that join well

Owner (2026-12-30): continue the chord work, like busk.town, and sing or play medleys. Same key is one thing that
makes a join work; tempo comes first, then key, then what the songs are about, then the singer's range.

- Sheets hold chords and section names only, no lyrics. Written by musicians here, or (owner, 2026-12-30) worked out from
  several public chord pages and key/tempo sites: compared, moved to the sounding key and written as our own sheet. Sites
  that refuse automated clients are left alone, and a song with no source stays without a sheet (never guessed).
- Keyed by keypad code (stable when a label re-uploads). Key and tempo alone are a valid sheet.

## Status
- [x] C1. `/chords`: read, move key, play by tempo, follow the player in the same browser, write, send / publish
- [x] C2. Key and tempo per song reach the medley builder (key hint, order by key, tempo shown)
- [x] First sheets (2026-12-30, data only, no release): 43 curated songs researched, 31 published, 4 with weak sources
  waiting on /approve (10007, 10008, 10019, 10024), 8 with no chord source (10001, 10006, 10009, 10010, 10011, 10015,
  10017, 10021). 5 of the published still have no tempo (10003, 10016, 10018, 10022, 10033); 10012 = 115, 10014 = 76 (listed 152), 10020 = 68 (listed 136) come from songbpm and fit the bar counts, not checked by ear; no sheet has a bar 1 time; most sung bar lengths are estimated.
- [x] C3. "Songs that join well" in the medley builder: `src/medley/joins.rs` (tempo within 12 %, half and double time count, then same
  or near key; no tempo on a sheet = listed last and said so)
- [x] C3b. A theme per song (v0.80.0, `src/chords/theme.rs`), third after speed and key. Drafted from published descriptions of the songs;
  songs with no source stay without one (never from the title alone). The owner edits them in the list on /chords
- [x] C4. Medley sheet for a live band (`/band`, v0.80.0): every part's chords on one page, moved to one key, sections left out by tapping
  (a sheet covers the whole song: with no bar 1 time a part's seconds cannot pick its sections)
- [ ] Sheets for the 20-30 songs the owner plays most (needs the list, and the keys the band uses)
- [x] C5. Follow the player from another device (v0.81.0): `/chords#r=<room>` joins the phone remote's room as role `sheet`; the booth
  (`src/room/stage.rs`) sends the position only while a screen listens and only when the screen's own count would be wrong. A tap on
  the bar heard now sets bar 1 on that device (no published sheet has one yet)

Limits: a YouTube video cannot change key, so a karaoke medley needs songs whose keys already fit; a live band can move
any song. Following is by a fixed tempo from bar 1: a song that speeds up or slows down drifts.

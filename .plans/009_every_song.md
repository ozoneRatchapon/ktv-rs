# 009 Find every song (owner's idea, 2026-12-29)

The songbook should find any song, not only those with karaoke. We keep the list of songs, never the songs themselves.

- [x] S1 Songs with an official MV but no karaoke (v0.70.0): `tools/ktv-tools --bin mv_songs` reads 13 label channels
  (metadata only), leaves out what the library or catalog has, checks each video plays here, writes
  `assets/mv_songs.json` (codes 21001-29999). 4,875 songs on 2026-12-29. Marked "MV · no karaoke yet", after karaoke in
  search, never picked by Auto-DJ. **Ask for karaoke** in the player counts wishes; `/approve` lists them, most wanted
  first. Weekly refresh keeps the list up to date.
  - When unsure (same title and length, artist in another script) the song is left out: better to miss one than to say
    "no karaoke" of a song that has it.
- [ ] S2 Suggest karaoke uploads from other channels for the most wanted songs; the owner approves each one.
- [ ] S3 Karaoke from the singer's own file, on their computer: stems helper + a lyric screen + tap-to-time lyrics.
  Shared with everyone only for songs whose rights holders agreed.
- [ ] More labels (Muzik Move's own channel marks its MVs differently; GMM TV, Khaosan, White Fox ...), then songs from
  open metadata (MusicBrainz core data is CC0) searched on the server.

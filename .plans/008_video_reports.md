# 008 Video reports, hidden songs and terms of use (v0.69.0)

Why: the YouTube API terms ask an app to respect rights holders and to bind its users to do the same, and the Settings
text claimed "non-commercial" and "in compliance with YouTube Terms" for every use, which a bar or a paid gig is not.

- [x] `POST /api/video_report` (worker/video_reports.js): video id, code, name, reason (`rights`, `broken`, `wrong`); one
  entry per video with counts, at most 200. Nothing about the sender is kept.
- [x] Player: **Report video** (src/video_report.rs, src/components/video_report.rs); not on songs added by URL.
- [x] `/approve`: Hide / Dismiss / Show again. `hidden.json` in R2 leaves the song out of the curated catalog, the
  library, approved requests and the phone search. A song already in a booth's queue stays until it is played.
- [x] `hidden.json` is backed up weekly (`tools/hidden_backup.json`) and restored by a deploy if R2 lost it.
- [x] `/terms.html` (Thai and English), Settings text, privacy note.
- [ ] A Thai IP lawyer reads the terms. `gated:` owner.

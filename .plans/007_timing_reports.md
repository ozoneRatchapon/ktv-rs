# 007: Send a vocal timing fix to the owner

Why: 3,076 songs have a Vocal button timed automatically, none checked by ear. A singer's ±0.5 s fix stays on one
device, so the owner never learns which songs are off.

- Booth: after a nudge on a library song, "Send this timing" posts it (`POST /api/timing_report`).
- Owner: `/approve` lists the reports with links to both videos at the same moment; Approve, Reject, Remove.
- Data: R2 `timing_reports.json` (waiting, max 100) and `timings.json` (approved, public, no-cache), written by the
  Worker only. The app lays `timings.json` over `mv_guides.json`, so no deploy is needed.
- Backup: the weekly refresh copies `timings.json` to `tools/timings_backup.json`; a deploy restores it if R2 has none.

## Status
- [x] Worker + tests
- [x] App
- [x] /approve
- [x] e2e
- [x] release: v0.67.1 `2b9d030a` (v0.67.0 rolled back: its test sent a report on prod; prod tests must send nothing without an owner key)

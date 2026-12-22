# 005 Stems: vocal / harmony / music split for practice

Owner ask (2026-12-22): split a song into vocals, backing harmonies and music for band practice, in Rust.

- [x] S1 (2026-12-22) Rust CLI `stems/` (own crate, own lockfile, CI job): ffmpeg decode → MDX-Net Voc FT (voices /
  music) → Karaoke 2 (lead / backing) → four float WAVs. `ort` 2.0 rc.15 + Core ML on macOS, `rustfft` STFT matching
  torch, models fetched once and blake3-checked. 170 s song in 9 s (Core ML) / 19 s (CPU). `stems/tests/stems_test.rs`
  (5). Docs: `docs/STEMS.md`.
- [x] S2 (2026-12-22) Stem mixer page `/stems.html` (Settings → Stem Mixer), option A of three: the split runs in the
  `stems serve` helper on the user's computer (loopback only, origin + host checked, one job at a time, last 3 kept).
  Page: drop / choose a file, two-step progress, mute / solo / volume / waveform / download per stem, play, seek, A-B
  loop (all stems loop together). Real song through Chrome: 2:49 split and playing in 7.6 s. Chrome's Local Network
  Access prompt: refused → the page says where to allow it. Not built: slow down without changing pitch.
  - Option B (split in the browser, onnxruntime-web WebGPU): the model release on GitHub sends no CORS header, so the
    user would have to pick the model files by hand.
  - Option C (models on R2): needs UVR's permission first; the files carry no licence.
- [ ] S2b Slow down without changing pitch (a time-stretch on the stems, or the helper renders a slower copy).
- [ ] S3 Instruments (drums / bass / guitar / keys): Demucs htdemucs_6s exported to ONNX once, plus its time branch.
- [ ] Owner listening test: is `backing.wav` clean enough to learn a harmony part from?

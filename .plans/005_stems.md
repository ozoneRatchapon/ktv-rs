# 005 Stems: vocal / harmony / music split for practice

Owner ask (2026-12-22): split a song into vocals, backing harmonies and music for band practice, in Rust.

- [x] S1 (2026-12-22) Rust CLI `stems/` (own crate, own lockfile, CI job): ffmpeg decode → MDX-Net Voc FT (voices /
  music) → Karaoke 2 (lead / backing) → four float WAVs. `ort` 2.0 rc.15 + Core ML on macOS, `rustfft` STFT matching
  torch, models fetched once and blake3-checked. 170 s song in 9 s (Core ML) / 19 s (CPU). `stems/tests/stems_test.rs`
  (5). Docs: `docs/STEMS.md`.
- [ ] S2 Practice room in the web app: open a local file, split in the browser (Rust → wasm + onnxruntime-web WebGPU,
  models 120 MB cached by the browser), mixer with mute / solo per stem, slow down without changing pitch, A-B loop.
  Only for the user's own files; never YouTube audio.
- [ ] S3 Instruments (drums / bass / guitar / keys): Demucs htdemucs_6s exported to ONNX once, plus its time branch.
- [ ] Owner listening test: is `backing.wav` clean enough to learn a harmony part from?

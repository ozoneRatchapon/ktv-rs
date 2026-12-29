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
  Access prompt: refused → the page says where to allow it. Slow-down: S2b.
  - Option B (split in the browser, onnxruntime-web WebGPU): the model release on GitHub sends no CORS header, so the
    user would have to pick the model files by hand.
  - Option C (models on R2): needs UVR's permission first; the files carry no licence.
- [x] S2b (2026-12-22) Speed 100-50 % at the same pitch: WSOLA in a Web Worker (`public/stretch.js`), splice points
  from the mix of all stems and shared, so the stems stay locked. Real 2:49 song at 50 %: 0.9 s. `tests/stretch.test.cjs`
  (7), mixer speed unit test, e2e half speed. Owner listening test still open (WSOLA can sound phasey on sustained
  chords at 50 %).
- [x] S3a (2026-12-22) Drums and bass: KUIELab MDX-Net drums on the music, bass on the music without drums, `other` the
  rest (so drums + bass + other = music). Same MDX pipeline (`Pipeline` of four `Stage`s in `src/split.rs`), 7 stems,
  real song 13-14 s; mixer shows 5 rows. Band check on the real song: bass -66 dB above 2 kHz.
- [x] S2c (2026-12-22) Duet turns: owner asked to sing only the male half of a male / female lead. Tried automatic
  first, both rejected on the test song: pitch groups (McLeod via the app's `src/pitch`) and timbre groups (MFCC
  k-means, separation 1.7) both split phrase endings, not singers (the two sing in the same range). Built instead:
  mark turns by key 1 / 2 (reaction 0.15 s) or buttons, flip a turn on the lane, saved per song; the page cuts the lead
  into singer 1 / singer 2 rows (30 ms fades, sum = lead) and re-stretches them at the current speed. Checked on a real
  clip through the helper at 50 %: turns at 1.90 s and 3.90 s, playback uninterrupted.
- [x] S3b Guitar / piano apart (2026-12-23): Demucs htdemucs_6s from StemSplit's MIT ONNX export (no Python), run by
  `ort` in `stems/src/demucs.rs`, opt-in with `--guitar-piano` (CPU; Core ML hangs on its graph). 75 s for the 170 s
  test song. Also: `--cpu` now really keeps ONNX Runtime off Core ML.
- [ ] Owner listening test: are `guitar.wav` / `piano.wav` usable for learning a part?
- [x] S4a The stem mixer's WSOLA stretch in Rust (`stretch/`, WebAssembly, loaded by the worker `public/stretch.js`),
  1.7x the JS speed. Next if wanted: the rest of the page (`public/stems.js`) in Rust.
- [x] S4b Key change ±6 semitones at any speed (WSOLA + windowed-sinc resampling in `stretch/`), 2026-12-23.
- [ ] Owner listening test: is `backing.wav` clean enough to learn a harmony part from?

## Next: mixer against other sites (looked at 2026-12-23, all in Rust)

What they do (from their own pages): karadeo.com's lead/backing splitter takes an isolated vocal and gives lead and
backing, with per-stem volume, in the cloud, 10 free credits a month (1 per minute). lalal.ai splits vocals,
drums, bass, electric and acoustic guitar, piano, synth, strings, wind, voice/noise, lead/back vocals and echo /
reverb, in the cloud (10 free minutes, no full download on free), outputs MP3/OGG/AAC/WAV/FLAC, previews before the
full split; no mixer, key or speed on the site. Ours: on the user's computer, free and unlimited, 9 stems, mixer with
mute / solo / volume, speed and key, A-B loop, duet turns.

- [x] M1 Export the mix as heard (mutes, volumes, speed, key, loop range) as WAV or FLAC, made in the wasm (v0.51.0).
- [ ] M2 Keep split songs on this device (IndexedDB), so reopening a song needs no new split; a list of them.
- [ ] M3 Record yourself over the mix (mic), play your take back against it, download it.
- [ ] M4 De-echo / de-reverb of the voices (UVR MDX-Net reverb model, ONNX), as an option like guitar / piano.
- [ ] M5 Previews: the first 30 s split first, so the mixer opens sooner on long songs.
- [ ] M6 The page itself in Rust (Dioxus), last: no change users can hear.

## Separation quality (owner: "not perfect yet")

- [x] Q1 Score it: `stems eval` on the 50 MUSDB18 test clips, SDR per stem (stems/bench/001_separation.md).
- [x] Q2 Vocals overlap 2 by default; Demucs drums / bass whenever loaded; `--best-vocals` (Mel-Band RoFormer) (v0.52.0).
- [x] Q3 Lead / backing: no ground truth in MUSDB18. MoisesDB (240 songs, CC BY-NC-SA 4.0, download after a form at
  music.ai/research, so the owner fetches it) has lead male / lead female / background vocals, guitar and piano as
  separate tracks: add a MoisesDB reader to `stems eval` (Rust) and score lead, backing, guitar and piano.
  Scored 2026-12-30 (stems/bench/002_moisesdb.md): guitar 4.6 dB, piano 2.6, backing only 0.1 (the lead / backing model
  is the limit). The 89 GB zip is not needed again unless another model is compared.
- [ ] Q3b Speed before distilling: int8 / fp16 RoFormer through ONNX Runtime. Distilling RoFormer into a smaller
  student (Rust training with burn or candle on its own outputs) only if that is not enough: GPU-days of training.
- [ ] Q4 Faster RoFormer (Core ML compiles it for 1.5-2 min and its compiled cache fails; try a newer ORT or the
  NeuralNetwork format), then make it the default.
  - Measured 2026-12-23 on the M5 Pro CPU, one 8 s chunk: vocal RoFormer fp16 2.6 s (the Kim fp32 export by
    Ryan5453 is slower, 3.6 s); karaoke RoFormer fp16 6.3 s, fp32 (bdsqlsz) 3.4 s at the same SDR, so the karaoke
    model is now the fp32 file. ONNX Runtime threads: default (6) is best; 12 is slower. Core ML GPU / all units
    crash on both RoFormer graphs (`mps.matmul` contracting dimensions differ 1 & 384).
- [ ] Q5 Owner listening test of `--best-vocals` and the Demucs drums / bass on their own songs.


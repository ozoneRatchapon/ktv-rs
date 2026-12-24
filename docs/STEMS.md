# Stems: split a song for practice

`stems/` is a command-line tool, separate from the web app, all in Rust (no Python), that splits a song file into seven
WAV files, or nine with `--guitar-piano`:

| File | Holds |
|---|---|
| `vocals.wav` | every voice: lead and backing |
| `lead.wav` | the lead voice |
| `backing.wav` | backing vocals and harmonies |
| `music.wav` | everything but the voices |
| `drums.wav` | the drums of the music |
| `bass.wav` | the bass of the music |
| `guitar.wav` | the guitars (only with `--guitar-piano`) |
| `piano.wav` | the piano and keys (only with `--guitar-piano`) |
| `other.wav` | the rest of the music: guitars, keys, strings, synths (with `--guitar-piano`: strings, synths, ...) |

`vocals` = `lead` + `backing`, `music` = `drums` + `bass` (+ `guitar` + `piano`) + `other`, and `vocals` + `music` = the
song, sample for sample. Practise with `music` (sing the lead), `music` + `backing` (sing the lead with the harmonies around you), solo
`backing` to learn a harmony part, or leave out `bass` (or `drums`) to play it yourself.

## Run

```sh
cd stems
cargo run --release -- ~/Downloads/song.mp4              # writes "song (stems)/" next to the file
cargo run --release -- song.mp3 --out /tmp/song-stems   # choose the folder
cargo run --release -- song.m4a --cpu                   # without Core ML
cargo run --release -- song.mp3 --guitar-piano          # guitar and piano too, cleaner drums and bass (Demucs, slower)
cargo run --release -- song.mp3 --best-vocals           # cleaner voices (Mel-Band RoFormer, slower)
cargo run --release -- eval <MUSDB18 test folder>       # score the separation (below)
```

- Any file ffmpeg reads (mp4, mp3, m4a, wav, flac...). Needs `ffmpeg` on the PATH (`brew install ffmpeg`).
- The first run downloads the four models (180 MB) into `~/.cache/ktv-stems` (`STEMS_MODELS` to put them elsewhere) and
  checks them against a pinned blake3.
- Output is 44.1 kHz stereo 32-bit float WAV (about 60 MB per 3 minutes per file).

On this Mac (M5 Pro) a 3-minute song splits in 21 s; 45 s with `--guitar-piano`, 78 s with `--best-vocals` and 96 s
with both (`stems/bench/001_separation.md`). Demucs and RoFormer run on the CPU: Core ML took minutes per 7.8 s
segment of the Demucs graph, and compiled the RoFormer one for 1.5 to 2 minutes at every start. The first run with
either flag downloads its model (Demucs 258 MB, RoFormer 464 MB).

## Separation quality

`stems eval <path>` splits every song at `path` and compares each stem with the song's real one (SDR in dB, the Music
Demixing challenge measure; `src/eval/`). `path` is a folder of MUSDB18 `.stem.mp4` files (vocals, music, drums, bass,
other), or MoisesDB: its zip, read in place (83 GB, no need to unpack), or the folder it unpacks to. MoisesDB songs
also score the lead and backing vocals (lead male / female singer tracks against the background vocals and choir),
guitar and piano; stems a song does not have (or has below -50 dB) are not scored. `--tracks <n>` for fewer songs,
`--seconds <n>` for that long a part of each (where its backing vocals are loudest), `--guitar-piano` to score
Demucs, `--best-vocals` for RoFormer. The lead / backing model is scored on each vocal model's voices and on the real
voices (how good it is alone). On the 50 MUSDB18 test songs (7 s clips, Zenodo record 3270814, research use only, not
in the repo):

| stem | v0.51 | now | with `--best-vocals` / `--guitar-piano` |
|---|---:|---:|---:|
| vocals | 10.57 | 10.71 | 11.63 (RoFormer) |
| music (song minus vocals) | 14.47 | 14.73 | 15.75 (RoFormer) |
| drums | 6.80 | 6.80 | 9.54 (Demucs) |
| bass | 6.47 | 6.47 | 8.11 (Demucs) |
| other | 4.99 | 4.99 | 6.06 (Demucs) |

The default now runs the vocal model on chunks twice as often, averaged (overlap 2); with `--guitar-piano` Demucs does
the drums and bass of every split, also when guitar and piano are not asked for. Tried and left out: UVR's "denoise"
(each chunk also upside down, +0.03 dB for twice the time), averaging Voc FT or the MDX-Net drums and bass with Demucs
(lower than the better one alone), RoFormer with overlap 2 (lower). Every run is in `stems/bench/`.

`--cpu` keeps every model on the CPU (the default split then took 107 s, on a busy machine). Before 0.48 it did not:
left alone, ONNX Runtime on a Mac adds Core ML by itself, so the earlier "19 s on the CPU" figure was Core ML too.

## Stem mixer page (`/stems.html`)

The web app's **Settings → Stem Mixer → Open** opens a page that uploads a song to a helper on this computer and plays
the stems back together:

```sh
cd stems
cargo run --release -- serve        # http://127.0.0.1:7878, loads the models once; Ctrl+C to stop
cargo run --release -- serve --guitar-piano   # and offer guitar and piano on the page
```

- Drop a file on the page (or choose one): it goes to the helper over the loopback address only, is split, and the
  lead, backing and music come back as WAV. Progress shows both steps.
- **Guitar and piano too** (shown when the helper runs with `--guitar-piano`): tick it before dropping the file for
  two more rows, guitar and piano; *other* then holds the strings, synths and the rest.
- Five rows: lead vocal, backing vocals, drums, bass, other (seven with guitar and piano). Per stem: **Mute**, **Solo** (solo wins over mute), volume 0-150 %, a waveform (click to jump), **Download**.
- **Play / Pause** (Space), a position slider, and **Set A / Set B / Loop A-B**: all stems loop sample-exactly together.
- **Speed** 100 / 90 / 80 / 70 / 60 / 50 % at the same pitch: WSOLA in Rust (`stretch/src/wsola.rs`: 46 ms frames at
  half overlap, each moved up to 5.8 ms to continue the one before), built to WebAssembly as `/stretch.wasm` (52 KB with the file encoders,
  plain C ABI, no bindings generator) and run in a Web Worker (`public/stretch.js` only copies samples in and out).
  The splice points are found once on the mix of all stems and used for every stem, so the stems stay locked
  together. A 3-minute song's three stereo stems take 0.46 s at 50 % (the earlier JavaScript took 0.77 s); a 20 s
  clip's stems were ready in 0.2 s in Chrome. Place, loop and song length stay in song time.
- **Key** ♭ Lower / ♯ Higher (or `[` / `]`), half a step at a time up to 6 each way, at any speed: every stem is
  stretched to `speed / factor` (factor = 2^(semitones/12)) by the same WSOLA, then read `factor` samples per sample by
  a band-limited resampler (`stretch/src/resample.rs`: windowed sinc, Kaiser window, 512-phase table, cut-off lowered
  when reading faster so nothing folds back). Same plan and resampling for every stem, so they stay locked. A
  3-minute song's three stereo stems move +3 in 0.75 s (wasm in node); a 20 s clip's five stems in 0.8 s in Chrome.
  Voices move with their formants (a big shift sounds thinner or deeper than a real singer in that key).
- **Duet**: when two people share the lead (a male and a female singer, say), press **1** or **2** (or *Singer 1 / 2
  from here*) as each one starts singing, also while it plays (a tap counts 0.15 s earlier, for reaction time). The
  lead row becomes *Lead – singer 1* and *Lead – singer 2*, cut at the turns with a 30 ms fade (the two add up to the
  lead), so muting one leaves the other's part to sing along to. Click a turn on the lane to give it to the other
  singer; *Clear* undoes it. Turns are saved per song on this device (`ktv.stems.duet.v1`); a singer's part downloads
  as a WAV made in the page. Lines sung by both at once stay with whoever has that turn.
- **Save what you hear**: **FLAC** or **WAV** downloads the mix as it plays now: mutes, solo, volumes, speed, key and
  duet parts, and only the A-B part while the loop is on. Made in the worker by Rust (`stretch/src/export.rs`): the
  stems added at their gains, turned down as a whole if the sum would clip (never clipped), triangular dither to 16
  bits, then a 16-bit WAV or a FLAC file from a small encoder written here (`stretch/src/flac.rs`: fixed predictors,
  partitioned Rice coding, the best stereo mode per 4096-sample block; about 77 % of the WAV size on a MUSDB18 clip,
  where ffmpeg gets 73 %). A 3-minute mix of six stems to FLAC takes 0.4 s (wasm in node). The name says what is not
  as in the song: `Song - mix (70%, key +2, 1.05-1.30).flac`.
- Chrome asks once whether the site may reach apps on this device (Local Network Access): allow it. If it was
  refused, the page says where to allow it. Tested in Chrome; Safari and Firefox may block a secure page from calling
  `http://127.0.0.1`.

The helper (`src/serve/`, `tiny_http`):

| Request | Answer |
|---|---|
| `GET /health` | `{ "stems": "<version>", "guitar_piano": bool, "demucs": bool, "best_vocals": bool }` (`demucs`: drums and bass come from Demucs, one `guitar` step) |
| `POST /jobs` (body: the file, max 512 MB; `?guitar_piano=1` for guitar and piano, else 400 without `--guitar-piano`) | `202 { "id": n }`, split one job at a time |
| `GET /jobs/<n>` | `queued` / `running` (`step`: `voices`, `lead`, then `drums` and `bass`, or `guitar` when Demucs is loaded; `done`/`total` chunks) / `done` (`files`) / `failed` (`error`) |
| `GET /jobs/<n>/<stem>.wav` | a finished stem (`vocals`, `lead`, `backing`, `music`, `drums`, `bass`, `guitar`, `piano`, `other`), if the job made it |

It listens on 127.0.0.1 only, answers only the live site and `wrangler dev` origins (`--allow-origin <url>` adds one),
and only when addressed as `127.0.0.1:<port>` or `localhost:<port>`, so another website cannot use it, also not by
DNS rebinding. Uploads go to a temp folder and are deleted once decoded; the last three jobs' stems are kept, older
ones deleted. The page is a plain script (`public/stems.js`) like the phone pages; the site's CSP allows
`connect-src http://127.0.0.1:7878` for it.

Why duet turns are marked by hand: on the test song (a male / female duet) both singers' notes fall in the same range
(MIDI 57-67), so grouping the lead's notes by pitch (the app's McLeod detector) split off phrase endings, not singers,
and grouping by timbre (MFCC, k-means) did the same with weak separation (between / within 1.7). Neither could be
trusted, so the page asks the person who knows the song.

## How it works

Four MDX-Net models from Ultimate Vocal Remover's public release, run with ONNX Runtime (`ort`) in Rust
(`src/split.rs`):

1. **UVR-MDX-NET Voc FT** takes the song and gives the voices; the music is the song minus the voices. With
   `--best-vocals`, **Mel-Band RoFormer** (Kimberley Jensen, MIT; the float16 ONNX export by audiojs on Hugging Face)
   does it instead: the same spectrogram in and out (2048-point STFT, hop 441, all 1025 bins, 8 s chunks), so it runs
   through the same code as the MDX-Net models.
2. **UVR-MDX-NET Karaoke 2** takes the voices. Its output is "everything but the lead", which fed voices alone is the
   backing; the lead is the voices minus the backing.
3. **KUIELab drums** (Music Demixing Challenge 2021) takes the music and gives the drums.
4. **KUIELab bass** takes the music without the drums and gives the bass; `other` is what is left.

With `--guitar-piano`, steps 3 and 4 are replaced by one (for every split, as it scores better): **Hybrid Transformer Demucs, 6 sources** (`htdemucs_6s`, MIT,
as exported to ONNX by StemSplit on Hugging Face) takes the music in 7.8 s segments that overlap by a quarter and fade
linearly into each other (`src/demucs.rs`, after the export's `infer.py`; the model holds its own STFT, so it takes
and gives plain samples). Drums, bass, guitar and piano are its outputs; `other` is the music minus those four, so
the stems still add up (Demucs' own six sum to the music within -34 dB of it; its small vocal output falls into
`other`). On the test song (a guitar band): guitar -19.7 dB, drums -19.8, bass -19.5 (-63 dB above 2 kHz), piano
-40 dB (little piano in it), against the music at -13.4 dB.

On the test song the bass stem holds almost nothing above 2 kHz (-66 dB) and `other` sits in the mids (-28 dB below
200 Hz against -16.5 dB overall).

Each model works on a spectrogram: the song in chunks of 255 hops (1024 samples each), an STFT matching
`torch.stft(center=True)` (`src/spec.rs`, `rustfft`), the lowest `dim_f` bins in, the model's spectrogram out and back
to sound, half a window trimmed from each end of every chunk (`src/mdx.rs`, after UVR's `demix_base`). The vocal
model's chunks start every half chunk and are averaged, each weighted to fade towards its ends. Model shapes
and gains come from UVR's model data (`src/models.rs`).

## Limits

- Lead and backing split cleanly where the harmony sits apart from the lead; a harmony in unison or in the lead's
  range partly stays in `lead.wav`.
- Guitars and keys stay together in `other` unless `--guitar-piano` is on. Demucs' guitar and piano are its weakest
  sources: on MoisesDB (Moises' published benchmark, `moises-ai/moises-db` `benchmark/htdemucs6.csv`, 88 songs) its
  median SDR is guitar 3.2 dB and piano 1.6 dB, against drums 11.3, bass 12.1 and vocals 9.4; a keyboard sound close
  to a guitar can land in either.
- The MDX-Net model files carry no licence statement, so they are downloaded from UVR's release on each machine and
  never committed or served. The Demucs and RoFormer exports are MIT but 258 and 464 MB, so they are downloaded the
  same way.
- The scores are on MUSDB18: the UVR models' and RoFormer's training data are not published, so they may have heard
  those songs (Demucs did not). Treat the gaps between ways as the guide, not the numbers.
- Use it on files you have the right to use. It does not fetch songs: downloading YouTube audio is against YouTube's
  terms, which is why the web app has no such feature (roadmap, Phase 2).

## Tests

- `cargo test` in `stems/` (CI job "Stems tool tests + clippy"): STFT round trip, chunking at any length with a
  pass-through model, `compensate` and the `dim_f` cut-off, the lead / backing / music arithmetic with stand-in models,
  the guitar / piano split and its refusal without Demucs, Demucs drums and bass whenever it is loaded, overlapping chunks and denoise keeping what the model gives at any length (and denoise cancelling what a stand-in model adds either way), Demucs segments fading together without a seam at any
  length, decoding; the helper's routes and origin / host checks, and whole jobs over HTTP (upload, progress, stems,
  guitar and piano on request and refused by a helper without them, a file ffmpeg cannot read, pruning). The models themselves are not run in CI (not committed).
- `tests/stems_page.test.cjs`: mute / solo / volume, progress, peaks, loop marks, and the mixer's lockstep playback
  with a fake AudioContext; the port, stem names and CSP entry match the helper.
- `cargo test --release` in `stretch/` (CI job "Stem mixer stretch"): a stretched tone keeps its pitch and level at
  90 / 75 / 50 %, stretched stems add up to the stretched song, the splice plan stays within reach, timing; FLAC files
  decode (with `claxon`, an independent decoder) to exactly the 16-bit samples at any length and for silence, a
  constant, loud noise and one-sided sound, mid/side for mono, WAV header and samples, the mix at its gains and turned
  down rather than clipped.
- `tests/stretch.test.cjs` (same CI job, after the wasm build): the same through the worker glue and the real
  `stretch.wasm`, and that the wasm memory is given back after each stretch; a saved WAV is the stems at their gains
  (mono on both sides, muted left out), a saved FLAC is FLAC and smaller, and a 3-minute six-stem mix saves in time.
- e2e "stem mixer": the Settings link, a refused then granted Local Network Access, a stand-in helper on port 7878, a
  dropped file, solo, play, A-B loop, half speed (song time runs at half the listening time), downloads, the key, saving the mix as WAV and FLAC, duet turns,
  and a second song with guitar and piano (seven rows) in headless Chrome.

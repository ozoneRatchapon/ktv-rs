# Stems: split a song for practice

`stems/` is a command-line tool, separate from the web app, that splits a song file into four WAV files:

| File | Holds |
|---|---|
| `vocals.wav` | every voice: lead and backing |
| `lead.wav` | the lead voice |
| `backing.wav` | backing vocals and harmonies |
| `music.wav` | everything but the voices |

`vocals` = `lead` + `backing`, and `vocals` + `music` = the song, sample for sample. Practise with `music` (sing the
lead), `music` + `backing` (sing the lead with the harmonies around you), or solo `backing` to learn a harmony part.

## Run

```sh
cd stems
cargo run --release -- ~/Downloads/song.mp4              # writes "song (stems)/" next to the file
cargo run --release -- song.mp3 --out /tmp/song-stems   # choose the folder
cargo run --release -- song.m4a --cpu                   # without Core ML
```

- Any file ffmpeg reads (mp4, mp3, m4a, wav, flac...). Needs `ffmpeg` on the PATH (`brew install ffmpeg`).
- The first run downloads the two models (120 MB) into `~/.cache/ktv-stems` (`STEMS_MODELS` to put them elsewhere) and
  checks them against a pinned blake3.
- Output is 44.1 kHz stereo 32-bit float WAV (about 60 MB per 3 minutes per file).

On this Mac (M5 Pro) a 170 s song took 9 s with Core ML and 19 s on the CPU alone; the two outputs differ by -74 dB RMS
(inaudible).

## How it works

Two MDX-Net models from Ultimate Vocal Remover, run with ONNX Runtime (`ort`) in Rust:

1. **UVR-MDX-NET Voc FT** takes the song and gives the voices; the music is the song minus the voices.
2. **UVR-MDX-NET Karaoke 2** takes the voices. Its output is "everything but the lead", which fed voices alone is the
   backing; the lead is the voices minus the backing.

Each model works on a spectrogram: the song in chunks of 255 hops (1024 samples each), an STFT matching
`torch.stft(center=True)` (`src/spec.rs`, `rustfft`), the lowest `dim_f` bins in, the model's spectrogram out and back
to sound, half a window trimmed from each end of every chunk (`src/mdx.rs`, after UVR's `demix_base`). Model shapes
and gains come from UVR's model data (`src/models.rs`).

## Limits

- Lead and backing split cleanly where the harmony sits apart from the lead; a harmony in unison or in the lead's
  range partly stays in `lead.wav`.
- It does not split the instruments (drums, bass, guitar, keys). That needs Demucs, which has no published ONNX file.
- The model files carry no licence statement, so they are downloaded from UVR's release on each machine and never
  committed or served.
- Use it on files you have the right to use. It does not fetch songs: downloading YouTube audio is against YouTube's
  terms, which is why the web app has no such feature (roadmap, Phase 2).

## Tests

`cargo test` in `stems/` (CI job "Stems tool tests + clippy"): STFT round trip, chunking at any length with a
pass-through model, `compensate` and the `dim_f` cut-off, the lead / backing / music arithmetic with stand-in models,
and decoding. The models themselves are not run in CI (not committed).

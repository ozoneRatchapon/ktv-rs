# 001 Separation quality (2026-12-23)

How clean each way of splitting is, scored on songs whose real stems are known: the 50 test songs of MUSDB18 (the
7-second clips, `MUSDB18-7-STEMS.zip` from Zenodo record 3270814, kept outside the repo; research use only). SDR in dB
over each whole clip (the Music Demixing challenge measure, `stems/src/eval.rs`), median and mean over the songs;
higher is better. Apple M5 Pro.

```sh
cd stems && cargo run --release -- eval ~/.cache/ktv-eval/data/test --guitar-piano --best-vocals   # (v0.52: STEMS_EVAL_ROFORMER=1 for RoFormer)
```

Caveats: the clips are AAC, the training data of the UVR MDX-Net models and of the RoFormer is not published (they may
have heard these songs; Demucs did not, MUSDB18 test is held out from its training), and lead / backing cannot be
scored (MUSDB18 has one vocal stem).

## Results

| stem: way | median SDR (dB) | mean | songs |
|---|---:|---:|---:|
| bass: MDX-Net | 6.47 | 6.02 | 50 |
| drums: MDX-Net | 6.80 | 7.03 | 50 |
| music: RoFormer fast | 15.75 | 15.84 | 50 |
| music: RoFormer overlap 2 | 15.66 | 15.71 | 50 |
| music: denoise | 14.50 | 14.66 | 50 |
| music: fast | 14.47 | 14.62 | 50 |
| music: overlap 2 | 14.73 | 14.81 | 50 |
| music: overlap 2 + denoise | 14.78 | 14.85 | 50 |
| other: MDX-Net | 4.99 | 4.12 | 50 |
| vocals: RoFormer fast | 11.63 | 11.28 | 50 |
| vocals: RoFormer overlap 2 | 11.45 | 11.14 | 50 |
| vocals: denoise | 10.60 | 9.99 | 50 |
| vocals: fast | 10.57 | 9.95 | 50 |
| vocals: overlap 2 | 10.71 | 10.15 | 50 |
| vocals: overlap 2 + denoise | 10.74 | 10.19 | 50 |

| way | seconds, all songs |
|---|---:|
| drums + bass: MDX-Net | 18.9 |
| vocals: RoFormer fast | 62.0 |
| vocals: RoFormer overlap 2 | 99.1 |
| vocals: denoise | 28.5 |
| vocals: fast | 16.8 |
| vocals: overlap 2 | 23.1 |
| vocals: overlap 2 + denoise | 45.6 |


"fast": one model run per chunk (what v0.51 did). "overlap 2": chunks twice as often, averaged with fades.
"denoise": each chunk also run upside down and averaged. "MDX-Net" drums / bass: KUIELab's models on the music, bass
from the music without the drums. "Demucs": htdemucs_6s on the music the vocal model leaves; "on the song": on the
whole mix. "mean": the average of two estimates. Times add up all 50 clips; RoFormer ran on Core ML in this run (it
runs on the CPU in the tool, see below).

## What changed (v0.52.0)

- Vocals, default: overlap 2 (+0.14 dB, 1.4 times this step's time). Denoise adds 0.03 dB more for 2 times: not used.
- Vocals, `--best-vocals`: Mel-Band RoFormer, +1.06 dB vocals and +1.28 dB music over v0.51. Its overlap 2 scored
  lower (11.45), so one run per chunk.
- Drums and bass: Demucs whenever it is loaded (`--guitar-piano`), also for splits without guitar and piano: drums
  +2.74 dB, bass +1.64, other +1.07 over the MDX-Net models. Averaging the two was worse than Demucs alone.
- Averaging RoFormer-less vocals with Demucs' vocals lowered them (10.28 against 10.57): not used.

## Split time, a 3-minute song (26 MUSDB18 test mixes in a row, 177 s)

| models | seconds |
|---|---:|
| default (v0.51: 20) | 21 |
| `--guitar-piano` | 45 |
| `--best-vocals` | 78 |
| `--best-vocals --guitar-piano` | 96 |

RoFormer runs on the CPU: on Core ML it compiled for 1.5 to 2 minutes at every start (90 s on the GPU alone), and its
compiled-model cache (`ModelCacheDirectory`, 3.6 GB) failed when run ("Feature ... is required but not specified").

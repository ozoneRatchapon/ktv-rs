# 002 MoisesDB: lead / backing, guitar, piano (2026-12-30)

The first 60 songs of MoisesDB (its zip read in place), 20 s of each where the backing vocals are loudest. SDR in dB,
median and mean; higher is better. Apple M5 Pro, about 12 GB peak.

```sh
cd stems && cargo run --release -- eval <moisesdb.zip> --tracks 60 --seconds 20 --guitar-piano
```

What it says:
- Demucs is the better drums and bass here too (+2.6 and +3.1 dB over MDX-Net); the mean of both is worse than Demucs.
- Guitar (4.6) is usable for learning a part, piano (2.6) is weak.
- **Backing vocals are poor: 0.1 dB, and only 0.4 dB even from the real voices**, so the lead / backing model is the
  limit, not the vocal model. The place to improve next.
- Not scored: `--best-vocals` (both RoFormers). It reached 23 GB and stopped making progress after 2 songs, so it was ended.

| stem: way | median SDR (dB) | mean | songs |
|---|---:|---:|---:|
| backing: KARA 2 on Voc FT | 0.11 | 1.33 | 60 |
| backing: KARA 2 on the real voices | 0.40 | 3.03 | 60 |
| bass: Demucs | 11.80 | 11.51 | 59 |
| bass: MDX-Net | 8.71 | 7.91 | 59 |
| bass: mean of both | 11.11 | 10.38 | 59 |
| drums: Demucs | 10.34 | 10.22 | 60 |
| drums: MDX-Net | 7.72 | 7.91 | 60 |
| drums: mean of both | 9.51 | 9.68 | 60 |
| guitar: Demucs | 4.59 | 4.31 | 53 |
| music: Voc FT fast | 14.70 | 14.61 | 60 |
| music: Voc FT overlap 2 | 14.85 | 14.69 | 60 |
| other (guitar / piano out): Demucs (rest) | -0.06 | -0.38 | 15 |
| other: Demucs (rest) | 6.53 | 6.16 | 60 |
| other: MDX-Net | 5.47 | 4.65 | 60 |
| piano: Demucs | 2.56 | 2.54 | 22 |
| vocals: Voc FT fast | 10.63 | 11.44 | 60 |
| vocals: Voc FT overlap 2 | 10.93 | 11.52 | 60 |

| way | seconds, all songs |
|---|---:|
| demucs on the music | 214.5 |
| drums + bass: MDX-Net | 37.8 |
| lead / backing: KARA 2 | 47.5 |
| vocals: Voc FT fast | 36.0 |
| vocals: Voc FT overlap 2 | 62.1 |

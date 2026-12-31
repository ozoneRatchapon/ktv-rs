# 011: The karaoke room: whose turn is it

Owner (2026-12-30): back to the karaoke room. The queue did not know who asked for a song ("📱 Phone"), so with several
people someone had to keep asking whose song it is.

## Status
- [x] K1. Singer names: typed once on the phone, or on a queue card at the booth; shown in the queue, TV strip and
  player, said by the MC, put on the solo score (not in a duet: nobody said which mic is whose)
- [x] K2. Fair turns (Queue tab, off by default): `src/booth/turns.rs`
- [x] K3. A phone sees its own songs and how many go before, removes or changes them, keeps favourites
- [x] K4. A break between songs: next singer's name and a 5-10 s countdown, below the video (Queue tab, 8 s by default):
  `src/booth/song_break.rs`, `src/components/song_break.rs`
- [x] K5. Cheers from phones (👏 ❤️ 🔥), below the video: `src/booth/cheers.rs`, `src/components/cheer_strip.rs`; own rate limit,
  taps gathered to one message a second
- [x] K6. End-of-night summary to share (Queue tab, "Tonight"): `src/night/`; picture drawn in the browser, nothing uploaded

## How it works
- Whose song: each phone keeps a random secret (`ktv.phone.v1`) and sends it with its commands. The room object turns
  it into `owner_tag(room, secret)`; only the tag reaches the booth and the other phones, so seeing a tag does not let
  anyone change that song. Tags differ per room.
- Rounds: a singer's first waiting song is round 1, the next round 2; being on stage counts as one. Same name in any
  case = same singer, else same phone. Songs with no name each count as a new singer's first.
- Naming a song or turning fair turns on re-sorts the whole queue, which undoes ▲ ▼ moves; a new request only finds
  its own place.

Limits: names are not checked for bad words (the host can change them); someone can give two names to get more turns.

#!/usr/bin/env python3
"""Build assets/library.json: every official karaoke upload from the labels' own channels.

Superseded by the Rust port, which the weekly refresh runs:
  cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin harvest_library
This file stays while tools/match_mv.py imports CHANNELS and to_json from it; tests/harvest_library_test.py
(RustPort) keeps both writing the same bytes from the same listing. Change a channel in both places.

Reads video metadata only (id, title, length) with `yt-dlp --flat-playlist`; nothing is downloaded.
Each title is parsed into song title / artist (and GMM's romanised title as a search alias). Longplays,
medleys and titles that do not parse are skipped, as are videos already in the curated
assets/catalog.json and duplicate uploads of the same song (the upload that already has a code is kept, so a
re-upload never takes a song's code). Every video is checked for embedding with
YouTube oEmbed (same rule as tools/oembed.py), so the app never lists a song it cannot play.

Keypad codes are stable: a video keeps the code it got in the previous assets/library.json, and new
videos take the next free code in their channel's range. A code whose video leaves the library is recorded
in tools/retired_codes.json and never given out again, so a keypad code always means one song.

Usage: python3 tools/harvest_library.py [--skip-embed-check] [--dump-listings FILE | --listings FILE]
  --dump-listings FILE  also write what yt-dlp listed (channel, id, seconds, title per line, tab-separated)
  --listings FILE       read that file instead of asking YouTube (a replay, for comparing with the Rust port)
  KTV_ROOT=DIR          read and write DIR/assets/... and DIR/tools/retired_codes.json instead of this repo's
"""
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oembed import status  # noqa: E402  (oEmbed: 200 = public + embeddable)

ROOT = os.environ.get("KTV_ROOT") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
CATALOG = os.path.join(ROOT, "assets", "catalog.json")
LIBRARY = os.path.join(ROOT, "assets", "library.json")
GUIDES = os.path.join(ROOT, "assets", "mv_guides.json")  # karaoke video id -> original-vocal guide (tools/match_mv.py)
RETIRED = os.path.join(ROOT, "tools", "retired_codes.json")  # {"code": "youtube id it belonged to"}

MIN_SECS, MAX_SECS = 60, 600  # shorter: teasers/Shorts; longer: longplays and medleys
# "มีเสียงร้อง" = with the singer's vocals, i.e. not a karaoke track
SKIP_WORDS = re.compile(r"longplay|best hits|song book|medley|non-?stop|รวมเพลง|มีเสียงร้อง", re.I)
TAG = re.compile(r"\s*\[[^\]]*\]\s*")
UNCLOSED_TAG = re.compile(r"\s*\[[^\]]*$")  # "ศิลปิน [ Original Karaoke" (no closing bracket)
# "Uploaded", "Original Karaoke ]", "( Original Karaoke )", "[ Original Karaokeo ]" at the end
TRAILER = re.compile(r"\s*[\[({]?\s*(Uploaded|Original Karaoke\w*)\s*[\])}]?$", re.I)
GMM_EVENT = re.compile(r"\s*\([^)]*GMM GRAMMY[^)]*\)")  # "(ซนซน 40 ปี GMM GRAMMY)"
# "คาราโอเกะ " before the title; GMM sometimes typed a stray Thai vowel or tone mark ahead of it ("ึคาราโอเกะ")
KARAOKE_PREFIX = re.compile(r"^[\u0E31\u0E34-\u0E3A\u0E47-\u0E4E]*คาราโอเ+กะ\s*")
LOOSE_DASH = re.compile(r"(?<=\S)\s+-(?=[^\s-])|(?<=[^\s-])-\s+(?=\S)")
ROMANISED = re.compile(r"\s*\(([A-Za-z0-9' .,&!?-]*-[A-Za-z0-9' .,&!?-]*)\)\s*")


def parse_gmm(title):
    """`คาราโอเกะ ชื่อเพลง (Rom-an-ised) - ศิลปิน [ Original Karaoke ]` -> (title, artist, alias)."""
    text = KARAOKE_PREFIX.sub("", title).replace(" – ", " - ")
    text = UNCLOSED_TAG.sub("", TAG.sub(" ", text))
    text = GMM_EVENT.sub("", TRAILER.sub("", text.strip()))
    match = ROMANISED.search(text)
    alias = ""
    if match:
        alias = re.sub(r"\s+", " ", match.group(1).replace("-", " ")).strip()
        head, tail = text[: match.start()], text[match.end():]
        # "ชื่อ (Rom-an) - ศิลปิน", or the dash was dropped: "ชื่อ (Rom-an)ศิลปิน"
        text = f"{head} - {tail[2:] if tail.startswith('- ') else tail.lstrip('- ')}"
    elif " - " not in text:  # the separator missing a space: "ชื่อ -ศิลปิน", "ชื่อ- ศิลปิน"
        text = LOOSE_DASH.sub(" - ", text, count=1)
    return split_dash(text) + (alias,) if " - " in text else None


def parse_title_first(title):
    """MuzikMove: `ชื่อเพลง (Alt) - ศิลปิน [คาราโอเกะ]`."""
    text = TAG.sub(" ", title).strip()
    return split_dash(text) + ("",) if " - " in text else None


def parse_artist_first(title):
    """Whattheduck: `ศิลปิน - ชื่อเพลง (Alt) [Official Karaoke]`."""
    text = TAG.sub(" ", title).strip()
    if " - " not in text:
        return None
    artist, song = split_dash(text)
    # "นาฬิกาทราย (sign) | SPECIAL VERSION" -> "นาฬิกาทราย (sign) (Special Version)"
    song = re.sub(r"\s*\|\s*(.+)$", lambda m: f" ({m.group(1).strip().title()})", song)
    return song, artist, ""


def parse_title_colon(title):
    """RS: `ชื่อเพลง : ศิลปิน [Official Karaoke]`."""
    text = TAG.sub(" ", title).strip()
    if " : " not in text:
        return None
    song, artist = (part.strip() for part in text.split(" : ", 1))
    return song, artist, ""


def parse_smallroom(title):
    """Smallroom: `ศิลปิน - ชื่อเพลง | English title [Karaoke]` (the English title becomes the alias), or
    `ศิลปิน "ชื่อเพลง" [Karaoke]`."""
    text = TAG.sub(" ", title).replace(" – ", " - ").strip()
    quoted = re.fullmatch(r'(.+?)\s+"([^"]+)"', text)
    if " - " in text:
        artist, song = split_dash(text)
    elif quoted:
        artist, song = quoted.group(1).strip(), quoted.group(2).strip()
    else:
        return None
    song, _, alias = (part.strip() for part in song.partition(" | "))
    return song, artist, alias


# "| OFFICIAL KARAOKE", "OFFICIAL KARAOKE" or "(Official Karaoke)" at the end
LIT_TRAILER = re.compile(r"\s*(\|\s*|\(\s*)?official karaoke\s*\)?\s*$", re.I)
PIANO_VERSION = re.compile(r"\s*(visualizer\s+)?piano\s+ver\.?\s*$", re.I)
ENGLISH_PAREN = re.compile(r"\s*\(([A-Za-z0-9' .,&!?-]+)\)\s*$")


def parse_lit(title):
    """LIT Entertainment / PiXXiE: `[member] PiXXiE - ชื่อเพลง (English) | OFFICIAL KARAOKE` (Scrubb's channel:
    `Scrubb - ชื่อเพลง (English) (Official Karaoke)`). The English title
    in brackets becomes the alias; a piano version keeps "(Piano Ver.)" in the title so it is not taken for
    the original."""
    text = LIT_TRAILER.sub("", title).strip()
    if " - " not in text or text == title.strip():
        return None
    artist, song = split_dash(text)
    piano = bool(PIANO_VERSION.search(song))
    song = PIANO_VERSION.sub("", song)
    alias = ""
    match = ENGLISH_PAREN.search(song)
    if match and song[: match.start()].strip():
        alias, song = match.group(1).strip(), song[: match.start()].strip()
    if piano:
        song += " (Piano Ver.)"
    return song, artist, alias


# Artist names a label spells differently from the artist's own channel
ARTIST_SPELLING = {"scrubb": "Scrubb"}
TERO_TRAILER = re.compile(r"\s*\|\s*คาราโอเกะ\s*「[^」]*」\s*$")


def parse_tero(title):
    """TERO MUSIC: `ศิลปิน - ชื่อเพลง | คาราโอเกะ「Hits Karaoke」`."""
    text = TERO_TRAILER.sub("", title).strip()
    if text == title.strip() or " - " not in text:
        return None
    artist, song = split_dash(text)
    return song, ARTIST_SPELLING.get(artist.lower(), artist), ""


ONE31_TAG = re.compile(r"\s*【\s*(OFFICIAL\s+)?KARAOKE\s*】\s*$", re.I)
ONE31_DRAMA = re.compile(r"\s*\[(?:เพลงจากละคร\s*|OPV\s+)([^\]]+)\]\s*")


def parse_one31(title):
    """one31 (drama songs): `ชื่อเพลง [เพลงจากละคร…] - ศิลปิน【OFFICIAL KARAOKE】`, or
    `oneMV l ชื่อเพลง - ศิลปิน [OPV ละคร] #tag | one31【KARAOKE】`. The drama's name becomes the alias."""
    if not ONE31_TAG.search(title):
        return None
    text = ONE31_TAG.sub("", title)
    text = re.sub(r"^oneMV\s+l\s+", "", text)
    text = re.sub(r"\s*\|\s*one31\s*$", "", text)
    text = re.sub(r"\s*#\S+", "", text)
    drama = ONE31_DRAMA.search(text)
    alias = drama.group(1).strip() if drama else ""
    text = ONE31_DRAMA.sub(" ", text).strip()
    if " - " not in text:
        return None
    song, artist = split_dash(text)
    return song.strip("“”\"' "), artist, alias


VEVO_KARAOKE = re.compile(r"(.+?)\s+-\s+(.+?)\s*\(Official Karaoke\)(?:\s+ft\.?\s+(.+?))?\s*", re.I)


def parse_vevo(title):
    """An artist's own VEVO channel: `Artist - ชื่อเพลง (English) (Official Karaoke) ft. Guest`. Its lyric videos and
    music videos have no "(Official Karaoke)" tag and are skipped. The English title in brackets becomes the alias;
    a guest stays in the artist."""
    match = VEVO_KARAOKE.fullmatch(title.strip())
    if not match:
        return None
    artist, song, guest = (part.strip() if part else "" for part in match.groups())
    alias = ""
    paren = ENGLISH_PAREN.search(song)
    if paren and song[: paren.start()].strip():
        alias, song = paren.group(1).strip(), song[: paren.start()].strip()
    return song, f"{artist} ft. {guest}" if guest else artist, alias


PARTY_TYME = re.compile(r"(.+?)\s+-\s+(.+?)\s*\(Karaoke Version\)", re.I)


def parse_party_tyme(title):
    """Party Tyme Karaoke: `Artist - Title (Karaoke Version)`."""
    match = PARTY_TYME.fullmatch(title.strip())
    return (match.group(2).strip(), match.group(1).strip(), "") if match else None


# MEAN: "MEAN - ผู้ชมที่ดี | Viewer [Karaoke]", "MEAN - ตัวแถม (Extra) l คาราโอเกะ คีย์ผู้หญิง" (a pipe or a lowercase L)
MEAN_KARAOKE = re.compile(r"(MEAN)\s+-\s+(.+?)\s+[|l]\s+(.*?)\s*(?:\[Karaoke\])?", re.I)


def parse_mean(title):
    """MEAN band's own channel: `MEAN - ชื่อเพลง | English [Karaoke]`. Its female-key upload keeps "(คีย์ผู้หญิง)" in
    the title, so it stays a song of its own beside the original key."""
    match = MEAN_KARAOKE.fullmatch(title.strip())
    if not match:
        return None
    artist, song, rest = match.groups()
    alias = "" if re.search(r"karaoke|คาราโอเกะ", rest, re.I) else rest.strip()
    if "คีย์ผู้หญิง" in rest:
        song = f"{song} (คีย์ผู้หญิง)"
    return song.strip(), artist, alias


def parse_karaoke_version(title):
    """Believe Records: `ศิลปิน - ชื่อเพลง Karaoke version`."""
    match = re.fullmatch(r"(.+?)\s+-\s+(.+?)\s+Karaoke version", title.strip(), re.I)
    return (match.group(2).strip(), match.group(1).strip(), "") if match else None


def parse_lipta(title):
    """Lipta's own channel, three layouts: `ทักครับ - Lipta feat. X (KARAOKE)`, `[Karaoke] Lipta - หมอกร้าย feat. X`,
    `Lipta - ไม่คิด [Karaoke]`. A guest after the title joins the artist."""
    text = re.sub(r"\s*[\[(]\s*karaoke\s*[\])]\s*", " ", title, flags=re.I).strip()
    if " - " not in text:
        return None
    left, right = split_dash(text)
    artist, song = (left, right) if "lipta" in left.lower() else (right, left)
    guest = re.search(r"\s+(feat\.?|ft\.?)\s+(.+)$", song, re.I)
    if guest:
        song, artist = song[: guest.start()].strip(), f"{artist} feat. {guest.group(2).strip()}"
    return song, artist, ""


KIA_TAG = re.compile(r"\s*【\s*คาราโอเกะ\s*】\s*")


def parse_kia(title):
    """KIA Midi (unofficial, MIDI arrangements): `ชื่อเพลง 【คาราโอเกะ】 ศิลปิน`. Key-shifted copies (【คีย์ผู้หญิง + 4】)
    are skipped: one upload per song."""
    if "คีย์" in title or not KIA_TAG.search(title):
        return None
    song, artist = (part.strip() for part in KIA_TAG.split(title.strip(), maxsplit=1))
    artist = re.sub(r"\s+", " ", artist)
    return (song, artist, "") if song and artist else None


def parse_singthai(title):
    """SINGTHAI (unofficial): `[KARAOKE] ชื่อเพลง - ศิลปิน | English` (the English title becomes the alias)."""
    text = TAG.sub(" ", title).strip()
    alias = ""
    if " | " in text:
        text, alias = (part.strip() for part in text.split(" | ", 1))
    if " - " not in text:
        return None
    song, artist = split_dash(text)
    return song, artist, alias


def parse_any_karaoke(title):
    """Single unofficial uploads picked by the owner, any of: `ชื่อ - ศิลปิน | คาราโอเกะ`, `ชื่อ (คาราโอเกะ)-ศิลปิน`,
    `ศิลปิน - ชื่อ |【KARAOKE】`, `ชื่อ - ศิลปิน (คาราโอเกะ)`, `ชื่อ - ศิลปิน คาราโอเกะ`. Names are checked by hand when picked."""
    text = re.sub(r"[\[(【]\s*(karaoke|คาราโอเกะ)\s*[\])】]", " ", title, flags=re.I)
    text = re.sub(r"\s*\|\s*(จอฟ้าคาราโอเกะ|คาราโอเกะ)?\s*$", "", text).strip(" |")
    text = re.sub(r"\s+(karaoke|คาราโอเกะ)\s*$", "", text, flags=re.I)
    text = re.sub(r"\s*\|\s*", " ", text)
    text = re.sub(r"\s*-\s*", " - ", text, count=1)
    if " - " not in text:
        return PICKED_NAMES.get(title.strip())
    left, right = split_dash(re.sub(r"\s+", " ", text))
    return left, right, ""


# Picked titles no layout reads: written out by hand
PICKED_NAMES = {"ฉันต้องคู่กับเธอ Room 39  | คาราโอเกะ": ("ฉันต้องคู่กับเธอ", "Room 39", "")}


def parse_artist_first_karaoke(title):
    """`ศิลปิน - ชื่อเพลง (Alt) |【KARAOKE】` (Like Music Studio, unofficial)."""
    parsed = parse_any_karaoke(title)
    return (parsed[1], parsed[0], "") if parsed else None


# Unofficial uploads kept next to the official one: another version people ask for (the duet, not the solo)
KEEP_WITH_OFFICIAL = {"15wU4UD-PTY"}  # ลบไม่ได้ช่วยให้ลืม, INK WARUNTORN X BILLKIN


def song_core(title, artist):
    """Same song across labels: the title without brackets, and the first artist without guests."""
    plain = re.sub(r"\([^)]*\)|\[[^\]]*\]", " ", title)
    lead = re.split(r"\s+(?:feat\.?|ft\.?|x|&|และ)\s+", artist, maxsplit=1, flags=re.I)[0]
    return re.sub(r"\W+", "", plain.lower()) + "|" + re.sub(r"\W+", "", lead.lower())


def split_dash(text):
    left, right = text.split(" - ", 1)
    return left.strip(), right.strip()


# code ranges sit between the curated catalog's (100xx, 200xx) and the Add-URL range (90001+)
CHANNELS = [
    {"name": "GMM Karaoke", "url": "https://www.youtube.com/channel/UCHmKRqvKPYVx23RJ8uF6AtA/videos",
     "codes": (30001, 49999), "intro_skip_secs": 18, "parse": parse_gmm},
    # The playlist stopped being updated: newer "[Official Karaoke]" uploads on the channel are pinned (2026-12-24)
    {"name": "Whattheduck", "url": "https://www.youtube.com/playlist?list=PLGPdaIE_shQBC9qxgROu__RvAPIBIP0LN",
     "videos": ["-6Cc-YRNrRQ", "-rP1pLP5a2U", "RORpei4KnC0", "xbJisx3QAMU"],
     "codes": (50001, 54999), "intro_skip_secs": 0, "parse": parse_artist_first},
    {"name": "Muzik Move Karaoke", "url": "https://www.youtube.com/@MuzikMoveKaraoke/videos",
     "codes": (55001, 59999), "intro_skip_secs": 0, "parse": parse_title_first},
    # Official karaoke playlists the owner picked (2026-09-27)
    {"name": "RS Music", "url": "https://www.youtube.com/playlist?list=PLjDkybQo87xcodQNh4aRmiK01RPPbhYOE",
     "codes": (60001, 64999), "intro_skip_secs": 0, "parse": parse_title_colon},
    {"name": "Smallroom Karaoke", "url": "https://www.youtube.com/playlist?list=PLPwrZWY_sW-g0CW1kQd9WatoRizcOGRS-",
     "codes": (65001, 69999), "intro_skip_secs": 0, "parse": parse_smallroom, "genre": "Indie"},
    # PiXXiE official karaoke playlist the owner picked (2026-09-28): the group's and LIT Entertainment's uploads
    {"name": "LIT Entertainment", "url": "https://www.youtube.com/playlist?list=PLd-f4_Wj4rjzRRrCkogQKcj7sUAOzSLo9",
     "codes": (70001, 70999), "intro_skip_secs": 0, "parse": parse_lit, "genre": "Pop"},
    # Picked by the owner (2026-09-28) as single videos: pinned ids, not a search, so a video YouTube's search stops
    # returning is never retired. one31's are every karaoke upload its search and playlists had that day.
    {"name": "one31", "videos": ["0m9Dh59KgCI", "6XA0eTaHeUk", "Sis5qd-VWP8", "KmJTYS0iqes", "6e2XIykEzmg"],
     "codes": (71001, 71999), "intro_skip_secs": 0, "parse": parse_one31},
    {"name": "SCRUBB MUSIC TUBE", "videos": ["xHQTC-gdOlI", "k3vYtyp6q-w", "Ma0rnk6NSC4", "FQPT54991Mk", "4QkOUvLcNuk",
                                             "wXjQVvAg4oE", "bL1rzmNPjaA"],
     "codes": (72001, 72999), "intro_skip_secs": 0, "parse": parse_lit, "genre": "Indie"},
    {"name": "TERO MUSIC", "videos": ["f1Oo6r7396Q"], "codes": (73001, 73999), "intro_skip_secs": 0, "parse": parse_tero,
     "genre": "Indie"},
    # Picked by the owner (2026-12-24): the artist's own VEVO channel; only its "(Official Karaoke)" uploads count
    {"name": "Tata Young VEVO", "url": "https://www.youtube.com/@tatayoungVEVO/videos",
     "codes": (74001, 74999), "intro_skip_secs": 0, "parse": parse_vevo, "genre": "Pop"},
    # Single video picked by the owner (2026-12-24): pinned id, like one31 and TERO
    {"name": "Party Tyme Karaoke", "videos": ["sDJLTal3zbU"], "codes": (75001, 75999), "intro_skip_secs": 0,
     "parse": parse_party_tyme},
    # Picked by the owner (2026-12-24): the band's and the label's own channels, every karaoke upload they had
    {"name": "MEAN", "videos": ["XhEqhy6WJD4", "fRinThVP9QE", "_1qdhGwJTS8", "ftVjRBmrims"], "codes": (76001, 76999),
     "intro_skip_secs": 0, "parse": parse_mean},
    {"name": "Believe Records", "videos": ["MB9zV3vCJ0E"], "codes": (77001, 77999), "intro_skip_secs": 0,
     "parse": parse_karaoke_version},
    {"name": "Lipta", "videos": ["oaY9ngbheF8", "74G77CZNn3k", "aFD9-cIxldM", "y3q7juWMX4k"], "codes": (78001, 78999),
     "intro_skip_secs": 0, "parse": parse_lipta},
    # Unofficial uploads (owner's call, 2026-12-25): fan and MIDI karaoke channels, marked "Unofficial" in the app and
    # kept only for songs no official channel above has (`song_core`). Single picks first, then whole channels.
    {"name": "Unofficial picks", "unofficial": True, "codes": (79001, 79499), "intro_skip_secs": 0,
     "videos": ["wcCTpNJAqHQ", "2OQYdJlokNo", "15wU4UD-PTY", "H3yH6SU8AqI", "vK87M5uE9mg"], "parse": parse_any_karaoke},
    {"name": "Like Music Studio", "unofficial": True, "codes": (79501, 79999), "intro_skip_secs": 0,
     "videos": ["q-qU8FuS93M"], "parse": parse_artist_first_karaoke},
    {"name": "SINGTHAI", "unofficial": True, "url": "https://www.youtube.com/@singthaisong/videos", "codes": (80001, 81999),
     "intro_skip_secs": 0, "parse": parse_singthai},
    {"name": "KIA Midi", "unofficial": True, "url": "https://www.youtube.com/@Korrakoch_midi/videos", "codes": (82001, 84999),
     "intro_skip_secs": 0, "parse": parse_kia},
]


def arg_value(flag):
    return sys.argv[sys.argv.index(flag) + 1] if flag in sys.argv else None


def read_listings(path):
    """A --dump-listings file: channel name -> [(id, seconds, title)] in listing order."""
    by_channel = {}
    with open(path, encoding="utf-8") as f:
        for line in f.read().splitlines():
            name, vid, secs, title = line.split("\t", 3)
            by_channel.setdefault(name, []).append((vid, int(secs), title))
    return by_channel


def list_videos(channel):
    """A channel's uploads or playlist (`url`), and/or pinned single videos (`videos`). A video yt-dlp cannot read
    (a single watch page is often refused to a datacenter address) is left out, not fatal: `harvest` keeps a
    pinned video's previous row, and `check_shrink` stops a run that lost much of a channel."""
    urls = [channel["url"]] if "url" in channel else []
    urls += [f"https://www.youtube.com/watch?v={vid}" for vid in channel.get("videos", [])]
    done = subprocess.run(["yt-dlp", "--ignore-errors", "--flat-playlist", "--print", "%(id)s\t%(duration)s\t%(title)s", *urls],
                          capture_output=True, text=True)
    for line in done.stderr.splitlines():
        if line.startswith("ERROR"):
            print(f"  {line[:200]}", file=sys.stderr)
    rows = [line.split("\t", 2) for line in done.stdout.splitlines() if line.count("\t") >= 2]
    return [(vid, int(float(secs)), title) for vid, secs, title in rows if secs not in ("NA", "None")]


def listed_videos(channel, replay, dump):
    """`list_videos`, or the channel's rows of a replayed listing; a dump file gets every row read."""
    rows = replay.get(channel["name"], []) if replay is not None else list_videos(channel)
    if dump is not None:
        dump.writelines(f"{channel['name']}\t{vid}\t{secs}\t{title}\n" for vid, secs, title in rows)
    return rows


# A channel that comes back with fewer than this share of its songs is a failed listing, not a label deleting them
MIN_KEPT_SHARE = 0.8


def check_shrink(name, before, after):
    """Stop the run when a channel lost much of its songs (a refused or cut-short listing would otherwise retire
    them all); small channels (20 songs or fewer) may change freely."""
    if before > 20 and after < before * MIN_KEPT_SHARE:
        raise SystemExit(f"{name}: {after} songs, was {before}: the listing looks cut short, nothing written")


def song_key(title, artist):
    return re.sub(r"\W+", "", f"{title}|{artist}".lower())


def harvest(channel, curated_ids, old_codes, check_embed, old_rows=None, listed=None):
    """`old_rows`: the channel's rows in the previous library (video id -> row), for pinned videos not read now.
    `listed`: the channel's listing when the caller already has it."""
    songs, skipped = [], 0
    listed = list_videos(channel) if listed is None else listed
    seen = {vid for vid, _, _ in listed}
    for vid in (v for v in channel.get("videos", []) if v not in seen and v in (old_rows or {})):
        row = old_rows[vid]
        print(f"  {vid}: not read now, kept from the previous library", file=sys.stderr)
        songs.append({"vid": vid, "secs": row[2], "title": row[3], "artist": row[4], "alias": row[5]})
    for vid, secs, raw in listed:
        parsed = None if SKIP_WORDS.search(raw) or not MIN_SECS <= secs <= MAX_SECS else channel["parse"](raw)
        if vid in curated_ids or parsed is None or not parsed[0] or not parsed[1]:
            skipped += 1
            continue
        songs.append({"vid": vid, "secs": secs, "title": parsed[0], "artist": parsed[1], "alias": parsed[2]})
    # Embedding is checked before duplicates are dropped, so an unplayable upload never hides a playable one
    if check_embed:
        with ThreadPoolExecutor(max_workers=16) as pool:
            codes = list(pool.map(lambda s: status(s["vid"]), songs))
        dropped = sum(1 for c in codes if c is not None and c != 200)
        songs = [s for s, c in zip(songs, codes) if c is None or c == 200]  # network trouble: keep
        print(f"  {dropped} not embeddable", file=sys.stderr)
    unique = one_per_song(songs, old_codes)
    skipped += len(songs) - len(unique)
    songs = unique
    assign_codes(songs, channel["codes"], old_codes)
    songs.sort(key=lambda s: s["code"])
    print(f"{channel['name']}: {len(songs)} songs ({skipped} skipped)", file=sys.stderr)
    return {"name": channel["name"], "intro_skip_secs": channel["intro_skip_secs"], "genre": channel.get("genre"),
            "unofficial": channel.get("unofficial", False),
            "genres": {}, "songs": [[s["vid"], s["code"], s["secs"], s["title"], s["artist"], s["alias"]] for s in songs]}


def one_per_song(songs, old_codes):
    """One upload per song (same title and artist), in listing order. The upload that already has a keypad code
    wins, so a re-upload never takes a song's code (and its timings and scores) away; otherwise the newest
    (channels list newest first)."""
    best = {}
    for s in songs:
        key = song_key(s["title"], s["artist"])
        if key not in best or (best[key]["vid"] not in old_codes and s["vid"] in old_codes):
            best[key] = s
    chosen = {id(s) for s in best.values()}
    return [s for s in songs if id(s) in chosen]


def assign_codes(songs, code_range, old_codes):
    """`old_codes` (youtube id -> code) covers the previous library and retired codes: none of those
    codes goes to a different video."""
    first, last = code_range
    taken = {code for code in old_codes.values() if first <= code <= last}
    for s in songs:
        code = old_codes.get(s["vid"])
        s["code"] = code if code is not None and first <= code <= last else None
        taken.add(s["code"])
    free = (c for c in range(first, last + 1) if c not in taken)
    for s in (s for s in songs if s["code"] is None):
        s["code"] = next(free)  # StopIteration = range full: widen it above


def retire_codes(old_codes, library, retired):
    """Update `retired` (code -> youtube id): codes of videos that left the library join it, and a
    video that came back takes its code out again (assign_codes gave it the same code)."""
    kept = {row[0] for ch in library["channels"] for row in ch["songs"]}
    retired.update({code: vid for vid, code in old_codes.items() if vid not in kept})
    for code in [code for code, vid in retired.items() if vid in kept]:
        del retired[code]


def prune_guides(guides, library, curated):
    """Guides of songs that left the songbook (a label took the upload down): they would point at nothing. Returns
    the guides kept, in the same order, and how many went."""
    known = {row[0] for ch in library["channels"] for row in ch["songs"]} | {s["youtube_id"] for s in curated}
    kept = {vid: g for vid, g in guides.items() if vid in known}
    return kept, len(guides) - len(kept)


def drop_covered(library, curated):
    """Unofficial channels keep only songs that no official channel (or the curated catalog) has, and no earlier
    unofficial channel has: an official upload always wins (except a version listed in KEEP_WITH_OFFICIAL)."""
    seen = {song_core(s["title"], s["artist"]) for s in curated}
    seen |= {song_core(row[3], row[4]) for ch in library["channels"] if not ch["unofficial"] for row in ch["songs"]}
    for ch in (ch for ch in library["channels"] if ch["unofficial"]):
        kept = []
        for row in ch["songs"]:
            core = song_core(row[3], row[4])
            if core not in seen or row[0] in KEEP_WITH_OFFICIAL:
                seen.add(core)
                kept.append(row)
        print(f"{ch['name']}: {len(kept)} kept, {len(ch['songs']) - len(kept)} have an official upload", file=sys.stderr)
        ch["songs"] = kept


def to_json(library):
    """One song (and one per-song genre) per line, so a re-harvest diffs as added / removed / changed songs.
    A channel may carry `genre` (every song's) and `genres` ({video id: genre}, from tools/match_mv.py)."""
    compact = lambda value: json.dumps(value, ensure_ascii=False, separators=(",", ":"))  # noqa: E731
    channels = []
    for ch in library["channels"]:
        head = f'  {{"name":{compact(ch["name"])},"intro_skip_secs":{ch["intro_skip_secs"]}'
        if ch.get("unofficial"):
            head += ',"unofficial":true'
        if ch.get("genre"):
            head += f',"genre":{compact(ch["genre"])}'
        genres = ch.get("genres") or {}
        if genres:
            lines = ",\n".join(f"    {compact(vid)}:{compact(genres[vid])}" for vid in sorted(genres))
            head += ',"genres":{\n' + lines + "\n  }"
        rows = ",\n".join(f"    {compact(row)}" for row in ch["songs"])
        channels.append(f'{head},"songs":[\n{rows}\n  ]}}')
    return '{"channels":[\n' + ",\n".join(channels) + "\n]}\n"


def main():
    with open(CATALOG, encoding="utf-8") as f:
        curated = json.load(f)
    curated_ids = {s["youtube_id"] for s in curated}
    retired = {}
    if os.path.exists(RETIRED):
        with open(RETIRED, encoding="utf-8") as f:
            retired = {int(code): vid for code, vid in json.load(f).items()}
    # a returning video gets its retired code back; the previous library wins otherwise
    old_codes = {vid: code for code, vid in retired.items()}
    old_genres = {}
    if os.path.exists(LIBRARY):
        with open(LIBRARY, encoding="utf-8") as f:
            previous = json.load(f)["channels"]
        old_codes.update({row[0]: row[1] for ch in previous for row in ch["songs"]})
        old_genres = {ch["name"]: ch.get("genres", {}) for ch in previous}
    check_embed = "--skip-embed-check" not in sys.argv
    old_rows = {ch["name"]: {row[0]: row for row in ch["songs"]} for ch in previous} if os.path.exists(LIBRARY) else {}
    replay = read_listings(arg_value("--listings")) if arg_value("--listings") else None
    dump_path = arg_value("--dump-listings")
    dump = open(dump_path, "w", encoding="utf-8") if dump_path else None
    library = {"channels": [harvest(ch, curated_ids, old_codes, check_embed, old_rows.get(ch["name"]), listed_videos(ch, replay, dump))
                            for ch in CHANNELS]}
    if dump is not None:
        dump.close()
    for ch in library["channels"]:
        check_shrink(ch["name"], len(old_rows.get(ch["name"], {})), len(ch["songs"]))
    drop_covered(library, curated)
    # Per-song genres come from tools/match_mv.py; keep them for the songs still listed
    for ch in library["channels"]:
        kept = {row[0] for row in ch["songs"]}
        ch["genres"] = {vid: g for vid, g in old_genres.get(ch["name"], {}).items() if vid in kept}
    with open(LIBRARY, "w", encoding="utf-8") as f:
        f.write(to_json(library))
    # Guides for songs that are gone go too (written like tools/match_mv.py: one song per line)
    if os.path.exists(GUIDES):
        with open(GUIDES, encoding="utf-8") as f:
            guides = json.load(f)
        kept, gone = prune_guides(guides, library, curated)
        if gone:
            from match_mv import guides_json
            with open(GUIDES, "w", encoding="utf-8") as f:
                f.write(guides_json(kept))
            print(f"assets/mv_guides.json: {gone} guides of songs no longer listed dropped", file=sys.stderr)
    retire_codes(old_codes, library, retired)
    with open(RETIRED, "w", encoding="utf-8") as f:
        f.write(json.dumps({str(code): retired[code] for code in sorted(retired)}, indent=0) + "\n")
    total = sum(len(ch["songs"]) for ch in library["channels"])
    print(f"wrote {total} songs to assets/library.json ({os.path.getsize(LIBRARY) // 1024} KB), "
          f"{len(retired)} retired codes", file=sys.stderr)


if __name__ == "__main__":
    main()

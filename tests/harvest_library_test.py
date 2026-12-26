"""Offline checks of tools/harvest_library.py title parsing and keypad-code rules.

Run: python3 -m unittest discover -s tests -p "*_test.py"
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tools"))
from harvest_library import (  # noqa: E402
    assign_codes, one_per_song, parse_artist_first, parse_gmm, parse_lit, parse_one31, parse_smallroom, parse_tero, parse_title_colon,
    parse_party_tyme, parse_title_first, parse_vevo, retire_codes, parse_mean, parse_karaoke_version,
    parse_lipta, parse_kia, parse_singthai, parse_any_karaoke, parse_artist_first_karaoke, song_core, drop_covered)


class ParseNewChannels(unittest.TestCase):
    def test_mean(self):
        self.assertEqual(parse_mean("MEAN - ผู้ชมที่ดี | Viewer [Karaoke]"), ("ผู้ชมที่ดี", "MEAN", "Viewer"))
        self.assertEqual(parse_mean("MEAN - ตัวแถม (Extra) l Karaoke เนื้อร้องพร้อมดนตรี Original"), ("ตัวแถม (Extra)", "MEAN", ""))
        self.assertEqual(parse_mean("MEAN - ตัวแถม (Extra) l คาราโอเกะ คีย์ผู้หญิง"), ("ตัวแถม (Extra) (คีย์ผู้หญิง)", "MEAN", ""))
        self.assertIsNone(parse_mean("Blind Karaoke กับ โปเต้ วงมีน"))

    def test_karaoke_version(self):
        self.assertEqual(parse_karaoke_version("สิงโต นำโชค - อยู่ต่อเลยได้ไหม Karaoke version"), ("อยู่ต่อเลยได้ไหม", "สิงโต นำโชค", ""))
        self.assertIsNone(parse_karaoke_version("สิงโต นำโชค - อยู่ต่อเลยได้ไหม"))

    def test_whattheduck_special_version(self):
        self.assertEqual(parse_artist_first("BOWKYLION x โจอี้ ภูวศิษฐ์ - นาฬิกาทราย (sign) | SPECIAL VERSION [Official Karaoke]"),
                         ("นาฬิกาทราย (sign) (Special Version)", "BOWKYLION x โจอี้ ภูวศิษฐ์", ""))


class Unofficial(unittest.TestCase):
    def test_lipta_layouts(self):
        self.assertEqual(parse_lipta("ทักครับ - Lipta feat. GUYGEEGEE (KARAOKE)"), ("ทักครับ", "Lipta feat. GUYGEEGEE", ""))
        self.assertEqual(parse_lipta("[Karaoke] Lipta - หมอกร้าย feat. Fongbeer & Kob the X factor"),
                         ("หมอกร้าย", "Lipta feat. Fongbeer & Kob the X factor", ""))
        self.assertEqual(parse_lipta("Lipta - ไม่คิด [Karaoke]"), ("ไม่คิด", "Lipta", ""))

    def test_kia_skips_key_copies(self):
        self.assertEqual(parse_kia("ไอติม (Skibidi) 【คาราโอเกะ】 JUEPAK"), ("ไอติม (Skibidi)", "JUEPAK", ""))
        self.assertIsNone(parse_kia("ไอติม (Skibidi) 【คีย์ผู้หญิง + 4】【คาราโอเกะ】 JUEPAK"))

    def test_singthai_and_picks(self):
        self.assertEqual(parse_singthai("[KARAOKE] ออกมายัง? - ANATOMY RABBIT | Are you out yet?"),
                         ("ออกมายัง?", "ANATOMY RABBIT", "Are you out yet?"))
        self.assertEqual(parse_any_karaoke("ลบไม่ได้ช่วยให้ลืม(คาราโอเกะ)-INK WARUNTORN X BILLKIN"),
                         ("ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN X BILLKIN", ""))
        self.assertEqual(parse_any_karaoke("ฉันต้องคู่กับเธอ Room 39  | คาราโอเกะ"), ("ฉันต้องคู่กับเธอ", "Room 39", ""))
        self.assertEqual(parse_any_karaoke("ตกหลุมรักรอบที่ล้าน (love u 1m) -  Kinkaworn x Bell Warisara  คาราโอเกะ"),
                         ("ตกหลุมรักรอบที่ล้าน (love u 1m)", "Kinkaworn x Bell Warisara", ""))
        self.assertEqual(parse_artist_first_karaoke("BOWKYLION Ft. Jeff Satur - ลามปาม (circus) |【KARAOKE】"),
                         ("ลามปาม (circus)", "BOWKYLION Ft. Jeff Satur", ""))

    def test_an_official_upload_always_wins(self):
        self.assertEqual(song_core("ลามปาม (circus)", "BOWKYLION Ft. Jeff Satur"), song_core("ลามปาม", "BOWKYLION"))
        library = {"channels": [
            {"name": "Label", "unofficial": False, "songs": [["a", 1, 200, "ลบไม่ได้ช่วยให้ลืม (Erase)", "INK WARUNTORN", ""]]},
            {"name": "Fan", "unofficial": True, "songs": [["b", 2, 200, "ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN X BILLKIN", ""],
                                                          ["c", 3, 200, "เพลงใหม่", "ใครสักคน", ""]]},
            {"name": "Fan 2", "unofficial": True, "songs": [["d", 4, 200, "เพลงใหม่", "ใครสักคน", ""]]},
        ]}
        drop_covered(library, [])
        self.assertEqual([row[0] for ch in library["channels"] for row in ch["songs"]], ["a", "c"])

    def test_a_kept_version_stays_next_to_the_official_one(self):
        library = {"channels": [
            {"name": "Label", "unofficial": False, "songs": [["a", 1, 200, "ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN", ""]]},
            {"name": "Fan", "unofficial": True, "songs": [["15wU4UD-PTY", 2, 281, "ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN X BILLKIN", ""]]},
        ]}
        drop_covered(library, [])
        self.assertEqual([row[0] for ch in library["channels"] for row in ch["songs"]], ["a", "15wU4UD-PTY"])


class ParseGmm(unittest.TestCase):
    def test_stray_mark_before_the_karaoke_prefix(self):
        self.assertEqual(
            parse_gmm("ึคาราโอเกะ โปรดช่วยกันดูแลคนดี - ตั๊กแตน ชลดา [ Original Karaoke ]"),
            ("โปรดช่วยกันดูแลคนดี", "ตั๊กแตน ชลดา", ""))

    def test_romanised_alias(self):
        self.assertEqual(
            parse_gmm("คาราโอเกะ อิจฉาภรรยาอ้าย (It-Cha-Pan-Ra-Ya-Ai) - ศิริพร อำไพพงษ์ [ Original Karaoke ]"),
            ("อิจฉาภรรยาอ้าย", "ศิริพร อำไพพงษ์", "It Cha Pan Ra Ya Ai"))

    def test_trailing_tag_variants_leave_the_artist(self):
        for title in [
            "คาราโอเกะ ขอโทษ - COCKTAIL Original Karaoke",
            "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaoke",
            "คาราโอเกะ ขอโทษ - COCKTAIL  Original Karaoke ]",
            "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaoke }",
            "คาราโอเกะ ขอโทษ - COCKTAIL [ 3 รอบ ] ( Original Karaoke )",
            "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaokeo ]",
        ]:
            self.assertEqual(parse_gmm(title), ("ขอโทษ", "COCKTAIL", ""), title)

    def test_separator_missing_a_space(self):
        self.assertEqual(parse_gmm("คาราโอเกะ เธอคงไม่รู้ -ZAZA"), ("เธอคงไม่รู้", "ZAZA", ""))
        self.assertEqual(parse_gmm("คาราโอเกะ เด็กเกินไป- Three Man Down"), ("เด็กเกินไป", "Three Man Down", ""))
        # a dash inside a word is not a separator, and the romanised title keeps its own
        self.assertIsNone(parse_gmm("คาราโอเกะ อยู่ไป-ไม่มีเธอ BLACKHEAD"))
        self.assertEqual(
            parse_gmm("คาราโอเกะ ลาก่อน (La-Gone) Par- T [Original Karaoke]"), ("ลาก่อน", "Par- T", "La Gone"))

    def test_event_tag_is_dropped(self):
        self.assertEqual(
            parse_gmm("คาราโอเกะ หัวใจสะออน (ซนซน 40 ปี GMM GRAMMY)- โจอี้ ภูวศิษฐ์"), ("หัวใจสะออน", "โจอี้ ภูวศิษฐ์", ""))

    def test_no_separator_is_skipped(self):
        self.assertIsNone(parse_gmm("คาราโอเกะ ปวดใจ I-ZAX"))


class ParseOtherLabels(unittest.TestCase):
    def test_party_tyme(self):
        self.assertEqual(parse_party_tyme("LeAnn Rimes - Can't Fight The Moonlight (Karaoke Version)"),
                         ("Can't Fight The Moonlight", "LeAnn Rimes", ""))
        self.assertIsNone(parse_party_tyme("Can't Fight The Moonlight"))

    def test_vevo_official_karaoke_only(self):
        self.assertEqual(parse_vevo("Tata Young - อยากเก็บเธอไว้ทั้งสองคน (Official Karaoke)"),
                         ("อยากเก็บเธอไว้ทั้งสองคน", "Tata Young", ""))
        self.assertEqual(parse_vevo("Tata Young - ไม่มีทาง (Give It Back To Me) (Official Karaoke)"),
                         ("ไม่มีทาง", "Tata Young", "Give It Back To Me"))
        self.assertEqual(parse_vevo("Tata Young - Dangerous (Official Karaoke) ft. Thaitanium"),
                         ("Dangerous", "Tata Young ft. Thaitanium", ""))
        self.assertIsNone(parse_vevo("Tata Young - ตัวแสบ (Official Lyric Video)"))
        self.assertIsNone(parse_vevo("Tata Young - ยอม (Completely) (Official Music Video)"))

    def test_title_first(self):
        self.assertEqual(parse_title_first("ชื่อเพลง - ศิลปิน [คาราโอเกะ]"), ("ชื่อเพลง", "ศิลปิน", ""))

    def test_artist_first(self):
        self.assertEqual(parse_artist_first("ศิลปิน - ชื่อเพลง [Official Karaoke]"), ("ชื่อเพลง", "ศิลปิน", ""))

    def test_rs_title_colon(self):
        self.assertEqual(parse_title_colon("ใจเหลือเหลือ : Dr.fuu [Official Karaoke]"), ("ใจเหลือเหลือ", "Dr.fuu", ""))
        self.assertEqual(parse_title_colon("คนเก่ง : เต๋า สมชาย [Official karaoke]"), ("คนเก่ง", "เต๋า สมชาย", ""))
        self.assertIsNone(parse_title_colon("NA"))

    def test_lit_official_karaoke(self):
        # PiXXiE (LIT Entertainment): `Artist - Song (English) | OFFICIAL KARAOKE`, the English title as the alias
        cases = {
            "PiXXiE - TOXIQUE | OFFICIAL KARAOKE": ("TOXIQUE", "PiXXiE", ""),
            "MABELZ PiXXiE - heartstopper | OFFICIAL KARAOKE": ("heartstopper", "MABELZ PiXXiE", ""),
            "INGKHO PiXXiE - สนทนา (Deep Talk) | OFFICIAL KARAOKE": ("สนทนา", "INGKHO PiXXiE", "Deep Talk"),
            "PiXXiE - มูเตลู (MUTELU) OFFICIAL KARAOKE": ("มูเตลู", "PiXXiE", "MUTELU"),
            "PiXXiE - เด็ด (DED) Official Karaoke": ("เด็ด", "PiXXiE", "DED"),
            "PiXXiE - ติดฝน (rain) VISUALIZER PIANO VER. | OFFICIAL KARAOKE": ("ติดฝน (Piano Ver.)", "PiXXiE", "rain"),
            "PiXXiE - ACHOO! | OFFICIAL KARAOKE": ("ACHOO!", "PiXXiE", ""),
        }
        for title, want in cases.items():
            self.assertEqual(parse_lit(title), want, title)
        self.assertIsNone(parse_lit("PiXXiE TOXIQUE Official MV"))
        # Scrubb's own channel uses the same shape with the tag in brackets
        self.assertEqual(parse_lit("Scrubb - ทุกอย่าง (Official Karaoke)"), ("ทุกอย่าง", "Scrubb", ""))
        self.assertEqual(parse_lit("Scrubb - คู่กัน (Soulmate) (Official Karaoke)"), ("คู่กัน", "Scrubb", "Soulmate"))

    def test_tero_hits_karaoke(self):
        self.assertEqual(parse_tero("scrubb - รอยยิ้ม | คาราโอเกะ「Hits Karaoke」"), ("รอยยิ้ม", "Scrubb", ""))
        self.assertIsNone(parse_tero("scrubb - รอยยิ้ม | Official MV"))

    def test_one31_drama_songs(self):
        # `ชื่อเพลง [เพลงจากละคร…] - ศิลปิน【OFFICIAL KARAOKE】`: the drama's name becomes the search alias
        cases = {
            "สองใจ [เพลงจากละครวันทอง] - ดา เอ็นโดรฟิน【OFFICIAL KARAOKE】": ("สองใจ", "ดา เอ็นโดรฟิน", "วันทอง"),
            "“พิง” [เพลงจากละครกระเช้าสีดา] - นนท์ ธนนท์【OFFICIAL KARAOKE】": ("พิง", "นนท์ ธนนท์", "กระเช้าสีดา"),
            "รักแท้ [เพลงจากละครคุณชาย] - NuNew【OFFICIAL KARAOKE】": ("รักแท้", "NuNew", "คุณชาย"),
            "oneMV l ฉันมันเป็นคนแบบนี้ - บูม สหรัฐ [OPV ขอเกิดใหม่ใกล้ๆ เธอ] #ต่อแอฟ | one31【KARAOKE】":
                ("ฉันมันเป็นคนแบบนี้", "บูม สหรัฐ", "ขอเกิดใหม่ใกล้ๆ เธอ"),
        }
        for title, want in cases.items():
            self.assertEqual(parse_one31(title), want, title)
        self.assertIsNone(parse_one31("สองใจ [เพลงจากละครวันทอง] - ดา เอ็นโดรฟิน【OFFICIAL MV】"))

    def test_smallroom(self):
        self.assertEqual(parse_smallroom("MOOR - แต่งงาน | Will you marry me? [Karaoke]"), ("แต่งงาน", "MOOR", "Will you marry me?"))
        self.assertEqual(parse_smallroom("SLUR – เพราะทุกครั้ง | TEARS [Karaoke]"), ("เพราะทุกครั้ง", "SLUR", "TEARS"))
        self.assertEqual(parse_smallroom('yarinda "เพ่ง" [Karaoke]'), ("เพ่ง", "yarinda", ""))
        self.assertEqual(parse_smallroom("LEMONSOUP - บางคน [Karaoke]"), ("บางคน", "LEMONSOUP", ""))


class Codes(unittest.TestCase):
    def test_kept_videos_keep_codes_and_retired_codes_are_never_reused(self):
        old_codes = {"kept": 30001, "gone": 30002, "retired": 30003}
        songs = [{"vid": "new"}, {"vid": "kept"}]
        assign_codes(songs, (30001, 30010), old_codes)
        self.assertEqual({s["vid"]: s["code"] for s in songs}, {"new": 30004, "kept": 30001})

    def test_returning_video_gets_its_code_back(self):
        songs = [{"vid": "retired"}]
        assign_codes(songs, (30001, 30010), {"retired": 30003})
        self.assertEqual(songs[0]["code"], 30003)

    def test_a_re_upload_never_takes_a_coded_song(self):
        song = lambda vid, title="ซมซาน": {"vid": vid, "title": title, "artist": "LOSO"}  # noqa: E731
        # Newest first: the re-upload is listed before the upload that has a code
        kept = one_per_song([song("reupload"), song("old"), song("other", "เธอคือดวงใจ")], {"old": 30001})
        self.assertEqual([s["vid"] for s in kept], ["old", "other"])
        # Neither has a code yet: the newest wins
        self.assertEqual([s["vid"] for s in one_per_song([song("b"), song("a")], {})], ["b"])

    def test_retire_codes(self):
        retired = {30003: "back"}
        old_codes = {"kept": 30001, "gone": 30002, "back": 30003}
        library = {"channels": [{"songs": [["kept", 30001], ["back", 30003]]}]}
        retire_codes(old_codes, library, retired)
        self.assertEqual(retired, {30002: "gone"})


class MvGuides(unittest.TestCase):
    def test_merge_keeps_timed_entries_and_adds_suggestions(self):
        from match_mv import merge_guides
        guides = {"timed": {"video_id": "AAAAAAAAAAA", "offset_secs": 2.5, "rate": 1.0},
                  "stale": {"video_id": "BBBBBBBBBBB"}}
        candidates = [{"karaoke_id": "timed", "video_id": "CCCCCCCCCCC"}, {"karaoke_id": "new", "video_id": "DDDDDDDDDDD"}]
        merged = merge_guides(guides, candidates)
        self.assertEqual(merged["timed"]["video_id"], "AAAAAAAAAAA", "a curated timing is never replaced")
        self.assertEqual(merged["new"], {"video_id": "DDDDDDDDDDD"})
        self.assertNotIn("stale", merged, "a suggestion no longer matched is dropped")

    def test_artist_and_title_both_required(self):
        from match_mv import best_mv
        mvs = [{"title": "แพ้ใจ - ใหม่ เจริญปุระ 【OFFICIAL MV】", "secs": 250, "views": 10, "kind": "mv"},
               {"title": "แพ้ใจ - คนอื่น 【OFFICIAL MV】", "secs": 250, "views": 99, "kind": "mv"}]
        song = {"title": "แพ้ใจ", "artist": "ใหม่ เจริญปุระ", "secs": 250}
        self.assertEqual(best_mv(song, mvs)["title"], mvs[0]["title"])
        self.assertIsNone(best_mv({"title": "แพ้ใจ", "artist": "ศิลปินอื่น", "secs": 250}, mvs))


class LibraryJson(unittest.TestCase):
    def test_to_json_round_trips_genres(self):
        import json
        from harvest_library import to_json
        library = {"channels": [
            {"name": "A", "intro_skip_secs": 18, "genres": {"v2": "Rock", "v1": "Luk Thung"},
             "songs": [["v1", 30001, 200, "t", "a", ""], ["v2", 30002, 210, "u", "b", ""]]},
            {"name": "B", "intro_skip_secs": 0, "genre": "Indie", "genres": {}, "songs": [["v3", 65001, 190, "x", "y", ""]]},
        ]}
        back = json.loads(to_json(library))
        self.assertEqual(back["channels"][0]["genres"], {"v1": "Luk Thung", "v2": "Rock"})
        self.assertNotIn("genre", back["channels"][0])
        self.assertEqual(back["channels"][1]["genre"], "Indie")
        self.assertNotIn("genres", back["channels"][1], "empty maps are left out")
        self.assertEqual(to_json(back), to_json(library), "stable output")


class OfficialAudioMerge(unittest.TestCase):
    def test_audio_timing_beats_suggestions_but_never_hand_timing(self):
        from match_mv import merge_guides
        guides = {"hand": {"video_id": "HHHHHHHHHHH", "offset_secs": -17.9, "rate": 1.0},
                  "old_auto": {"video_id": "OOOOOOOOOOO", "offset_secs": -18.2, "rate": 1.0, "auto": True},
                  "lost_auto": {"video_id": "LLLLLLLLLLL", "offset_secs": -18.2, "rate": 1.0, "auto": True}}
        candidates = [{"karaoke_id": "new", "video_id": "MVMVMVMVMVM"}, {"karaoke_id": "hand", "video_id": "MVMVMVMVMV2"}]
        audio = {"new": "AAAAAAAAAAA", "hand": "BBBBBBBBBBB", "lost_auto": None}
        merged = merge_guides(guides, candidates, audio)
        self.assertEqual(merged["hand"]["video_id"], "HHHHHHHHHHH", "a curator's timing wins")
        self.assertEqual(merged["new"], {"video_id": "AAAAAAAAAAA", "offset_secs": -18.2, "rate": 1.0, "auto": True})
        self.assertIn("old_auto", merged, "not re-checked this run: kept")
        self.assertNotIn("lost_auto", merged, "re-checked and no longer found: dropped")

    def test_title_base_drops_bracketed_names(self):
        from match_mv import normalize
        from official_audio import OTHER_VERSION, base
        self.assertEqual(base("เธอ (Tur)", normalize), normalize("เธอ"))
        self.assertTrue(OTHER_VERSION.search("ไม่มีครั้งสุดท้าย (อคูสติค เวอร์ชั่น)"))
        self.assertFalse(OTHER_VERSION.search("Nok Long Rung"))

    def test_failed_lookups_are_not_cached_and_the_cache_survives(self):
        import json
        import tempfile
        import time
        from concurrent.futures import ThreadPoolExecutor
        import official_audio
        from official_audio import LookupFailed, find_all

        def lookup(song, _normalize):
            if song["id"] == "flaky":
                raise LookupFailed("HTTP Error 429")
            return ("TTTTTTTTTTT", 200) if song["id"] == "hit" else None

        songs = [{"id": i} for i in ("hit", "miss", "flaky", "known")]
        with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(max_workers=2) as pool:
            path = os.path.join(tmp, "audio.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump({"known": "KKKKKKKKKKK"}, f)
            found = find_all(songs, str, path, pool, lookup)
            with open(path, encoding="utf-8") as f:
                saved = json.load(f)
        self.assertEqual(found, {"hit": "TTTTTTTTTTT", "miss": None, "known": "KKKKKKKKKKK"},
                         "a failed song is left out, so an existing auto timing is kept, not dropped")
        self.assertEqual(saved, found, "misses are cached, failures are retried next run")

        with ThreadPoolExecutor(max_workers=1) as pool:
            stop, official_audio.MAX_FAILED_IN_A_ROW = official_audio.MAX_FAILED_IN_A_ROW, 2
            try:
                many = [{"id": "flaky"}] * 2 + [{"id": f"song{n}"} for n in range(50)]
                slow = lambda song, n: lookup(song, n) if song["id"] == "flaky" else time.sleep(0.02)  # noqa: E731
                found = find_all(many, str, None, pool, slow)
            finally:
                official_audio.MAX_FAILED_IN_A_ROW = stop
        self.assertLess(len(found), 50, "a blocked run stops early")


if __name__ == "__main__":
    unittest.main()


class ShippedData(unittest.TestCase):
    """The library as published (assets/library.json): the same rules the harvester applies hold for it, so a
    hand edit or a pick cannot slip an unofficial copy of an official song in."""

    def test_no_unofficial_song_an_official_upload_has(self):
        import copy
        import json
        import harvest_library
        with open(harvest_library.LIBRARY, encoding="utf-8") as f:
            library = json.load(f)
        with open(harvest_library.CATALOG, encoding="utf-8") as f:
            curated = json.load(f)
        for ch in library["channels"]:
            ch.setdefault("unofficial", False)
        before = {ch["name"]: [row[0] for row in ch["songs"]] for ch in library["channels"]}
        checked = copy.deepcopy(library)
        drop_covered(checked, curated)
        after = {ch["name"]: [row[0] for row in ch["songs"]] for ch in checked["channels"]}
        self.assertEqual(after, before)


class FailedListings(unittest.TestCase):
    """A listing yt-dlp could not finish never turns into retired songs."""

    def test_a_channel_that_lost_much_of_its_songs_stops_the_run(self):
        from harvest_library import check_shrink
        check_shrink("Small", 10, 2)  # small channels may change freely
        check_shrink("Label", 100, 85)
        with self.assertRaises(SystemExit):
            check_shrink("Label", 100, 79)

    def test_a_pinned_video_not_read_now_keeps_its_previous_row(self):
        import harvest_library
        channel = {"name": "Picks", "codes": (79001, 79499), "intro_skip_secs": 0, "videos": ["aaaaaaaaaaa", "bbbbbbbbbbb"],
                   "parse": harvest_library.parse_any_karaoke}
        listed = [("bbbbbbbbbbb", 200, "เพลงบี - ศิลปินบี | คาราโอเกะ")]
        old = {"aaaaaaaaaaa": ["aaaaaaaaaaa", 79001, 250, "เพลงเอ", "ศิลปินเอ", ""]}
        real = harvest_library.list_videos
        harvest_library.list_videos = lambda ch: listed
        try:
            out = harvest_library.harvest(channel, set(), {"aaaaaaaaaaa": 79001}, False, old)
        finally:
            harvest_library.list_videos = real
        self.assertEqual(out["songs"], [["aaaaaaaaaaa", 79001, 250, "เพลงเอ", "ศิลปินเอ", ""],
                                        ["bbbbbbbbbbb", 79002, 200, "เพลงบี", "ศิลปินบี", ""]])


class RustPort(unittest.TestCase):
    """tools/ktv-tools (harvest_library) runs the weekly refresh now; this file stays for tools/match_mv.py until that
    is ported too. Both replay the same sampled listing to the same bytes, so the two channel lists cannot drift."""

    def test_replay_matches_the_golden_output(self):
        import shutil
        import subprocess
        import tempfile
        here = os.path.dirname(os.path.abspath(__file__))
        fixture = os.path.join(here, "..", "tools", "ktv-tools", "tests", "fixtures", "harvest")
        with tempfile.TemporaryDirectory() as tmp:
            root = os.path.join(tmp, "root")
            shutil.copytree(os.path.join(fixture, "root"), root)
            subprocess.run([sys.executable, os.path.join(here, "..", "tools", "harvest_library.py"), "--skip-embed-check",
                            "--listings", os.path.join(fixture, "listing.tsv")], env={**os.environ, "KTV_ROOT": root},
                           check=True, capture_output=True)
            for written, expected in (("assets/library.json", "library.json"), ("tools/retired_codes.json", "retired_codes.json")):
                with open(os.path.join(root, written), encoding="utf-8") as got, \
                        open(os.path.join(fixture, "expected", expected), encoding="utf-8") as want:
                    self.assertTrue(got.read() == want.read(), f"{written} differs from the golden output")


class Guides(unittest.TestCase):
    def test_guides_of_songs_that_left_are_dropped(self):
        from harvest_library import prune_guides
        library = {"channels": [{"songs": [["aaaaaaaaaaa", 1, 200, "t", "a", ""]]}]}
        guides = {"aaaaaaaaaaa": {"video_id": "x"}, "gone_gone_1": {"video_id": "y"}, "curatedvid1": {"video_id": "z"}}
        kept, gone = prune_guides(guides, library, [{"youtube_id": "curatedvid1"}])
        self.assertEqual(list(kept), ["aaaaaaaaaaa", "curatedvid1"])
        self.assertEqual(gone, 1)

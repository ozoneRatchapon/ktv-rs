//! The channels the songbook is harvested from. Code ranges sit between the curated catalog's (100xx, 200xx) and the
//! Add-URL range (90001+); song requests take 85001-89999.
use super::parse;
use super::types::Channel;

const fn channel(
    name: &'static str,
    codes: (u32, u32),
    parse: fn(&str) -> Option<super::types::Parsed>,
) -> Channel {
    Channel {
        name,
        url: None,
        videos: &[],
        codes,
        intro_skip_secs: 0,
        parse,
        genre: None,
        unofficial: false,
    }
}

pub const CHANNELS: &[Channel] = &[
    Channel {
        url: Some("https://www.youtube.com/channel/UCHmKRqvKPYVx23RJ8uF6AtA/videos"),
        intro_skip_secs: 18,
        ..channel("GMM Karaoke", (30001, 49999), parse::gmm)
    },
    // The playlist stopped being updated: newer "[Official Karaoke]" uploads on the channel are pinned (2026-12-24)
    Channel {
        url: Some("https://www.youtube.com/playlist?list=PLGPdaIE_shQBC9qxgROu__RvAPIBIP0LN"),
        videos: &["-6Cc-YRNrRQ", "-rP1pLP5a2U", "RORpei4KnC0", "xbJisx3QAMU"],
        ..channel("Whattheduck", (50001, 54999), parse::artist_first)
    },
    Channel {
        url: Some("https://www.youtube.com/@MuzikMoveKaraoke/videos"),
        ..channel("Muzik Move Karaoke", (55001, 59999), parse::title_first)
    },
    // Official karaoke playlists the owner picked (2026-09-27)
    Channel {
        url: Some("https://www.youtube.com/playlist?list=PLjDkybQo87xcodQNh4aRmiK01RPPbhYOE"),
        ..channel("RS Music", (60001, 64999), parse::title_colon)
    },
    Channel {
        url: Some("https://www.youtube.com/playlist?list=PLPwrZWY_sW-g0CW1kQd9WatoRizcOGRS-"),
        genre: Some("Indie"),
        ..channel("Smallroom Karaoke", (65001, 69999), parse::smallroom)
    },
    // PiXXiE official karaoke playlist the owner picked (2026-09-28): the group's and LIT Entertainment's uploads
    Channel {
        url: Some("https://www.youtube.com/playlist?list=PLd-f4_Wj4rjzRRrCkogQKcj7sUAOzSLo9"),
        genre: Some("Pop"),
        ..channel("LIT Entertainment", (70001, 70999), parse::lit)
    },
    // Picked by the owner (2026-09-28) as single videos: pinned ids, not a search, so a video YouTube's search stops
    // returning is never retired. one31's are every karaoke upload its search and playlists had that day.
    Channel {
        videos: &[
            "0m9Dh59KgCI",
            "6XA0eTaHeUk",
            "Sis5qd-VWP8",
            "KmJTYS0iqes",
            "6e2XIykEzmg",
        ],
        ..channel("one31", (71001, 71999), parse::one31)
    },
    Channel {
        videos: &[
            "xHQTC-gdOlI",
            "k3vYtyp6q-w",
            "Ma0rnk6NSC4",
            "FQPT54991Mk",
            "4QkOUvLcNuk",
            "wXjQVvAg4oE",
            "bL1rzmNPjaA",
        ],
        genre: Some("Indie"),
        ..channel("SCRUBB MUSIC TUBE", (72001, 72999), parse::lit)
    },
    Channel {
        videos: &["f1Oo6r7396Q"],
        genre: Some("Indie"),
        ..channel("TERO MUSIC", (73001, 73999), parse::tero)
    },
    // Picked by the owner (2026-12-24): the artist's own VEVO channel; only its "(Official Karaoke)" uploads count
    Channel {
        url: Some("https://www.youtube.com/@tatayoungVEVO/videos"),
        genre: Some("Pop"),
        ..channel("Tata Young VEVO", (74001, 74999), parse::vevo)
    },
    // Single video picked by the owner (2026-12-24): pinned id, like one31 and TERO
    Channel {
        videos: &["sDJLTal3zbU"],
        ..channel("Party Tyme Karaoke", (75001, 75999), parse::party_tyme)
    },
    // Picked by the owner (2026-12-24): the band's and the label's own channels, every karaoke upload they had
    Channel {
        videos: &["XhEqhy6WJD4", "fRinThVP9QE", "_1qdhGwJTS8", "ftVjRBmrims"],
        ..channel("MEAN", (76001, 76999), parse::mean)
    },
    Channel {
        videos: &["MB9zV3vCJ0E"],
        ..channel("Believe Records", (77001, 77999), parse::karaoke_version)
    },
    Channel {
        videos: &["oaY9ngbheF8", "74G77CZNn3k", "aFD9-cIxldM", "y3q7juWMX4k"],
        ..channel("Lipta", (78001, 78999), parse::lipta)
    },
    // Unofficial uploads (owner's call, 2026-12-25): fan and MIDI karaoke channels, marked "Unofficial" in the app and
    // kept only for songs no official channel above has (`song_core`). Single picks first, then whole channels.
    Channel {
        videos: &[
            "wcCTpNJAqHQ",
            "2OQYdJlokNo",
            "15wU4UD-PTY",
            "H3yH6SU8AqI",
            "vK87M5uE9mg",
        ],
        unofficial: true,
        ..channel("Unofficial picks", (79001, 79499), parse::any_karaoke)
    },
    Channel {
        videos: &["q-qU8FuS93M"],
        unofficial: true,
        ..channel(
            "Like Music Studio",
            (79501, 79999),
            parse::artist_first_karaoke,
        )
    },
    Channel {
        url: Some("https://www.youtube.com/@singthaisong/videos"),
        unofficial: true,
        ..channel("SINGTHAI", (80001, 81999), parse::singthai)
    },
    Channel {
        url: Some("https://www.youtube.com/@Korrakoch_midi/videos"),
        unofficial: true,
        ..channel("KIA Midi", (82001, 84999), parse::kia)
    },
];

/// Unofficial uploads kept next to the official one: another version people ask for (the duet, not the solo)
pub const KEEP_WITH_OFFICIAL: &[&str] = &["15wU4UD-PTY"]; // ลบไม่ได้ช่วยให้ลืม, INK WARUNTORN X BILLKIN

use app::booth::{Booth, Placement, Requester, SungBy};
use app::catalog::builtin_catalog;
use app::room::{
    booth_state, is_valid_key, key_from_bytes, phone_url, refusal, room_of, socket_url, BoothMessage, PhoneCommand,
    RemoteConfig, RoomId, RoomKey, ServerMessage, StageClock, StagePosition, STATE_MEDLEYS, STATE_NEXT,
};

/// The same vector is checked against `room_of` in worker/protocol.js (tests/room_protocol.test.mjs).
const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const ROOM: &str = "DwBzhbb51LfusnSGBa_hqY";

#[test]
fn test_room_id_matches_the_worker() {
    assert_eq!(room_of(&RoomKey(KEY.to_string())), RoomId(ROOM.to_string()));
}

#[test]
fn test_keys_are_43_base64url_chars() {
    assert_eq!(key_from_bytes(&[0; 32]).0, KEY);
    let key = key_from_bytes(&[0xfb; 32]);
    assert_eq!(key.0.len(), 43);
    assert!(key.0.contains('-') && key.0.contains('_'), "url-safe alphabet: {}", key.0);
    assert!(is_valid_key(&key));
    for bad in ["", "short", &format!("{KEY}A"), &KEY.replace('A', "+")] {
        assert!(!is_valid_key(&RoomKey(bad.to_string())), "{bad}");
    }
}

#[test]
fn test_links() {
    let room = RoomId(ROOM.to_string());
    assert_eq!(phone_url("https://ktv.example", &room), format!("https://ktv.example/remote#r={ROOM}"));
    assert_eq!(socket_url("https://ktv.example", &room).as_deref(), Some(format!("wss://ktv.example/api/room/{ROOM}?role=booth").as_str()));
    assert_eq!(socket_url("http://localhost:8788", &room).as_deref(), Some(format!("ws://localhost:8788/api/room/{ROOM}?role=booth").as_str()));
    assert_eq!(socket_url("file://", &room), None);
}

#[test]
fn test_phone_commands_parse_as_the_worker_forwards_them() {
    let parse = |text: &str| serde_json::from_str::<ServerMessage>(text).ok();
    assert_eq!(
        parse(r#"{"t":"cmd","from":7,"cmd":"queue","code":"10004"}"#),
        Some(ServerMessage::Cmd { from: 7, cmd: PhoneCommand::Queue { code: "10004".into(), by: SungBy::default() } })
    );
    assert_eq!(parse(r#"{"t":"cmd","from":1,"cmd":"skip"}"#), Some(ServerMessage::Cmd { from: 1, cmd: PhoneCommand::Skip }));
    assert_eq!(parse(r#"{"t":"cmd","from":1,"cmd":"volume_up"}"#), Some(ServerMessage::Cmd { from: 1, cmd: PhoneCommand::VolumeUp }));
    assert_eq!(parse(r#"{"t":"cmd","from":1,"cmd":"volume_down"}"#), Some(ServerMessage::Cmd { from: 1, cmd: PhoneCommand::VolumeDown }));
    assert_eq!(
        parse(r#"{"t":"cmd","from":2,"cmd":"queue_medley","title":"ยาวๆ"}"#),
        Some(ServerMessage::Cmd { from: 2, cmd: PhoneCommand::QueueMedley { title: "ยาวๆ".into(), by: SungBy::default() } })
    );
    assert_eq!(parse(r#"{"t":"phones","n":3}"#), Some(ServerMessage::Phones { n: 3, sheets: 0 }));
    assert_eq!(parse(r#"{"t":"phones","n":3,"sheets":2}"#), Some(ServerMessage::Phones { n: 3, sheets: 2 }));
    assert_eq!(parse(r#"{"t":"cmd","from":1,"cmd":"eject"}"#), None);
    assert_eq!(parse(r#"{"t":"hello"}"#), None);
}

#[test]
fn test_booth_messages_have_the_worker_shape() {
    let json = |msg: &BoothMessage| serde_json::to_value(msg).unwrap();
    assert_eq!(json(&BoothMessage::Hello { key: KEY.into() }), serde_json::json!({ "t": "hello", "key": KEY }));
    assert_eq!(
        json(&BoothMessage::Reply { to: 7, ok: false, text: "No".into() }),
        serde_json::json!({ "t": "reply", "to": 7, "ok": false, "text": "No" })
    );
    assert_eq!(json(&BoothMessage::CloseRoom), serde_json::json!({ "t": "close_room" }));
    assert_eq!(
        json(&BoothMessage::At(StagePosition { code: "10004".into(), secs: 12.5, moving: true })),
        serde_json::json!({ "t": "at", "code": "10004", "secs": 12.5, "moving": true })
    );
    let state = json(&BoothMessage::State { state: booth_state("Room 1", None, &[], false, 85) });
    assert_eq!(state["t"], "state");
    assert_eq!(state["state"]["now"], serde_json::Value::Null);
}

#[test]
fn test_state_sends_the_next_few_and_counts_the_rest() {
    let mut booth = Booth::default();
    for song in builtin_catalog().iter().take(STATE_NEXT + 3) {
        booth.add(song.clone(), Requester::Phone, Placement::Back);
    }
    let state = booth_state("Room 1", booth.current.as_ref(), &booth.queue, true, 60);
    let now = state.now.expect("a song on stage");
    assert_eq!(now.code, builtin_catalog()[0].code);
    assert_eq!(now.requester, "📱 Phone");
    assert_eq!(state.next.len(), STATE_NEXT);
    assert_eq!(state.next[0].title, builtin_catalog()[1].title);
    assert_eq!(state.waiting, STATE_NEXT + 2);
    assert!(state.playback);
    assert_eq!(state.volume, 60);
    // State bytes stay far under the Worker's 16 KB booth message cap
    let bytes = serde_json::to_string(&BoothMessage::State { state: booth_state("Room 1", booth.current.as_ref(), &booth.queue, true, 60) }).unwrap().len();
    assert!(bytes < 2048, "{bytes} bytes");
}

#[test]
fn test_phones_queue_only_unless_the_host_allows_playback() {
    let queue_only = RemoteConfig { enabled: true, allow_playback: false, mute_cheers: false };
    let playback = RemoteConfig { enabled: true, allow_playback: true, mute_cheers: false };
    assert_eq!(refusal(&PhoneCommand::Queue { code: "10004".into(), by: SungBy::default() }, &queue_only), None);
    assert_eq!(refusal(&PhoneCommand::QueueMedley { title: "Mix".into(), by: SungBy::default() }, &queue_only), None, "a medley is queued, not playback");
    for cmd in [PhoneCommand::Skip, PhoneCommand::Pause, PhoneCommand::Replay, PhoneCommand::VolumeUp, PhoneCommand::VolumeDown] {
        assert!(refusal(&cmd, &queue_only).is_some(), "{cmd:?}");
        assert_eq!(refusal(&cmd, &playback), None, "{cmd:?}");
    }
}

#[test]
fn test_remote_config_defaults_off_for_old_settings() {
    let mut saved = serde_json::to_value(app::types::AppSettings::default()).unwrap();
    saved.as_object_mut().unwrap().remove("remote").unwrap();
    let old: app::types::AppSettings = serde_json::from_value(saved).unwrap();
    assert_eq!(old.remote, RemoteConfig::default());
}

#[test]
fn test_volume_steps_stay_within_0_to_100() {
    let mut settings = app::types::AppSettings::default();
    assert_eq!(settings.volume(), 85, "default");
    assert_eq!(settings.volume_by(10), 95);
    assert_eq!(settings.volume_by(10), 100, "never above 100");
    assert_eq!(settings.volume_by(-250), 0, "never below 0");
    settings.volume = 400; // a hand-edited save
    assert_eq!(settings.volume(), 100);
    assert_eq!(settings.volume_by(-5), 95);
}

#[test]
fn test_state_lists_saved_medleys_by_title_and_stays_under_the_worker_cap() {
    use app::medley::{MedleyBook, MAX_TITLE_CHARS};
    let empty = serde_json::to_value(booth_state("Room 1", None, &[], false, 85)).unwrap();
    assert!(empty.get("medleys").is_none(), "no saved medleys: nothing extra on the wire");

    let mut book = MedleyBook::default();
    for song in builtin_catalog().iter().take(2) {
        book.add_song(song).unwrap();
    }
    book.save_draft().unwrap();
    let state = booth_state("Room 1", None, &[], false, 85).with_medleys(&book.saved);
    assert_eq!(serde_json::to_value(&state).unwrap()["medleys"], serde_json::json!([{ "title": "Medley 1", "parts": 2 }]));

    // A full book of longest Thai titles, beside a full queue: still far under 16 KB
    let mut booth = Booth::default();
    for song in builtin_catalog().iter().take(STATE_NEXT + 3) {
        booth.add(song.clone(), Requester::Phone, Placement::Back);
    }
    let mut saved = Vec::new();
    for i in 0..STATE_MEDLEYS + 5 {
        let mut medley = book.saved[0].clone();
        medley.title = format!("{i:02}{}", "ก".repeat(MAX_TITLE_CHARS - 2));
        saved.push(medley);
    }
    let state = booth_state("Room 1", booth.current.as_ref(), &booth.queue, true, 60).with_medleys(&saved);
    assert_eq!(state.medleys.len(), STATE_MEDLEYS);
    let text = serde_json::to_string(&BoothMessage::State { state }).unwrap();
    assert!(text.chars().count() < 4096, "{} characters", text.chars().count());
}

fn by(name: Option<&str>, owner: &str) -> SungBy {
    SungBy { name: name.map(str::to_string), owner: Some(owner.to_string()) }
}

#[test]
fn test_phone_songs_carry_the_name_and_tag_the_worker_adds() {
    let parse = |text: &str| match serde_json::from_str::<ServerMessage>(text).unwrap() {
        ServerMessage::Cmd { cmd, .. } => cmd,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        parse(r#"{"t":"cmd","from":7,"cmd":"queue","code":"10004","name":"แนน","owner":"tag1"}"#),
        PhoneCommand::Queue { code: "10004".into(), by: by(Some("แนน"), "tag1") }
    );
    let remove = parse(r#"{"t":"cmd","from":7,"cmd":"remove","id":12,"owner":"tag1"}"#);
    let swap = parse(r#"{"t":"cmd","from":7,"cmd":"swap","id":12,"code":"10005","owner":"tag1"}"#);
    assert_eq!(remove, PhoneCommand::Remove { id: 12, owner: "tag1".into() });
    assert_eq!(swap, PhoneCommand::Swap { id: 12, owner: "tag1".into(), code: "10005".into() });
    let queue_only = RemoteConfig { enabled: true, allow_playback: false, mute_cheers: false };
    assert_eq!(refusal(&remove, &queue_only), None, "guests may always change their own songs");
    assert_eq!(refusal(&swap, &queue_only), None);
}

#[test]
fn test_state_tells_each_phone_its_songs_past_the_first_few_and_fits_the_worker_cap() {
    let cat = builtin_catalog();
    let mut booth = Booth::default();
    booth.add_by(cat[0].clone(), Requester::Phone, Placement::Back, &by(Some("Nan"), "tag-nan"));
    for song in cat.iter().skip(1).take(7) {
        booth.add(song.clone(), Requester::Guest, Placement::Back);
    }
    booth.add_by(cat[9].clone(), Requester::Phone, Placement::Back, &by(None, "tag-boy"));
    let state = booth_state("Room 1", booth.current.as_ref(), &booth.queue, false, 60);
    let now = state.now.as_ref().unwrap();
    assert_eq!((now.singer.as_deref(), now.owner.as_deref()), (Some("Nan"), Some("tag-nan")));
    assert_eq!(state.owned.len(), 1, "the song on stage is not waiting");
    assert_eq!((state.owned[0].owner.as_str(), state.owned[0].ahead), ("tag-boy", 7));

    // The worst night: everything from phones with the longest names, and a full medley list
    let name = "ก".repeat(24);
    let mut song = cat[0].clone();
    song.title = "ก".repeat(120);
    song.artist = "ข".repeat(80);
    for _ in 0..80 {
        booth.add_by(song.clone(), Requester::Phone, Placement::Back, &by(Some(&name), "0123456789abcdef"));
    }
    let mut state = booth_state("Room 1", booth.current.as_ref(), &booth.queue, true, 60);
    state.medleys = vec![app::room::StateMedley { title: "ค".repeat(60), parts: 12 }; STATE_MEDLEYS];
    let text = serde_json::to_string(&BoothMessage::State { state }).unwrap();
    assert!(text.chars().count() < 16384, "{} characters", text.chars().count());
}

#[test]
fn cheers_are_open_to_every_phone_until_the_host_turns_them_off() {
    let msg: ServerMessage = serde_json::from_str(r#"{"t":"cmd","from":3,"cmd":"cheer","clap":4,"heart":0,"fire":1}"#).unwrap();
    let cheer = PhoneCommand::Cheer(app::booth::CheerCount { clap: 4, heart: 0, fire: 1 });
    assert_eq!(msg, ServerMessage::Cmd { from: 3, cmd: cheer.clone() });
    let open: RemoteConfig = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
    assert_eq!(refusal(&cheer, &open), None, "settings saved before cheers allow them");
    assert!(refusal(&cheer, &RemoteConfig { mute_cheers: true, ..open }).is_some());
}

/// `(secs, moving)` of what is sent for looks at `(ms, secs)`.
fn told(clock: &mut StageClock, looks: &[(f64, f64)]) -> Vec<(f64, bool)> {
    looks.iter().filter_map(|&(ms, secs)| clock.look("10004", secs, ms)).map(|p| (p.secs, p.moving)).collect()
}

#[test]
fn test_chord_screens_hear_the_position_only_when_their_own_count_would_be_wrong() {
    let mut clock = StageClock::default();
    assert_eq!(told(&mut clock, &[(0.0, 5.0), (500.0, 5.5)]), [], "nobody listens");
    clock.listeners(1);
    // At once (the first look cannot know it plays), then nothing while it plays on evenly
    assert_eq!(told(&mut clock, &[(1000.0, 6.0), (1500.0, 6.5), (2000.0, 7.0), (2500.0, 7.6)]), [(6.0, false), (6.5, true)]);
    // Paused, still paused, a seek while paused, playing again
    assert_eq!(told(&mut clock, &[(3000.0, 7.6), (3500.0, 7.6)]), [(7.6, false)]);
    assert_eq!(told(&mut clock, &[(4000.0, 60.0), (4500.0, 60.0)]), [(60.0, false)]);
    assert_eq!(told(&mut clock, &[(5000.0, 60.4), (5500.0, 60.9)]), [(60.4, true)]);
    // A seek while playing, back or on
    assert_eq!(told(&mut clock, &[(6000.0, 30.0), (6500.0, 30.5)]), [(30.0, true)]);
    // Another song, and a screen that joins, hear it at once
    assert!(clock.look("10005", 0.0, 7000.0).is_some_and(|p| p.code == "10005" && !p.moving));
    clock.listeners(2);
    assert!(clock.look("10005", 0.0, 7500.0).is_some());
    assert_eq!(clock.look("10005", f64::NAN, 8000.0), None);
}

#[test]
fn test_chord_screens_are_told_again_every_ten_seconds() {
    let mut clock = StageClock::default();
    clock.listeners(1);
    let looks: Vec<_> = (0..60).map(|i| (f64::from(i) * 500.0, f64::from(i) * 0.5)).collect();
    // First look (not known to be moving), then moving, then every 10 s
    assert_eq!(told(&mut clock, &looks), [(0.0, false), (0.5, true), (10.5, true), (20.5, true)]);
}

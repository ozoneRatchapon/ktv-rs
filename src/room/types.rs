//! Phone remote wire types (roadmap Phase 3). JSON with a `t` tag, as `worker/protocol.js` parses it.

use serde::{Deserialize, Serialize};

use crate::booth::{CheerCount, SungBy};

/// The booth's secret: 43 base64url chars (32 random bytes). Whoever holds it is the room's booth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomKey(pub String);

/// The room's public id: 22 base64url chars from SHA-256 of the key (see [`super::room_of`]). In the phone link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomId(pub String);

/// Booth settings for the remote (saved with the other settings; the key is stored on its own).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteConfig {
    /// Connect to the room and show the phone QR (off by default: no network until the host turns it on).
    #[serde(default)]
    pub enabled: bool,
    /// Phones may also skip, pause, replay and change the volume. Off: phones can only queue songs (safe in a bar
    /// full of guests).
    #[serde(default)]
    pub allow_playback: bool,
    /// Phones may not send cheers (👏 ❤️ 🔥, shown under the video).
    #[serde(default)]
    pub mute_cheers: bool,
}

/// What a phone asked for. Codes are checked (5 digits) by the Worker and again by the booth.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PhoneCommand {
    Queue {
        code: String,
        #[serde(flatten)]
        by: SungBy,
    },
    /// One of the booth's saved medleys, by title (the phone lists them from [`BoothState::medleys`]).
    QueueMedley {
        title: String,
        #[serde(flatten)]
        by: SungBy,
    },
    /// Take back the phone's own waiting song.
    Remove { id: u64, owner: String },
    /// Another song in the place of the phone's own waiting one.
    Swap { id: u64, owner: String, code: String },
    /// Taps on 👏 ❤️ 🔥 since the phone's last message. Not answered: the phone shows its own taps.
    Cheer(CheerCount),
    Skip,
    Pause,
    Replay,
    VolumeUp,
    VolumeDown,
}

impl PhoneCommand {
    /// Skip / pause / replay / volume: allowed only when the host turned on [`RemoteConfig::allow_playback`].
    pub fn is_playback(&self) -> bool {
        !matches!(self, Self::Queue { .. } | Self::QueueMedley { .. } | Self::Remove { .. } | Self::Swap { .. } | Self::Cheer(_))
    }
}

/// Worker → booth.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Phones and chord screens connected to the room right now.
    Phones {
        n: u32,
        #[serde(default)]
        sheets: u32,
    },
    Cmd {
        from: u32,
        #[serde(flatten)]
        cmd: PhoneCommand,
    },
}

/// Booth → Worker.
// Built, sent and dropped one at a time: boxing the state would save nothing
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum BoothMessage {
    Hello { key: String },
    State { state: BoothState },
    Reply { to: u32, ok: bool, text: String },
    /// Where the song on stage is, for chord screens (see [`super::StageClock`]).
    At(StagePosition),
    /// The booth made a new link: phones on this room are disconnected and told to scan again.
    CloseRoom,
}

/// A place in the song on stage: seconds of its karaoke video, and whether it plays on from there.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StagePosition {
    pub code: String,
    pub secs: f64,
    pub moving: bool,
}

/// What phones see: the song on stage, the next few, and whether playback buttons work.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BoothState {
    pub room: String,
    pub now: Option<StateSong>,
    pub next: Vec<StateSong>,
    /// Songs waiting in total (`next` holds only the first few).
    pub waiting: usize,
    /// Every waiting entry that came from a phone (the first [`super::STATE_OWNED`]), so each guest sees their own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owned: Vec<StateOwned>,
    pub playback: bool,
    /// Whether phones show the cheer buttons.
    pub cheers: bool,
    /// Booth volume 0-100, shown beside the phone's volume buttons.
    pub volume: u32,
    /// The booth's saved medleys (the first [`super::STATE_MEDLEYS`]), which a phone can queue by title.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub medleys: Vec<StateMedley>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StateMedley {
    pub title: String,
    pub parts: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StateSong {
    pub code: String,
    pub title: String,
    pub artist: String,
    /// Paid on-chain (★ TIP) or queued from a phone: shown so guests see why a song jumped ahead.
    pub requester: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// A phone's waiting song or medley.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StateOwned {
    pub id: u64,
    pub owner: String,
    pub title: String,
    /// Songs and medleys that go on before it, without the one on stage.
    pub ahead: usize,
    /// A medley can be taken back but not swapped.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub medley: bool,
}

/// What the booth's socket reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketEvent {
    Open,
    Message(String),
    Closed(u16),
}

/// The booth's link to its room, for the Keypad tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkStatus {
    #[default]
    Off,
    Connecting,
    Online { phones: u32, sheets: u32 },
    /// Another tab or device opened this room as the booth; this one stopped (so two tabs never fight).
    Replaced,
}

/// Close codes from `worker/protocol.js` (`CLOSE`).
pub const CLOSE_REPLACED: u16 = 4001;

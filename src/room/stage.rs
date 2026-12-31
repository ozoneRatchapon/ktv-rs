//! Where the song on stage is, for chord screens on other devices (plan 010). A screen counts on by itself between two
//! messages, so the booth speaks only when that would be wrong: another song, play, pause, a seek, and now and then.
//! Pure, tested on the host.

use super::types::StagePosition;

/// A screen's own count may be this far off before it is told again.
const MAX_DRIFT_SECS: f64 = 0.4;
/// While the song plays it is told again at least this often.
const RESEND_MS: f64 = 10_000.0;
/// Between two looks a playing song moves on by more than the first and less than the second; more is a seek.
const STEP_SECS: std::ops::Range<f64> = 0.05..3.0;

#[derive(Debug, Default)]
pub struct StageClock {
    /// Chord screens in the room: with none, nothing is sent.
    screens: u32,
    seen: Option<(String, f64)>,
    moving: bool,
    sent: Option<(StagePosition, f64)>,
}

impl StageClock {
    /// The room says how many chord screens listen (also after each one joins, so a new one hears the position at once).
    pub fn listeners(&mut self, screens: u32) {
        self.screens = screens;
        self.sent = None;
    }

    /// Look at the player (about twice a second): what to tell the screens, if anything.
    pub fn look(&mut self, code: &str, secs: f64, now_ms: f64) -> Option<StagePosition> {
        if self.screens == 0 || !secs.is_finite() {
            return None;
        }
        let step = self.seen.as_ref().filter(|(seen, _)| seen == code).map(|(_, at)| secs - at);
        self.moving = match step {
            None => false,
            Some(step) if STEP_SECS.contains(&step) => true,
            Some(step) if step.abs() <= STEP_SECS.start => false,
            // A seek says nothing about playing or not
            Some(_) => self.moving,
        };
        self.seen = Some((code.to_string(), secs));
        let known = self.sent.as_ref().is_some_and(|(last, at)| {
            let counted = if last.moving { (now_ms - at) / 1000.0 } else { 0.0 };
            last.code == code
                && last.moving == self.moving
                && (last.secs + counted - secs).abs() <= MAX_DRIFT_SECS
                && !(self.moving && now_ms - at >= RESEND_MS)
        });
        if known {
            return None;
        }
        let position = StagePosition { code: code.to_string(), secs: (secs * 100.0).round() / 100.0, moving: self.moving };
        self.sent = Some((position.clone(), now_ms));
        Some(position)
    }
}

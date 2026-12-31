//! "Joins well" (plan 010 C3): which songs with a chord sheet can follow a part. Tempo comes first (a change of speed is
//! what a room notices), then key, then what the songs are about. A hint from the sheets only: nobody has listened to the join.

use crate::chords::{theme_step, Key, KeyStep, SheetBook, SheetFacts, Theme, ThemeStep};

/// Songs further apart in speed than this do not join.
pub const MAX_TEMPO_CHANGE: f64 = 0.12;
/// Less than this and the speed counts as the same.
const SAME_TEMPO: f64 = 0.02;
/// Cost, in percent of tempo change, of counting in half or double time, of each step of key distance, and of a tempo
/// nobody knows.
const FOLD_COST: f64 = 3.0;
const KEY_COST: f64 = 2.0;
const UNKNOWN_COST: f64 = 20.0;

/// Less than two steps of key distance at most: the subject decides between songs that join about equally well.
fn theme_cost(step: ThemeStep) -> f64 {
    match step {
        ThemeStep::Same => 0.0,
        ThemeStep::Follows => 1.0,
        ThemeStep::Unknown => 2.0,
        ThemeStep::Apart => 3.5,
    }
}

/// How the speed changes over a join.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TempoStep {
    /// Beats per minute faster (negative: slower), rounded; 0 is as good as the same.
    By(i32),
    /// The next song's beat is about half as fast: two of the old beats to one of its own.
    Half,
    /// The next song's beat is about twice as fast.
    Double,
    /// One of the sheets has no tempo.
    Unknown,
}

impl TempoStep {
    pub fn label(self) -> String {
        match self {
            Self::By(0) => "same speed".to_string(),
            Self::By(n) if n > 0 => format!("{n} BPM faster"),
            Self::By(n) => format!("{} BPM slower", -n),
            Self::Half => "half-time feel".to_string(),
            Self::Double => "double-time feel".to_string(),
            Self::Unknown => "speed unknown, try it by ear".to_string(),
        }
    }
}

/// A song that can follow.
#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    pub code: String,
    pub key: Key,
    pub bpm: Option<f64>,
    pub key_step: KeyStep,
    pub tempo: TempoStep,
    pub theme: Option<Theme>,
    pub theme_step: ThemeStep,
}

impl Join {
    /// What it is about, and how that follows on; `None` without a theme.
    pub fn theme_label(&self) -> Option<String> {
        let theme = self.theme?.label();
        Some(match self.theme_step {
            ThemeStep::Same => format!("also {theme}"),
            ThemeStep::Follows => format!("the story goes on: {theme}"),
            ThemeStep::Apart | ThemeStep::Unknown => theme.to_string(),
        })
    }
}

/// The change of speed and its size (0 = none), or `None` when it is too big.
fn tempo_step(from: Option<f64>, to: Option<f64>) -> Option<(TempoStep, f64)> {
    let (Some(from), Some(to)) = (from, to) else { return Some((TempoStep::Unknown, UNKNOWN_COST)) };
    let change = |beat: f64| (beat / from - 1.0).abs();
    let straight = match change(to) < SAME_TEMPO {
        true => TempoStep::By(0),
        false => TempoStep::By((to - from).round() as i32),
    };
    [(straight, change(to), 0.0), (TempoStep::Half, change(to * 2.0), FOLD_COST), (TempoStep::Double, change(to / 2.0), FOLD_COST)]
        .into_iter()
        .filter(|(_, change, _)| *change <= MAX_TEMPO_CHANGE)
        .map(|(step, change, extra)| (step, change * 100.0 + extra))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Songs with a sheet that join well after `from`, best first, leaving out the codes in `used`. Empty when the key of
/// `from` is not known.
pub fn joins_after(from: SheetFacts, sheets: &SheetBook, used: &[&str]) -> Vec<Join> {
    let Some(from_key) = from.key else { return Vec::new() };
    let mut found: Vec<(f64, Join)> = sheets
        .iter()
        .filter(|(code, _)| !used.contains(code))
        .filter_map(|(code, facts)| {
            let key = facts.key?;
            let key_step = from_key.step(key);
            if key_step == KeyStep::Far {
                return None;
            }
            let (tempo, cost) = tempo_step(from.bpm, facts.bpm)?;
            let theme_step = theme_step(from.theme, facts.theme);
            let cost = cost + KEY_COST * f64::from(from_key.distance(key)) + theme_cost(theme_step);
            Some((cost, Join { code: code.to_string(), key, bpm: facts.bpm, key_step, tempo, theme: facts.theme, theme_step }))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.code.cmp(&b.1.code)));
    found.into_iter().map(|(_, join)| join).collect()
}

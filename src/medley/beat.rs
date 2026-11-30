//! On the beat (plan 004 M3): with a song's tapped beat grid, a part starts on a beat and lasts whole bars, and a
//! later part is counted in over the join. Without a grid the part is played as marked.

use super::plan::MIN_PART_SECS;
use super::types::{MedleySlot, Span};
use crate::tempo::{BeatGrid, CountIn};

/// `span` moved onto `grid`: the start to its nearest beat (never before 0 s), the end to a whole number of bars
/// after it (the nearest, at least [`MIN_PART_SECS`], inside the song). The span as it was when no such part fits.
pub fn on_beat(span: Span, grid: &BeatGrid, duration_secs: u32) -> Span {
    let start = match grid.nearest_beat(span.start) {
        s if s < 0.0 => s + (-s / grid.period).ceil() * grid.period,
        s => s,
    };
    let bar = grid.bar();
    let limit = match duration_secs {
        0 => f64::INFINITY,
        d => f64::from(d),
    };
    let fewest = (MIN_PART_SECS / bar).ceil();
    let most = ((limit - start) / bar + 1e-9).floor();
    let bars = ((span.end - start) / bar).round().clamp(fewest, most.max(fewest));
    // A hair past the song's end is float noise, not a bar too many
    let end = (start + bars * bar).min(limit);
    match bars <= most && end - start >= MIN_PART_SECS - 1e-9 {
        true => Span { start, end },
        false => span,
    }
}

impl MedleySlot {
    /// For a later part with a beat grid: play from a little before its first beat and click it in, so the join
    /// lands on the beat. `None` for the first part (the MC introduces it) or a part without a grid.
    pub fn lead_in(&self) -> Option<CountIn> {
        self.beat.filter(|_| self.is_join()).map(|grid| grid.count_in(self.span.start))
    }

    /// Karaoke second this part plays from: its lead-in's start, else its own start.
    pub fn play_from(&self) -> f64 {
        self.lead_in().map_or(self.span.start, |plan| plan.start)
    }
}

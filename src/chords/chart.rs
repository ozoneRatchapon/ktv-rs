use ktv_chordsheet::{add_chord, Chord, Key, MIN_KEY_MARKS};

use super::types::{ChordChart, ChordMark, MERGE_SECS};

impl ChordChart {
    pub fn marks(&self) -> &[ChordMark] {
        &self.marks
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// Put `chord` at `at_secs` (clamped to 0, rounded to 0.01 s), keeping the chart sorted; a mark within
    /// [`MERGE_SECS`] is replaced.
    pub fn insert(&mut self, at_secs: f64, chord: Chord) {
        // Hundredths are finer than any tap; they keep the saved and copied JSON short
        let at_secs = (at_secs.max(0.0) * 100.0).round() / 100.0;
        let mark = ChordMark { at_secs, chord: chord.to_string() };
        match self.marks.iter().position(|m| (m.at_secs - at_secs).abs() < MERGE_SECS) {
            Some(i) => self.marks[i] = mark,
            None => {
                let i = self.marks.partition_point(|m| m.at_secs < at_secs);
                self.marks.insert(i, mark);
            }
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.marks.len() {
            self.marks.remove(index);
        }
    }

    /// Indexes of the chord sounding at `secs` (none before the first mark) and of the next change.
    pub fn position(&self, secs: f64) -> (Option<usize>, Option<usize>) {
        let i = self.marks.partition_point(|m| m.at_secs <= secs);
        (i.checked_sub(1), (i < self.marks.len()).then_some(i))
    }

    /// Chords used so far, in order of first use: one-tap buttons for the next change.
    pub fn palette(&self) -> Vec<&str> {
        let mut seen = Vec::new();
        for mark in &self.marks {
            if !seen.contains(&mark.chord.as_str()) {
                seen.push(mark.chord.as_str());
            }
        }
        seen
    }

    /// Drop marks that are not a valid chord or time (hand-edited storage), re-sort, and merge near-duplicates.
    pub fn sanitized(self) -> Self {
        let mut clean = Self::default();
        for mark in self.marks {
            if let (true, Ok(chord)) = (mark.at_secs.is_finite(), mark.chord.parse::<Chord>()) {
                clean.insert(mark.at_secs, chord);
            }
        }
        clean
    }

    /// The key of the stretch `start..end` (karaoke seconds), from the chords sounding in it weighted by how long
    /// each sounds (roots and basses count double). None with fewer than [`MIN_KEY_MARKS`] chords sounding in it.
    pub fn key_between(&self, start: f64, end: f64) -> Option<Key> {
        let marks = self.marks();
        let first = marks.partition_point(|m| m.at_secs <= start).saturating_sub(1);
        let mut weights = [0.0; 12];
        let mut sounding = 0;
        for (i, mark) in marks.iter().enumerate().skip(first) {
            if mark.at_secs >= end {
                break;
            }
            let until = marks.get(i + 1).map_or(end, |next| next.at_secs.min(end));
            let secs = until - mark.at_secs.max(start);
            let (true, Ok(chord)) = (secs > 0.0, mark.chord.parse::<Chord>()) else { continue };
            sounding += 1;
            add_chord(&mut weights, &chord, secs);
        }
        (sounding >= MIN_KEY_MARKS).then(|| Key::best_fit(&weights)).flatten()
    }

    /// The chart as JSON for sharing or backup (`[{"at_secs":12.3,"chord":"Am"}, ...]`).
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

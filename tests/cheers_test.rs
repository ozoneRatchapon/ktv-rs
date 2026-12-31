//! Cheers from phones (plan 011 K5).

use app::booth::{CheerCount, Cheers};

#[test]
fn cheers_add_up_for_the_song_on_stage_and_start_again_with_the_next() {
    let mut cheers = Cheers::default();
    let tap = CheerCount { clap: 2, heart: 1, fire: 0 };
    cheers.add(7, tap);
    cheers.add(7, tap);
    assert_eq!(cheers.of(7), [("👏", 4), ("❤️", 2), ("🔥", 0)]);
    assert_eq!((cheers.total(7), cheers.total(8)), (6, 0), "the next song has none yet");
    cheers.add(8, CheerCount { fire: 1, ..CheerCount::default() });
    assert_eq!(cheers.of(8), [("👏", 0), ("❤️", 0), ("🔥", 1)]);
    assert_eq!(cheers.total(7), 0);
}

//! Fair turns: singers take turns, so one guest asking for five songs does not make the others wait for all five.
//!
//! Every waiting song has a round: a singer's first waiting song is round 1, their second round 2 (one more when they
//! are on stage now). Lower rounds go first, in the order asked. A medley is one turn and is never split. Tips and
//! "queue next" keep their place at the front; a song nobody put a name on counts as a new singer's first.

use std::collections::HashMap;

use super::types::Requester;
use crate::types::QueueItem;

/// Songs taken as one turn: a single song, or a medley's parts.
fn units(queue: Vec<QueueItem>) -> Vec<Vec<QueueItem>> {
    let mut out: Vec<Vec<QueueItem>> = Vec::new();
    for item in queue {
        match out.last_mut() {
            Some(unit) if item.is_medley_join() => unit.push(item),
            _ => out.push(vec![item]),
        }
    }
    out
}

/// Same name (any case) or, without one, the same phone.
fn who(name: Option<&str>, owner: Option<&str>) -> Option<String> {
    match (name, owner) {
        (Some(name), _) => Some(format!("name:{}", name.to_lowercase())),
        (None, Some(owner)) => Some(format!("phone:{owner}")),
        (None, None) => None,
    }
}

fn singer_of(item: &QueueItem) -> Option<String> {
    who(item.singer.as_deref(), item.owner.as_deref())
}

fn goes_first(item: &QueueItem) -> bool {
    [Requester::Tip.label(), Requester::Priority.label()].contains(&item.requester.as_str())
}

/// Counts turns as they are met, starting with the song on stage.
struct Rounds(HashMap<String, usize>);

impl Rounds {
    fn starting_with(current: Option<&QueueItem>) -> Self {
        Self(current.and_then(singer_of).map(|singer| (singer, 1)).into_iter().collect())
    }

    fn next(&mut self, singer: Option<String>) -> usize {
        match singer {
            Some(singer) => {
                let turns = self.0.entry(singer).or_default();
                *turns += 1;
                *turns
            }
            None => 1,
        }
    }

    fn of(&mut self, item: &QueueItem) -> usize {
        if goes_first(item) { 0 } else { self.next(singer_of(item)) }
    }
}

/// Where a new song by this singer goes: behind the last song of its round or an earlier one.
pub(super) fn slot(
    current: Option<&QueueItem>,
    queue: &[QueueItem],
    name: Option<&str>,
    owner: Option<&str>,
) -> usize {
    let mut rounds = Rounds::starting_with(current);
    let lead = queue.iter().take_while(|it| it.is_medley_join()).count();
    let mut ends: Vec<(usize, usize)> = Vec::new();
    for (i, item) in queue.iter().enumerate().skip(lead) {
        match ends.last_mut() {
            Some((_, end)) if item.is_medley_join() => *end = i + 1,
            _ => ends.push((rounds.of(item), i + 1)),
        }
    }
    let mine = rounds.next(who(name, owner));
    ends.iter().rev().find(|(round, _)| *round <= mine).map_or(lead, |(_, end)| *end)
}

/// The whole queue in turn order (the rest of a medley on stage stays in front).
pub(super) fn sorted(current: Option<&QueueItem>, mut queue: Vec<QueueItem>) -> Vec<QueueItem> {
    let rest = queue.split_off(queue.iter().take_while(|it| it.is_medley_join()).count());
    let mut rounds = Rounds::starting_with(current);
    let mut turns: Vec<(usize, Vec<QueueItem>)> =
        units(rest).into_iter().map(|unit| (rounds.of(&unit[0]), unit)).collect();
    turns.sort_by_key(|(round, _)| *round);
    queue.extend(turns.into_iter().flat_map(|(_, unit)| unit));
    queue
}

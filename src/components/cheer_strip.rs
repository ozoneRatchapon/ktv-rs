use dioxus::prelude::*;

use crate::booth::Cheers;

/// Emoji crossing the strip at once (a full room tapping must not slow the video down).
const MAX_FLYING: usize = 14;
/// Flown per kind for one message, however many taps it holds.
const FLOWN_PER_KIND: u32 = 3;

/// Cheers from phones, under the video and never over it. The strip keeps its height while phones may cheer, so the
/// video does not change size in the middle of a song.
#[component]
pub fn CheerStrip(cheers: ReadSignal<Cheers>, entry: u64) -> Element {
    let mut flying = use_signal(Vec::<(u64, &'static str)>::new);
    let mut next_id = use_signal(|| 0u64);
    let mut seen = use_signal(|| cheers.peek().of(entry));
    use_effect(use_reactive!(|entry| {
        let now = cheers.read().of(entry);
        let before = seen.replace(now);
        for ((emoji, n), (_, old)) in now.into_iter().zip(before) {
            for _ in 0..n.saturating_sub(old).min(FLOWN_PER_KIND) {
                let id = *next_id.peek();
                next_id.set(id + 1);
                flying.write().push((id, emoji));
            }
        }
        let extra = flying.peek().len().saturating_sub(MAX_FLYING);
        if extra > 0 {
            flying.write().drain(..extra);
        }
    }));
    let counts = cheers.read().of(entry);
    let quiet = cheers.read().total(entry) == 0;

    rsx! {
        div { class: "cheer-strip", aria_label: "Cheers from phones",
            if quiet {
                span { class: "cheer-hint", "Cheer from your phone: 👏 ❤️ 🔥" }
            }
            for (emoji, n) in counts.into_iter().filter(|(_, n)| *n > 0) {
                // A new key plays the pop again
                span { key: "{emoji}{n}", class: "cheer-count", "{emoji} {n}" }
            }
            div { class: "cheer-lane", aria_hidden: "true",
                for (id, emoji) in flying() {
                    span {
                        key: "{id}",
                        class: "cheer-fly",
                        style: "animation-delay: {id % 7 * 90}ms",
                        onanimationend: move |_| flying.write().retain(|(other, _)| *other != id),
                        "{emoji}"
                    }
                }
            }
        }
    }
}

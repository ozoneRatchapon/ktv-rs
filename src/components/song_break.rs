use dioxus::prelude::*;

use crate::booth::{count_down, Rest};
use crate::browser;
use crate::types::QueueItem;

const TICK_MS: i32 = 200;

/// Between two songs, under the video (never over it): who sings next, what, and the seconds left.
#[component]
pub fn SongBreakStrip(
    /// The head of the queue right now: it may change during the break.
    next: Option<QueueItem>,
    secs: u32,
    rest: Signal<Option<Rest>>,
    on_start: EventHandler<()>,
) -> Element {
    let mut shown = use_signal(|| secs);
    let held = rest().is_some_and(|r| r.held);
    // By the clock, not by counting ticks: a browser slows timers down in a hidden tab
    use_future(move || async move {
        let mut left_ms = f64::from(secs) * 1000.0;
        let mut last = js_sys::Date::now();
        while left_ms > 0.0 {
            browser::sleep_ms(TICK_MS).await;
            let now = js_sys::Date::now();
            left_ms = count_down(left_ms, now - last, rest.peek().is_some_and(|r| r.held));
            last = now;
            let left = (left_ms / 1000.0).ceil() as u32;
            if *shown.peek() != left {
                shown.set(left);
            }
        }
        on_start.call(());
    });

    rsx! {
        div { class: if held { "song-break held" } else { "song-break" },
            span { class: "song-break-count", aria_hidden: "true",
                if held { "⏸" } else { "{shown}" }
            }
            div { class: "song-break-who", role: "status",
                span { class: "song-break-label", "NEXT UP" }
                match &next {
                    Some(item) => rsx! {
                        if let Some(name) = &item.singer {
                            span { class: "song-break-singer", lang: "th", "🎤 {name}" }
                        }
                        span {
                            class: if item.singer.is_some() { "song-break-song" } else { "song-break-singer" },
                            lang: "th",
                            "{item.entry_title()}"
                            if item.part.is_none() { " - {item.song.artist}" }
                        }
                    },
                    None => rsx! { span { class: "song-break-song", "Queue is empty: Auto-DJ picks the next song" } },
                }
            }
            button {
                class: "ctrl-btn action-btn song-break-hold",
                title: "Hold the countdown until everyone is ready (Space)",
                onclick: move |_| {
                    if let Some(r) = rest.write().as_mut() {
                        r.held = !r.held;
                    }
                },
                if held { "Continue" } else { "Wait" }
            }
            button {
                class: "ctrl-btn action-btn primary-glow song-break-start",
                onclick: move |_| on_start.call(()),
                "Start now"
            }
        }
    }
}

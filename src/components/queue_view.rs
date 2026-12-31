use dioxus::prelude::*;
use crate::booth::{self, SongBreak};
use crate::components::score_card::ScoreHistory;
use crate::components::singer_tag::SingerTag;
use crate::recommendation::AnticipatedRecommendation;
use crate::score::{LeaderRow, TakeResult};
use crate::types::{QueueItem, Song};

#[component]
pub fn QueueView(
    queue: Vec<QueueItem>,
    current_item: Option<QueueItem>,
    anticipated: Vec<AnticipatedRecommendation>,
    score_history: Vec<TakeResult>,
    /// Tonight's best take per named singer.
    leaders: Vec<LeaderRow>,
    /// Names to pick from when saying who sings.
    singers: Vec<String>,
    on_singer: EventHandler<(u64, Option<String>)>,
    /// Singers take turns (else first come, first served).
    fair_turns: bool,
    on_fair_turns: EventHandler<bool>,
    song_break: SongBreak,
    on_song_break: EventHandler<SongBreak>,
    on_skip: EventHandler<()>,
    on_remove: EventHandler<u64>,
    on_move_up: EventHandler<usize>,
    on_move_down: EventHandler<usize>,
    on_clear_queue: EventHandler<()>,
    on_queue_song: EventHandler<Song>,
    on_play_song: EventHandler<Song>,
    on_simulate_end: EventHandler<()>,
    /// Curator mode (Settings → Guide Timing Tools): shows the "End Song" test control.
    show_dev_tools: bool,
    /// Shown under the queue list (the medley builder).
    children: Element,
) -> Element {
    rsx! {
        div { class: "queue-container",
            // Currently Playing Card
            div { class: "now-playing-section",
                div { class: "now-playing-header-row",
                    div { class: "section-badge", "NOW SINGING" }
                    if show_dev_tools && current_item.is_some() {
                        button {
                            class: "test-end-btn",
                            title: "Simulate video ending to test auto-advance to next song",
                            onclick: move |_| on_simulate_end.call(()),
                            "End Song"
                        }
                    }
                }

                if let Some(curr) = current_item {
                    div { class: "now-playing-card",
                        div { class: "now-left",
                            div { class: "live-indicator",
                                span { class: "wave-bar" }
                                span { class: "wave-bar" }
                                span { class: "wave-bar" }
                            }
                            div { class: "now-meta",
                                div { class: "now-code", "#{curr.song.code}"
                                    if let Some(slot) = &curr.part {
                                        span { class: "medley-badge", lang: "th", "{slot.label()}" }
                                    }
                                }
                                h3 { class: "now-song-title", lang: "th", "{curr.song.title}" }
                                p { class: "now-song-artist", lang: "th", "{curr.song.artist} • {curr.song.channel}" }
                                SingerTag {
                                    key: "{curr.queue_id}",
                                    queue_id: curr.queue_id,
                                    name: curr.singer.clone(),
                                    singers: singers.clone(),
                                    on_name: move |name| on_singer.call((curr.queue_id, name)),
                                }
                            }
                        }
                        div { class: "now-actions",
                            button {
                                class: "skip-btn primary-glow",
                                onclick: move |_| on_skip.call(()),
                                "Skip"
                            }
                        }
                    }
                } else {
                    div { class: "empty-now-playing",
                        p { "No song currently playing. Select a song from the catalog to begin." }
                    }
                }
            }

            // Up Next Queue Header
            div { class: "queue-header-row",
                div { class: "queue-title-group",
                    h3 { class: "queue-heading", "QUEUE" }
                    span { class: "queue-count-pill", "{queue.len()} songs" }
                }

                button {
                    id: "fair_turns",
                    class: if fair_turns { "toggle-btn active" } else { "toggle-btn" },
                    aria_pressed: "{fair_turns}",
                    title: "On: singers take turns, so one person asking for many songs does not make the others wait. Off: first come, first served.",
                    onclick: move |_| on_fair_turns.call(!fair_turns),
                    if fair_turns { "Fair turns: On" } else { "Fair turns: Off" }
                }
                button {
                    id: "song_break",
                    class: if song_break == SongBreak::Off { "toggle-btn" } else { "toggle-btn active" },
                    title: "Pause between songs: the next singer's name and a countdown under the video, time to hand over the mic. Tap to change.",
                    onclick: move |_| on_song_break.call(song_break.next()),
                    "{song_break.label()}"
                }
                if !queue.is_empty() {
                    button {
                        class: "clear-all-btn",
                        onclick: move |_| on_clear_queue.call(()),
                        "Clear Queue"
                    }
                }
            }

            // Queue List
            if queue.is_empty() {
                div { class: "empty-queue-box",
                    h4 { "Queue is empty" }
                    p { "Auto-DJ will automatically transition to anticipated songs." }
                }
            } else {
                div { class: "queue-list",
                    for (idx, item) in queue.iter().enumerate() {
                        div { key: "{item.queue_id}", class: "queue-item-card",
                            div { class: "item-rank", "#{idx + 1}" }

                            div { class: "item-info",
                                div { class: "item-code", "#{item.song.code}"
                                    if booth::is_tip_request(item) {
                                        span { class: "tip-badge", "★ TIP" }
                                    }
                                    if let Some(slot) = &item.part {
                                        span { class: "medley-badge", lang: "th", "{slot.label()}" }
                                    }
                                }
                                div { class: "item-title", lang: "th", "{item.song.title}" }
                                div { class: "item-artist", lang: "th", "{item.song.artist} • {item.song.channel}" }
                                SingerTag {
                                    queue_id: item.queue_id,
                                    name: item.singer.clone(),
                                    singers: singers.clone(),
                                    on_name: {
                                        let id = item.queue_id;
                                        move |name| on_singer.call((id, name))
                                    },
                                }
                            }


                            // Reordering and delete actions
                            div { class: "item-actions",
                                if idx > 0 {
                                    button {
                                        class: "item-order-btn",
                                        title: "Move up",
                                        onclick: move |_| on_move_up.call(idx),
                                        "▲"
                                    }
                                }
                                if idx + 1 < queue.len() {
                                    button {
                                        class: "item-order-btn",
                                        title: "Move down",
                                        onclick: move |_| on_move_down.call(idx),
                                        "▼"
                                    }
                                }
                                button {
                                    class: "item-delete-btn",
                                    title: "Remove from queue",
                                    onclick: {
                                        let qid = item.queue_id;
                                        move |_| on_remove.call(qid)
                                    },
                                    "✕"
                                }
                            }
                        }
                    }
                }
            }

            {children}

            // Auto-DJ suggestions
            div { class: "auto-dj-section",
                div { class: "auto-dj-header",
                    div { class: "auto-dj-title-group",
                        div {
                            h4 { class: "dj-heading", "AUTO-DJ SUGGESTIONS" }
                            p { class: "dj-sub", "Predictive queue based on listening history & dwell time" }
                        }
                    }
                }

                div { class: "anticipated-list",
                    for rec in anticipated.iter() {
                        div { key: "{rec.song.id}", class: "anticipated-card",
                            div { class: "antic-left",
                                div { class: "antic-score-ring",
                                    span { class: "score-val", "{(rec.predictability * 100.0) as u32}%" }
                                    span { class: "score-lbl", "match" }
                                }
                                div { class: "antic-meta",
                                    div { class: "antic-title", lang: "th", "{rec.song.title}" }
                                    div { class: "antic-artist", lang: "th", "{rec.song.artist} • {rec.song.category}" }
                                    div { class: "antic-reason", "{rec.reason}" }
                                }
                            }
                            div { class: "antic-actions",
                                button {
                                    class: "antic-btn play",
                                    onclick: {
                                        let s = rec.song.clone();
                                        move |_| on_play_song.call(s.clone())
                                    },
                                    "Play"
                                }
                                button {
                                    class: "antic-btn queue",
                                    onclick: {
                                        let s = rec.song.clone();
                                        move |_| on_queue_song.call(s.clone())
                                    },
                                    "Queue"
                                }
                            }
                        }
                    }
                }
            }

            ScoreHistory { results: score_history, leaders }
        }
    }
}

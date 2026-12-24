use dioxus::prelude::*;

use crate::types::AppSettings;

/// Settings row: which labels (YouTube channels) the songbook and search show on this device. A hidden label's
/// songs still play from a typed keypad code or the queue.
#[component]
pub fn LabelSettings(settings: Signal<AppSettings>, labels: Vec<String>) -> Element {
    let hidden = settings().hidden_channels;
    rsx! {
        div { class: "setting-row label-settings",
            div { class: "setting-desc",
                div { class: "setting-title", "Labels in the songbook" }
                div { class: "setting-sub", "Tap a label to leave its songs out of the songbook and search on this device (a typed code still plays them)." }
                div { class: "label-toggles",
                    for name in labels {
                        button {
                            key: "{name}",
                            class: if hidden.contains(&name) { "chip label-toggle" } else { "chip label-toggle active" },
                            aria_pressed: "{!hidden.contains(&name)}",
                            onclick: {
                                let name = name.clone();
                                move |_| {
                                    let mut s = settings();
                                    match s.hidden_channels.iter().position(|c| *c == name) {
                                        Some(i) => {
                                            s.hidden_channels.remove(i);
                                        }
                                        None => s.hidden_channels.push(name.clone()),
                                    }
                                    settings.set(s);
                                }
                            },
                            if hidden.contains(&name) { "✕ {name}" } else { "✓ {name}" }
                        }
                    }
                }
            }
        }
    }
}

use dioxus::prelude::*;

use crate::browser;
use crate::night::{self, NightLog, NightSummary};
use crate::score::TakeResult;

/// Who sang what tonight, as a list, a picture and a message. Made on this device; sharing it is up to the host.
#[component]
pub fn NightPanel(log: Signal<NightLog>, scores: ReadSignal<Vec<TakeResult>>, room_name: String) -> Element {
    let summary = use_memo(move || NightSummary::of(&log.read(), &scores.read()));
    // The picture and the summary it shows: gone as soon as another song is sung
    let mut picture = use_signal(|| None::<(NightSummary, String)>);
    let mut note = use_signal(|| None::<&'static str>);
    let mut confirm_clear = use_signal(|| false);
    let Some(shown) = summary() else {
        return rsx! {
            section { class: "night-panel",
                h4 { class: "dj-heading", "TONIGHT" }
                p { class: "dj-sub", "Songs sung tonight are listed here, with a picture to share at the end." }
            }
        };
    };
    let date = browser::local_date(shown.started_ms);
    let image = picture().filter(|(of, _)| *of == shown).map(|(_, url)| url);

    rsx! {
        section { class: "night-panel", aria_label: "Tonight",
            h4 { class: "dj-heading", "TONIGHT" }
            p { class: "dj-sub night-headline", "{shown.headline()}" }
            ul { class: "night-singers",
                for row in shown.singers.iter() {
                    li { key: "{row.name}", class: "night-row",
                        div { class: "night-who", lang: "th",
                            strong { "{row.name}" }
                            if row.cheers > 0 {
                                span { class: "night-cheers", title: "Cheers from phones", "👏 {row.cheers}" }
                            }
                            if let Some((score, _)) = &row.best {
                                span { class: "night-score", title: "Best tuning score", "{score}" }
                            }
                        }
                        div { class: "night-songs", lang: "th", {row.songs.join(" · ")} }
                    }
                }
            }
            if shown.unnamed > 0 {
                p { class: "dj-sub",
                    if shown.unnamed == 1 { "1 song has no singer's name." } else { "{shown.unnamed} songs have no singer's name." }
                }
            }
            div { class: "night-actions",
                button {
                    id: "night_picture",
                    class: "ctrl-btn action-btn",
                    onclick: {
                        let (shown, room, date) = (shown.clone(), room_name.clone(), date.clone());
                        move |_| {
                            let (shown, room, date) = (shown.clone(), room.clone(), date.clone());
                            async move {
                                let drawn = night::draw(&shown, &room, &date).await;
                                note.set(drawn.is_none().then_some("This browser could not draw the picture"));
                                picture.set(drawn.map(|url| (shown, url)));
                            }
                        }
                    },
                    "Make a picture"
                }
                button {
                    id: "night_copy",
                    class: "ctrl-btn action-btn",
                    title: "Copy the summary as a message for a chat",
                    onclick: {
                        let text = shown.text(&room_name, &date);
                        move |_| {
                            let text = text.clone();
                            async move {
                                note.set(Some(match browser::copy_text(&text).await {
                                    true => "Copied",
                                    false => "The browser refused to copy",
                                }));
                            }
                        }
                    },
                    "Copy as text"
                }
                button {
                    id: "night_clear",
                    class: if confirm_clear() { "ctrl-btn action-btn danger-btn" } else { "ctrl-btn action-btn" },
                    title: "Forget the songs so far, for example after a sound check. Scores stay.",
                    onclick: move |_| {
                        if confirm_clear() {
                            log.set(NightLog::default());
                            picture.set(None);
                            note.set(None);
                        }
                        confirm_clear.toggle();
                    },
                    if confirm_clear() { "Tap again to start over" } else { "Start over" }
                }
                if let Some(text) = note() {
                    span { class: "dj-sub", role: "status", "{text}" }
                }
            }
            if let Some(url) = image {
                figure { class: "night-picture",
                    img { src: "{url}", alt: "Summary of tonight's songs" }
                    figcaption {
                        a { class: "ctrl-btn action-btn primary-glow", href: "{url}", download: "karaoke-night.png", "Save picture" }
                        span { class: "dj-sub", "Made on this device, sent nowhere. On a phone, hold the picture to share it." }
                    }
                }
            }
        }
    }
}

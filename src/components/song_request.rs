use dioxus::prelude::*;

use crate::catalog::songbook_video;
use crate::library::Library;
use crate::song_request::RequestOutcome;
use crate::types::Song;
use crate::youtube::parse_video_id;

/// "Ask for this song": a YouTube link goes to the owner, who approves it on /approve (plan 006 D4). A link to a
/// song the songbook already has says where it is instead.
#[component]
pub fn SongRequest(catalog: Vec<Song>, library: Library) -> Element {
    let mut link = use_signal(String::new);
    let mut note = use_signal(String::new);
    let mut sending = use_signal(|| false);

    let mut send = move |_: ()| {
        let Some(id) = parse_video_id(&link()) else {
            note.set(RequestOutcome::BadLink.message());
            return;
        };
        if let Some(song) = songbook_video(&catalog, library, &id) {
            note.set(format!("Already in the songbook: #{} {} ({})", song.code, song.title, song.artist));
            return;
        }
        sending.set(true);
        spawn(async move {
            let body = serde_json::json!({ "url": id }).to_string();
            let outcome = match crate::browser::post_json_status("/api/song_request", &body, 15_000).await {
                Some((status, text)) => RequestOutcome::from_answer(status, &text),
                None => RequestOutcome::Failed,
            };
            if matches!(outcome, RequestOutcome::Pending { .. } | RequestOutcome::Approved { .. }) {
                link.set(String::new());
            }
            note.set(outcome.message());
            sending.set(false);
        });
    };

    rsx! {
        form { class: "song-request",
            onsubmit: move |event| {
                event.prevent_default();
                send(());
            },
            label { r#for: "song_request_link", "Ask for it: paste the YouTube link" }
            div { class: "song-request-row",
                input {
                    id: "song_request_link",
                    name: "song_request_link",
                    class: "search-input",
                    r#type: "text",
                    inputmode: "url",
                    placeholder: "https://youtu.be/…",
                    value: "{link}",
                    oninput: move |e| link.set(e.value()),
                }
                button { class: "ctrl-btn", r#type: "submit", disabled: sending(), "Send to the owner" }
            }
            if !note().is_empty() {
                p { class: "song-request-note", role: "status", "{note}" }
            }
        }
    }
}

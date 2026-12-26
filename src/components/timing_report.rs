use dioxus::prelude::*;

use crate::timing_report::{outcome_message, report_body};
use crate::types::Song;

/// "Send this timing" beside the Vocal nudges. The answer belongs to the timing that was sent: after another nudge
/// (or on the next song) the button is back.
#[component]
pub fn SendTiming(song: Song) -> Element {
    let mut answer = use_signal(|| None::<(String, &'static str)>);
    let mut sending = use_signal(|| false);
    let Some(body) = report_body(&song) else { return rsx! {} };

    rsx! {
        if let Some((_, note)) = answer().filter(|(sent, _)| *sent == body) {
            span { class: "vocal-nudge-label", role: "status", "{note}" }
        } else {
            button {
                class: "ctrl-btn practice-btn",
                title: "Lined up now? Send this timing to the owner, so every screen gets it",
                disabled: sending(),
                onclick: move |_| {
                    let body = body.clone();
                    sending.set(true);
                    spawn(async move {
                        let status = crate::browser::post_json_status("/api/timing_report", &body, 15_000).await;
                        let said = outcome_message(status.map(|(status, _)| status));
                        answer.set(Some((body, said)));
                        sending.set(false);
                    });
                },
                "Send this timing"
            }
        }
    }
}

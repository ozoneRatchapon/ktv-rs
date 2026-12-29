use dioxus::prelude::*;

use crate::timing_report::outcome_message;
use crate::types::Song;
use crate::video_report::{can_report, report_body, Reason};

/// "Report video": pick what is wrong and it goes to the owner's /approve list. What was opened or answered belongs
/// to one song: on the next one the button is back.
#[component]
pub fn ReportVideo(song: Song) -> Element {
    let mut open_for = use_signal(|| None::<String>);
    let mut answer = use_signal(|| None::<(String, &'static str)>);
    let mut sending = use_signal(|| false);
    if !can_report(&song) {
        return rsx! {};
    }
    let id = song.id.clone();

    if let Some((_, note)) = answer().filter(|(sent, _)| *sent == id) {
        return rsx! { span { class: "vocal-nudge-label report-video", role: "status", "{note}" } };
    }
    if open_for().as_ref() != Some(&id) {
        return rsx! {
            button {
                class: "ctrl-btn practice-btn report-video",
                title: "Copyright problem, does not play, or the wrong song? Tell the owner",
                onclick: move |_| open_for.set(Some(id.clone())),
                "Report video"
            }
        };
    }
    rsx! {
        div { class: "vocal-nudge report-video", role: "group", aria_label: "What is wrong with this video?",
            for reason in Reason::ALL {
                button {
                    key: "{reason.key()}",
                    class: "ctrl-btn practice-btn",
                    disabled: sending(),
                    onclick: {
                        let (id, body) = (id.clone(), report_body(&song, reason));
                        move |_| {
                            let (id, body) = (id.clone(), body.clone());
                            sending.set(true);
                            spawn(async move {
                                let status = crate::browser::post_json_status("/api/video_report", &body, 15_000).await;
                                answer.set(Some((id, outcome_message(status.map(|(status, _)| status)))));
                                sending.set(false);
                                open_for.set(None);
                            });
                        }
                    },
                    "{reason.label()}"
                }
            }
            button { class: "ctrl-btn practice-btn", onclick: move |_| open_for.set(None), "Cancel" }
        }
    }
}

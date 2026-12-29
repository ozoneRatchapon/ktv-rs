use dioxus::prelude::*;

use crate::library::is_mv_only;
use crate::timing_report::outcome_message;
use crate::types::Song;
use crate::video_report::{can_report, report_body, Reason};

/// One tap that sends `reason` about `song` to the owner, then says what became of it.
#[component]
fn SendReason(song: Song, reason: Reason, on_answer: EventHandler<&'static str>) -> Element {
    let mut sending = use_signal(|| false);
    let body = report_body(&song, reason);
    rsx! {
        button {
            class: "ctrl-btn practice-btn",
            disabled: sending(),
            onclick: move |_| {
                let body = body.clone();
                sending.set(true);
                spawn(async move {
                    let status = crate::browser::post_json_status("/api/video_report", &body, 15_000).await;
                    sending.set(false);
                    on_answer.call(outcome_message(status.map(|(status, _)| status)));
                });
            },
            "{reason.label()}"
        }
    }
}

/// "Report video": pick what is wrong and it goes to the owner's /approve list; on a song with only its MV also "Ask
/// for karaoke". What was opened or answered belongs to one song: on the next one the buttons are back.
#[component]
pub fn ReportVideo(song: Song) -> Element {
    let mut open_for = use_signal(|| None::<String>);
    let mut reported = use_signal(|| None::<(String, &'static str)>);
    let mut asked = use_signal(|| None::<(String, &'static str)>);
    if !can_report(&song) {
        return rsx! {};
    }
    let id = song.id.clone();
    let answer_for = |answer: Signal<Option<(String, &'static str)>>| answer().filter(|(sent, _)| *sent == id).map(|(_, note)| note);
    let on_reported = {
        let id = id.clone();
        move |note| {
            reported.set(Some((id.clone(), note)));
            open_for.set(None);
        }
    };
    let on_asked = {
        let id = id.clone();
        move |note| asked.set(Some((id.clone(), note)))
    };

    rsx! {
        if is_mv_only(&song.channel) {
            div { class: "vocal-nudge want-karaoke",
                if let Some(note) = answer_for(asked) {
                    span { class: "vocal-nudge-label", role: "status", "{note}" }
                } else {
                    span { class: "vocal-nudge-label", "Original MV, no karaoke yet" }
                    SendReason { song: song.clone(), reason: Reason::Karaoke, on_answer: on_asked }
                }
            }
        }
        if let Some(note) = answer_for(reported) {
            span { class: "vocal-nudge-label report-video", role: "status", "{note}" }
        } else if open_for().as_ref() == Some(&id) {
            div { class: "vocal-nudge report-video", role: "group", aria_label: "What is wrong with this video?",
                for reason in Reason::PROBLEMS {
                    SendReason { key: "{reason.key()}", song: song.clone(), reason, on_answer: on_reported.clone() }
                }
                button { class: "ctrl-btn practice-btn", onclick: move |_| open_for.set(None), "Cancel" }
            }
        } else {
            button {
                class: "ctrl-btn practice-btn report-video",
                title: "Copyright problem, does not play, or the wrong song? Tell the owner",
                onclick: move |_| open_for.set(Some(id.clone())),
                "Report video"
            }
        }
    }
}

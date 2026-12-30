use dioxus::prelude::*;

use crate::browser;
use crate::catalog::CUSTOM_ID_PREFIX;
use crate::chords::SheetBook;
use crate::sync;
use crate::types::Song;

/// How often an open chord sheet in another window of this browser hears where the song is.
const STAGE_TICK_MS: i32 = 500;

/// Link to the song's chord sheet on the stage page (/chords), which follows this player when it is open on the same
/// device (a `BroadcastChannel`: nothing leaves the browser).
#[component]
pub fn ChordSheetLink(song: Song) -> Element {
    let sheets = try_use_context::<Signal<SheetBook>>();
    // Songs added on this device have no code the page knows
    let on_stage = (!song.id.starts_with(CUSTOM_ID_PREFIX)).then(|| song.code.clone());
    let mut code = use_signal(|| on_stage.clone());
    use_effect(use_reactive!(|on_stage| code.set(on_stage)));
    use_future(move || async move {
        loop {
            browser::sleep_ms(STAGE_TICK_MS).await;
            if let (Some(code), Some(secs)) = (&*code.peek(), sync::karaoke_time()) {
                browser::tell_stage(&serde_json::json!({ "code": code, "secs": secs }).to_string());
            }
        }
    });

    let Some(code) = code() else { return rsx! {} };
    let written = sheets.is_some_and(|s| s.read().has(&code));
    rsx! {
        a {
            class: "ctrl-btn practice-sheet",
            href: "/chords#{code}",
            target: "_blank",
            title: "This song's key, tempo and chords by section, big enough for the stage; it follows this player",
            if written { "Chord sheet ↗" } else { "Write chord sheet ↗" }
        }
    }
}

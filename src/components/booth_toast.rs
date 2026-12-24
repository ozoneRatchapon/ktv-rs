use dioxus::prelude::*;

use crate::browser;

/// How long a booth notice stays up: time to read one line, then out of the way of the video and the search box.
pub const BOOTH_TOAST_MS: i32 = 6_000;

/// One-line booth notice (Auto-DJ pick, phone request, queued code) under the header. Closes itself after
/// [`BOOTH_TOAST_MS`] or on ✕. Key it by the text so a new notice restarts the timer.
#[component]
pub fn BoothToast(text: String, on_close: EventHandler<()>) -> Element {
    use_future(move || async move {
        browser::sleep_ms(BOOTH_TOAST_MS).await;
        on_close.call(());
    });
    rsx! {
        div { class: "auto-dj-toast", role: "status",
            span { class: "toast-icon", "✨" }
            span { "{text}" }
            button { class: "toast-close-btn", aria_label: "Close", onclick: move |_| on_close.call(()), "✕" }
        }
    }
}

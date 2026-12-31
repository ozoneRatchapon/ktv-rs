use dioxus::prelude::*;

use crate::score::{clean_name, MAX_NAME_CHARS};

/// Who sings an entry, on the booth: tap to type a name, or pick one used tonight.
#[component]
pub fn SingerTag(queue_id: u64, name: Option<String>, singers: Vec<String>, on_name: EventHandler<Option<String>>) -> Element {
    let mut open = use_signal(|| false);
    let mut typed = use_signal(String::new);
    let mut choose = move |name: Option<String>| {
        open.set(false);
        on_name.call(name);
    };
    if !open() {
        let start = name.clone().unwrap_or_default();
        return rsx! {
            button {
                class: if name.is_some() { "singer-tag named" } else { "singer-tag" },
                title: "Who sings this?",
                onclick: move |_| {
                    typed.set(start.clone());
                    open.set(true);
                },
                if let Some(name) = &name {
                    span { lang: "th", "🎤 {name}" }
                } else {
                    "＋ Singer"
                }
            }
        };
    }
    rsx! {
        div { class: "singer-edit",
            input {
                id: "queue_singer_{queue_id}",
                name: "queue_singer_{queue_id}",
                class: "chord-input",
                aria_label: "Who sings this?",
                placeholder: "Name",
                maxlength: "{MAX_NAME_CHARS}",
                autocomplete: "off",
                value: "{typed}",
                oninput: move |e| typed.set(e.value()),
                onkeydown: move |e| match e.key() {
                    Key::Enter => choose(clean_name(&typed.peek())),
                    Key::Escape => open.set(false),
                    _ => {}
                },
                onmounted: move |e| async move {
                    let _ = e.set_focus(true).await;
                },
            }
            button { class: "ctrl-btn practice-btn", onclick: move |_| choose(clean_name(&typed.peek())), "Save" }
            for name in singers {
                button {
                    key: "{name}",
                    class: "ctrl-btn practice-btn",
                    lang: "th",
                    onclick: move |_| choose(Some(name.clone())),
                    "{name}"
                }
            }
        }
    }
}

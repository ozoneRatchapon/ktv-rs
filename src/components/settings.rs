use dioxus::prelude::*;

use crate::storage;
use crate::browser;
use crate::tip;
use crate::mc::McVoice;
use crate::types::AppSettings;
use super::label_settings::LabelSettings;

#[component]
pub fn Settings(
    settings: Signal<AppSettings>,
    /// Every label in the songbook, for the show / hide row.
    labels: Vec<String>,
) -> Element {
    let current_settings = settings();
    // Two taps: a stray tap must not wipe favourites and scores
    let mut confirm_clear = use_signal(|| false);
    let wallet_status = match tip::parse_wallet(&current_settings.tip.wallet) {
        Ok(_) => "Tip QR shows under the player. Your address and every tip memo are public on-chain.",
        Err(err) => err.message(),
    };
    let rpc_status = match (tip::parse_rpc_url(&current_settings.tip.rpc_url), current_settings.tip.rpc_endpoint()) {
        (Err(err), _) => err.message(),
        (Ok(_), Some(_)) => "Tips are confirmed on-chain and shown under the QR",
        (Ok(_), None) => "Mainnet needs a Helius RPC URL to confirm tips (the public one blocks browsers)",
    };

    rsx! {
        div { class: "settings-container",
            div { class: "settings-card",
                div { class: "settings-header",
                    div {
                        h3 { "System Settings" }
                        p { "Player configuration and intro skip preferences" }
                    }
                }

                // Auto-skip intro toggle
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Auto Skip Platform Intro" }
                        div { class: "setting-sub", "Automatically skip channel bumper intro on playback start" }
                    }
                    button {
                        class: if current_settings.auto_skip_intro { "toggle-btn active" } else { "toggle-btn" },
                        onclick: move |_| {
                            let mut s = settings();
                            s.auto_skip_intro = !s.auto_skip_intro;
                            settings.set(s);
                        },
                        if current_settings.auto_skip_intro { "ON" } else { "OFF" }
                    }
                }

                // Default Intro Skip Offset
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Default Skip Duration" }
                        div { class: "setting-sub", "Standard channel intro offset duration in seconds (13s for GMM)" }
                    }
                    div { class: "setting-input-group",
                        input {
                            id: "default_intro_skip",
                            name: "default_intro_skip",
                            aria_label: "Default skip duration in seconds",
                            class: "number-input",
                            r#type: "number",
                            min: "0",
                            max: "40",
                            value: "{current_settings.default_intro_skip_secs}",
                            oninput: move |evt| {
                                if let Ok(val) = evt.value().parse::<u32>() {
                                    let mut s = settings();
                                    s.default_intro_skip_secs = val;
                                    settings.set(s);
                                }
                            }
                        }
                        span { class: "input-unit", "sec" }
                    }
                }

                // Guide timing tools
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Guide Timing Tools" }
                        div { class: "setting-sub", "Line up an original-vocal MV with the karaoke video by ear (saved on this device); also shows the Queue tab's End Song test button" }
                    }
                    button {
                        class: if current_settings.show_timing_tools { "toggle-btn active" } else { "toggle-btn" },
                        onclick: move |_| {
                            let mut s = settings();
                            s.show_timing_tools = !s.show_timing_tools;
                            settings.set(s);
                        },
                        if current_settings.show_timing_tools { "ON" } else { "OFF" }
                    }
                }

                // Stem mixer (plan 005): its own page, talking to the `stems serve` helper on this computer
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Stem Mixer" }
                        div { class: "setting-sub", "Split a song file you own into lead vocal, backing vocals, drums, bass and the rest on this computer, then mute, solo, slow down and loop each one for practice" }
                    }
                    a { class: "toggle-btn stem-mixer-link", href: "/stems.html", target: "_blank", "Open" }
                }

                LabelSettings { settings, labels }

                // Duet: two mics on one stereo receiver, scored on their own
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Duet (two mics)" }
                        div { class: "setting-sub", "For a two-mic wireless receiver plugged in as one stereo device: left mic = singer 1, right = singer 2, each with its own pitch, lane and scores. Echo cancellation is off in duet mode (browsers merge it to one channel), so keep speakers away from the mics. Turn the mic on again after changing this." }
                    }
                    button {
                        id: "duet_toggle",
                        class: if current_settings.duet { "toggle-btn active" } else { "toggle-btn" },
                        aria_pressed: "{current_settings.duet}",
                        onclick: move |_| {
                            let mut s = settings();
                            s.duet = !s.duet;
                            settings.set(s);
                        },
                        if current_settings.duet { "ON" } else { "OFF" }
                    }
                }

                // Thai QR tip in baht: PromptPay QR under the player (same payload code as the /tip backdrop)
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Tip PromptPay (Thai QR)" }
                        div { class: "setting-sub", "{tip::promptpay_status(&current_settings.tip.promptpay)}" }
                    }
                    input {
                        id: "tip_promptpay",
                        name: "tip_promptpay",
                        aria_label: "PromptPay number for tips in baht",
                        class: "text-input",
                        r#type: "text",
                        inputmode: "numeric",
                        autocomplete: "off",
                        placeholder: "081-234-5678",
                        value: "{current_settings.tip.promptpay}",
                        oninput: move |evt| {
                            let mut s = settings();
                            s.tip.promptpay = evt.value().trim().to_string();
                            settings.set(s);
                        }
                    }
                }

                // Tip wallet (plan 003): Solana Pay QR under the player
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Tip Wallet (Solana)" }
                        div { class: "setting-sub", "{wallet_status}" }
                    }
                    input {
                        id: "tip_wallet",
                        name: "tip_wallet",
                        aria_label: "Solana wallet address for tips",
                        class: "text-input",
                        r#type: "text",
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "Solana address",
                        value: "{current_settings.tip.wallet}",
                        oninput: move |evt| {
                            let mut s = settings();
                            s.tip.wallet = evt.value().trim().to_string();
                            settings.set(s);
                        }
                    }
                }

                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Tip Network" }
                        div { class: "setting-sub", "Devnet for demos; switch to Mainnet only to take real USDC" }
                    }
                    button {
                        class: if current_settings.tip.cluster == tip::SolanaCluster::Mainnet { "toggle-btn active" } else { "toggle-btn" },
                        onclick: move |_| {
                            let mut s = settings();
                            s.tip.cluster = s.tip.cluster.toggled();
                            settings.set(s);
                        },
                        "{current_settings.tip.cluster.label()}"
                    }
                }

                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Tip RPC (optional)" }
                        div { class: "setting-sub", "{rpc_status}" }
                    }
                    input {
                        id: "tip_rpc",
                        name: "tip_rpc",
                        aria_label: "Solana RPC URL for tip checks",
                        class: "text-input",
                        r#type: "url",
                        autocomplete: "off",
                        spellcheck: "false",
                        placeholder: "https://mainnet.helius-rpc.com/?api-key=…",
                        value: "{current_settings.tip.rpc_url}",
                        oninput: move |evt| {
                            let mut s = settings();
                            s.tip.rpc_url = evt.value().trim().to_string();
                            settings.set(s);
                        }
                    }
                }

                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "MC Voice" }
                        div { class: "setting-sub", "Announces each song as it starts and the tuning score when it ends, with a voice on this device only (nothing is sent anywhere; silent if the device has no Thai / English voice)" }
                    }
                    button {
                        id: "mc_voice",
                        class: if current_settings.mc_voice == McVoice::Off { "toggle-btn" } else { "toggle-btn active" },
                        onclick: move |_| {
                            let mut s = settings();
                            s.mc_voice = s.mc_voice.next();
                            match s.mc_voice {
                                McVoice::Off => browser::stop_speaking(),
                                _ => browser::load_voices(),
                            }
                            settings.set(s);
                        },
                        "{current_settings.mc_voice.label()}"
                    }
                }

                // Room Name
                div { class: "setting-row",
                    div { class: "setting-desc",
                        div { class: "setting-title", "Room Name" }
                        div { class: "setting-sub", "Display identifier for this KTV room" }
                    }
                    input {
                        id: "room_name",
                        name: "room_name",
                        aria_label: "Room name",
                        class: "text-input",
                        r#type: "text",
                        value: "{current_settings.room_name}",
                        oninput: move |evt| {
                            let mut s = settings();
                            s.room_name = evt.value();
                            settings.set(s);
                        }
                    }
                }
            }

            // Developer Portfolio & Legal Transparency Notice
            div { class: "settings-card legal-transparency-card",
                div { class: "settings-header",
                    div {
                        h3 { "About, Terms & Privacy" }
                        p { "What this app is, what it does not license, and what it stores" }
                    }
                }

                div { class: "legal-info-content",
                    div { class: "legal-metric-row",
                        div { class: "metric-item",
                            span { class: "metric-num", "100%" }
                            span { class: "metric-desc", "Client-Side Rust WASM" }
                        }
                        div { class: "metric-item",
                            span { class: "metric-num", "0" }
                            span { class: "metric-desc", "First-Party Cookies / Trackers" }
                        }
                        div { class: "metric-item",
                            span { class: "metric-num", "nocookie" }
                            span { class: "metric-desc", "YouTube Privacy-Enhanced Embeds" }
                        }
                    }

                    div { class: "legal-text-block",
                        p {
                            strong { "No music licence: " }
                            "KTV-RS finds karaoke videos on YouTube and plays them in YouTube's own player. It hosts no audio or video, and it gives you no right to perform or play the songs in public. YouTube's terms allow personal, non-commercial viewing; a bar, a restaurant, a paid gig or a public event needs permission from the rights holders, and from YouTube for its videos. Songs, recordings and trademarks belong to their owners."
                        }
                        p { lang: "th",
                            "แอปนี้ไม่ได้ให้สิทธิ์เปิดหรือร้องเพลงต่อสาธารณะ ร้าน งานจ้าง หรืองานสาธารณะ ต้องขออนุญาตเจ้าของลิขสิทธิ์เอง และการใช้วิดีโอ YouTube ต้องเป็นไปตามข้อกำหนดของ YouTube"
                        }
                        p {
                            a { href: "/terms.html", target: "_blank", class: "repo-link", "Terms of use · ข้อกำหนดการใช้งาน" }
                            ". A video that should not be here? Play it and tap Report video."
                        }
                        p {
                            strong { "Source code (AGPL-3.0): " }
                            a {
                                href: "https://github.com/ozoneRatchapon/ktv-rs",
                                target: "_blank",
                                rel: "noopener noreferrer",
                                class: "repo-link",
                                "github.com/ozoneRatchapon/ktv-rs"
                            }
                        }
                        p {
                            strong { "Privacy: " }
                            "Settings, queue, favourites, scores and guide timings stay in this browser; mic audio never leaves it. "
                            a { href: "/privacy.html", target: "_blank", class: "repo-link", "Read the privacy note" }
                        }
                        div { class: "clear-data-row",
                            button {
                                class: if confirm_clear() { "ctrl-btn danger-btn" } else { "ctrl-btn" },
                                onclick: move |_| {
                                    if confirm_clear() {
                                        storage::clear_all();
                                        storage::reload_page();
                                    } else {
                                        confirm_clear.set(true);
                                    }
                                },
                                if confirm_clear() { "Tap again to clear everything" } else { "Clear my data on this device" }
                            }
                            if confirm_clear() {
                                button { class: "ctrl-btn", onclick: move |_| confirm_clear.set(false), "Cancel" }
                            }
                        }
                    }
                }
            }
        }
    }
}

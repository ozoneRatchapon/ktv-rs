use dioxus::prelude::*;

use super::tip_qr::QrSvg;
use crate::tip;

/// Thai QR tip in baht under the player (Settings → PromptPay number): any Thai bank app scans it and the guest
/// types the amount. Drawn outside the video (YouTube: nothing in front of the player). Nothing when the number is
/// empty or not a PromptPay number.
#[component]
pub fn PromptPayQr(number: String) -> Element {
    let qr = use_memo(use_reactive((&number,), |(number,)| {
        tip::promptpay_payload(&number).ok().and_then(|payload| tip::qr_path(&payload))
    }));
    let Some(qr) = qr() else {
        return rsx! {};
    };
    rsx! {
        div { class: "promptpay-strip", aria_label: "Tip in baht with PromptPay",
            div { class: "promptpay-text",
                span { class: "tip-title", "ให้ทิป · Tip" }
                span { class: "tip-sub", "สแกนด้วยแอปธนาคาร · Scan with any Thai bank app" }
                span { class: "promptpay-brand", "PromptPay · พร้อมเพย์" }
            }
            QrSvg { qr, class: "promptpay-qr", label: "PromptPay QR code: tip in baht" }
        }
    }
}

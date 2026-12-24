//! Thai QR tips in baht: the PromptPay payload from `ktv_tipqr` (the same code as the /tip band backdrop), for a
//! QR under the player that any Thai bank app can scan.

use ktv_tipqr::{parse_recipient, payload, RecipientError};

/// The text a bank app reads from the booth's PromptPay QR, or why the typed number cannot make one.
pub fn promptpay_payload(number: &str) -> Result<String, RecipientError> {
    parse_recipient(number).map(|recipient| payload(&recipient))
}

/// What Settings says under the PromptPay number.
pub fn promptpay_status(number: &str) -> &'static str {
    match parse_recipient(number) {
        Ok(_) => "A PromptPay QR shows under the player: guests scan it with any Thai bank app and type the amount. Scan it once yourself to check the name.",
        Err(RecipientError::Empty) => "Mobile number, national ID or e-wallet ID linked to PromptPay; empty turns it off",
        Err(RecipientError::NotDigits) => "Use only digits, spaces and dashes",
        Err(RecipientError::Length) => "Use a mobile number (10 digits), a national ID (13 digits) or an e-wallet ID (15 digits)",
    }
}

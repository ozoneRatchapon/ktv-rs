use app::storage::decode;
use app::tip::{promptpay_payload, promptpay_status, qr_path};
use app::types::AppSettings;

#[test]
fn booth_payload_matches_the_backdrop() {
    // The same text the /tip backdrop's QR carries (tipqr/tests/promptpay_test.rs)
    assert_eq!(
        promptpay_payload("080-123-4567").unwrap(),
        "00020101021129370016A000000677010111011300668012345675802TH530376463046197"
    );
    assert!(promptpay_payload("").is_err());
    assert!(promptpay_payload("12345").is_err());
    assert!(qr_path(&promptpay_payload("0801234567").unwrap()).is_some());
}

#[test]
fn settings_say_why_a_number_is_refused() {
    assert!(promptpay_status("0801234567").starts_with("A PromptPay QR shows"));
    assert!(promptpay_status("").contains("empty turns it off"));
    assert!(promptpay_status("08x").contains("digits"));
    assert!(promptpay_status("0801").contains("10 digits"));
}

#[test]
fn old_saved_settings_have_no_promptpay() {
    let saved = r#"{"default_intro_skip_secs":18,"auto_skip_intro":true,"volume":85,"room_name":"A","sound_fx_enabled":true,"tip":{"wallet":"","rpc_url":""}}"#;
    let settings: AppSettings = decode(Some(saved)).expect("old settings still load");
    assert_eq!(settings.tip.promptpay, "");
}

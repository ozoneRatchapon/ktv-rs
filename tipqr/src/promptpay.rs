//! PromptPay QR payload (Thai QR Code, EMVCo merchant-presented): a static code with no amount, so the payer types
//! what they want to give.

use crate::types::{Recipient, RecipientError};

/// PromptPay's application ID in the merchant account field.
const PROMPTPAY_AID: &str = "A000000677010111";
/// Thai baht, ISO 4217.
const THB: &str = "764";

/// The typed number as a [`Recipient`]: spaces, dashes and a leading `+` are ignored.
pub fn parse_recipient(input: &str) -> Result<Recipient, RecipientError> {
    let trimmed = input.trim();
    let trimmed = trimmed.strip_prefix('+').unwrap_or(trimmed);
    let digits: String = trimmed
        .chars()
        .filter(|c| !matches!(c, ' ' | '-'))
        .collect();
    if digits.is_empty() {
        return Err(RecipientError::Empty);
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RecipientError::NotDigits);
    }
    // `get`, never `[..2]`: Settings parses every keystroke, and slicing a 1-digit "0" panicked the whole app
    match (digits.len(), digits.get(..1), digits.get(..2)) {
        (10, Some("0"), _) => Ok(Recipient::Phone(format!("0066{}", &digits[1..]))),
        (11, _, Some("66")) => Ok(Recipient::Phone(format!("0066{}", &digits[2..]))),
        (13, _, _) => Ok(Recipient::NationalId(digits)),
        (15, _, _) => Ok(Recipient::EWallet(digits)),
        _ => Err(RecipientError::Length),
    }
}

/// One EMVCo field: id, two-digit length, value.
fn field(id: &str, value: &str) -> String {
    format!("{id}{:02}{value}", value.len())
}

/// CRC-16/CCITT-FALSE (polynomial 0x1021, start 0xFFFF), the checksum Thai QR ends with.
pub fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF_u16, |crc, &byte| {
        (0..8).fold(crc ^ (u16::from(byte) << 8), |crc, _| match crc & 0x8000 {
            0 => crc << 1,
            _ => (crc << 1) ^ 0x1021,
        })
    })
}

/// The text a bank app reads from the QR.
pub fn payload(recipient: &Recipient) -> String {
    payload_with_amount(recipient, None)
}

/// [`payload`] with the amount filled in (satang), so the payer's bank app shows it and they only confirm:
/// "12" (a code for one payment) and field 54 `"100.37"`. `None` or 0: the static code, the payer types the amount.
pub fn payload_with_amount(recipient: &Recipient, satang: Option<u32>) -> String {
    let account = field("00", PROMPTPAY_AID) + &field(recipient.tag(), recipient.value());
    let amount = satang
        .filter(|&s| s > 0)
        .map(|s| format!("{}.{:02}", s / 100, s % 100));
    let body = [
        field("00", "01"),
        // 11: static, the same code for every payer; 12: one payment of a set amount
        field("01", if amount.is_some() { "12" } else { "11" }),
        field("29", &account),
        field("58", "TH"),
        field("53", THB),
        amount.map(|a| field("54", &a)).unwrap_or_default(),
    ]
    .concat()
        + "6304";
    let crc = crc16(body.as_bytes());
    format!("{body}{crc:04X}")
}

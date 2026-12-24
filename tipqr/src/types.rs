/// Who a PromptPay QR pays: the number as it goes into the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recipient {
    /// `0066` and the 9 digits after a Thai mobile number's leading 0 (13 characters).
    Phone(String),
    /// Thai national ID or tax ID (13 digits).
    NationalId(String),
    /// E-wallet ID (15 digits).
    EWallet(String),
}

impl Recipient {
    /// The sub-tag inside PromptPay's merchant account field (tag 29).
    pub fn tag(&self) -> &'static str {
        match self {
            Recipient::Phone(_) => "01",
            Recipient::NationalId(_) => "02",
            Recipient::EWallet(_) => "03",
        }
    }

    pub fn value(&self) -> &str {
        match self {
            Recipient::Phone(v) | Recipient::NationalId(v) | Recipient::EWallet(v) => v,
        }
    }
}

/// Why a typed PromptPay number was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipientError {
    Empty,
    /// Something other than digits, spaces, dashes or a leading `+`.
    NotDigits,
    /// Not a mobile number (10 digits from 0, or 66 and 9), a 13-digit ID or a 15-digit e-wallet.
    Length,
}

impl RecipientError {
    /// The number the page gets from [`crate::wasm::promptpay_check`] (0 means valid).
    pub fn code(self) -> u32 {
        match self {
            RecipientError::Empty => 1,
            RecipientError::NotDigits => 2,
            RecipientError::Length => 3,
        }
    }
}

/// A QR code ready to draw: `size` is the `viewBox` side (modules plus both quiet zones), `d` the dark modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrPath {
    pub size: usize,
    pub d: String,
}

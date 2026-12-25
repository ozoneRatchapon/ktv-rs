//! A singer's song request from the booth's "Not in the songbook?" box (plan 006 D4): the link goes to
//! `POST /api/song_request` (worker/requests.js) and waits for the owner on /approve. Pure: what the answer means.

use serde::Deserialize;

/// What became of a sent link, as the booth says it.
#[derive(Debug, Clone, PartialEq)]
pub enum RequestOutcome {
    /// Waiting for the owner.
    Pending { title: String },
    /// The owner already approved it (it is in the songbook after a reload).
    Approved { title: String },
    /// The uploader does not allow playing it on other sites, or it is private / gone.
    NotEmbeddable,
    /// Not a YouTube link.
    BadLink,
    /// The owner's list is full for now.
    Full,
    /// Network or server trouble: try again.
    Failed,
}

#[derive(Deserialize)]
struct Answer {
    state: Option<String>,
    title: Option<String>,
}

impl RequestOutcome {
    /// The Worker's answer (`status`, JSON `body`).
    pub fn from_answer(status: u16, body: &str) -> Self {
        match status {
            200 => {
                let answer: Option<Answer> = serde_json::from_str(body).ok();
                let title = answer.as_ref().and_then(|a| a.title.clone()).unwrap_or_default();
                match answer.and_then(|a| a.state).as_deref() {
                    Some("pending") => Self::Pending { title },
                    Some("approved") => Self::Approved { title },
                    _ => Self::Failed,
                }
            }
            400 => Self::BadLink,
            422 => Self::NotEmbeddable,
            429 => Self::Full,
            _ => Self::Failed,
        }
    }

    /// The line shown under the box.
    pub fn message(&self) -> String {
        match self {
            Self::Pending { title } => format!("✓ Sent: “{title}”. It joins the songbook when the owner approves it."),
            Self::Approved { title } => format!("✓ “{title}” is approved already: reload the page to find it."),
            Self::NotEmbeddable => "This video cannot be played here (the uploader turned off playing on other sites). Try another upload of the song.".to_string(),
            Self::BadLink => "That is not a YouTube video link.".to_string(),
            Self::Full => "The owner's request list is full right now. Try again later.".to_string(),
            Self::Failed => "Could not send it. Check the connection and try again.".to_string(),
        }
    }
}

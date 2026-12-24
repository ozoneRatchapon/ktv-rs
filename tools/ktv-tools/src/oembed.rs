use crate::types::LinkStatus;
use std::time::Duration;

const RETRIES: u32 = 3;
const TIMEOUT: Duration = Duration::from_secs(15);

fn agent(user_agent: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .user_agent(user_agent)
        .build()
        .into()
}

/// YouTube oEmbed URL for a video. Ids are `[A-Za-z0-9_-]`, so only the watch URL itself needs escaping.
pub fn oembed_url(video_id: &str) -> String {
    format!("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{video_id}")
}

/// Whether a video is still public and embeddable (no API key). 5xx and 429 are retried with backoff.
pub fn status(video_id: &str) -> LinkStatus {
    let agent = agent("ktv-rs-link-check");
    let url = oembed_url(video_id);
    for attempt in 0..RETRIES {
        if let Ok(response) = agent.get(&url).call() {
            let code = response.status().as_u16();
            if code < 500 && code != 429 {
                return LinkStatus::from_http(code);
            }
        }
        if attempt + 1 < RETRIES {
            std::thread::sleep(Duration::from_secs(1 << attempt));
        }
    }
    LinkStatus::Unreachable
}

/// The video's title from oEmbed.
pub fn video_title(video_id: &str) -> Result<String, String> {
    let mut response = agent("ktv-rs-title-aliases")
        .get(&oembed_url(video_id))
        .call()
        .map_err(|e| format!("{video_id}: {e}"))?;
    match response.status().as_u16() {
        200 => {}
        code => return Err(format!("{video_id}: oEmbed answered {code}")),
    }
    let body: serde_json::Value = response
        .body_mut()
        .read_json()
        .map_err(|e| format!("{video_id}: {e}"))?;
    body["title"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{video_id}: no title in oEmbed"))
}

"""YouTube oEmbed status of one video, shared by tools/harvest_library.py and tools/match_mv.py.

200 = public + embeddable, 401 = embedding disabled, 400/403/404 = removed or private, None = network trouble.
The full link-rot check lives in tools/ktv-tools (Rust): cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin link_check
Stdlib only.
"""
import time
import urllib.error
import urllib.parse
import urllib.request

OEMBED = "https://www.youtube.com/oembed?format=json&url="
RETRIES = 3


def status(video_id):
    url = OEMBED + urllib.parse.quote(f"https://www.youtube.com/watch?v={video_id}", safe="")
    for attempt in range(RETRIES):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "ktv-rs-link-check"}),
                                        timeout=15) as resp:
                return resp.status
        except urllib.error.HTTPError as e:
            if e.code < 500 and e.code != 429:
                return e.code
        except (urllib.error.URLError, TimeoutError):
            pass
        time.sleep(2 ** attempt)
    return None  # network trouble, not link rot

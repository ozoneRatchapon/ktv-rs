use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ndarray::Array4;
use stems::audio::write_wav;
use stems::mdx::SpecModel;
use stems::serve::{admit, route, serve, work, Jobs, Route, TwoStage, KEEP, ORIGINS};
use stems::types::{Error, MdxSpec, Primary, Stem, SAMPLE_RATE};
use tiny_http::Method;

const SMALL: MdxSpec = MdxSpec {
    file: "test.onnx",
    n_fft: 512,
    hop: 128,
    dim_f: 257,
    dim_t: 16,
    compensate: 1.0,
    primary: Primary::Vocals,
    blake3: "",
};
const SITE: &str = ORIGINS[0];

struct Gain(f32);

impl SpecModel for Gain {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        Ok(spec.mapv(|v| v * self.0))
    }
}

#[test]
fn test_routes() {
    assert_eq!(route(&Method::Get, "/health"), Route::Health);
    assert_eq!(route(&Method::Post, "/jobs"), Route::Upload);
    assert_eq!(route(&Method::Get, "/jobs/7?t=1"), Route::Status(7));
    assert_eq!(
        route(&Method::Get, "/jobs/7/backing.wav"),
        Route::File(7, Stem::Backing)
    );
    assert_eq!(route(&Method::Get, "/jobs/7/../secret"), Route::NotFound);
    assert_eq!(
        route(&Method::Get, "/jobs/7/upload"),
        Route::NotFound,
        "only stem files"
    );
    assert_eq!(route(&Method::Get, "/jobs/x"), Route::NotFound);
    assert_eq!(route(&Method::Delete, "/jobs/7"), Route::NotFound);
    assert_eq!(route(&Method::Options, "/jobs"), Route::Preflight);
}

#[test]
fn test_only_the_site_on_the_loopback_name_gets_in() {
    let origins: Vec<String> = ORIGINS.map(String::from).to_vec();
    let host = Some("127.0.0.1:7878");
    assert_eq!(
        admit(Some(SITE), host, 7878, &origins),
        Ok(Some(SITE.to_string()))
    );
    assert_eq!(
        admit(None, Some("localhost:7878"), 7878, &origins),
        Ok(None),
        "curl"
    );
    assert_eq!(
        admit(Some("https://evil.example"), host, 7878, &origins),
        Err(403)
    );
    // DNS rebinding: another site's name pointed at 127.0.0.1 is same-origin for the browser, but not our host
    assert_eq!(
        admit(None, Some("evil.example:7878"), 7878, &origins),
        Err(421)
    );
    assert_eq!(
        admit(Some(SITE), Some("127.0.0.1:9999"), 7878, &origins),
        Err(421)
    );
    assert_eq!(admit(Some(SITE), None, 7878, &origins), Err(421));
}

/// One request over a fresh connection: `(status, headers, body)`.
fn call(
    port: u16,
    method: &str,
    path: &str,
    origin: Option<&str>,
    body: &[u8],
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let origin = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let headers = String::from_utf8_lossy(&raw[..split]).to_string();
    let status = headers[9..12].parse().unwrap();
    (status, headers, raw[split + 4..].to_vec())
}

fn json(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice(body).unwrap()
}

/// A short stereo WAV to upload.
fn song() -> Vec<u8> {
    let path = std::env::temp_dir().join(format!("stems-serve-test-{}.wav", std::process::id()));
    let tone = |hz: f32| -> Vec<f32> {
        (0..SAMPLE_RATE as usize / 2)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / SAMPLE_RATE as f32).sin() * 0.5)
            .collect()
    };
    write_wav(&path, &[tone(440.0), tone(330.0)]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    bytes
}

fn wait_done(port: u16, id: u64) -> serde_json::Value {
    let started = Instant::now();
    loop {
        let (status, _, body) = call(port, "GET", &format!("/jobs/{id}"), None, b"");
        assert_eq!(status, 200);
        let state = json(&body);
        if state["state"] != "queued" && state["state"] != "running" {
            return state;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "job {id} stuck: {state}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn test_upload_split_and_fetch_stems_over_http() {
    let root: PathBuf =
        std::env::temp_dir().join(format!("stems-serve-jobs-{}", std::process::id()));
    let (queue, jobs_in) = std::sync::mpsc::channel();
    let jobs = Arc::new(Jobs::new(root.clone(), queue).unwrap());
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    // Voices are half the song; the backing is a quarter of the voices
    let splitter = TwoStage {
        vocals: (Gain(0.5), SMALL),
        karaoke: (
            Gain(0.25),
            MdxSpec {
                primary: Primary::Instrumental,
                ..SMALL
            },
        ),
    };
    let worker = Arc::clone(&jobs);
    std::thread::spawn(move || work(worker, jobs_in, splitter));
    let served = Arc::clone(&jobs);
    std::thread::spawn(move || serve(server, served, ORIGINS.map(String::from).to_vec()));

    let (status, headers, body) = call(port, "GET", "/health", Some(SITE), b"");
    assert_eq!(
        (status, json(&body)["stems"].as_str()),
        (200, Some(env!("CARGO_PKG_VERSION")))
    );
    assert!(
        headers.contains(&format!("Access-Control-Allow-Origin: {SITE}")),
        "{headers}"
    );
    let (status, headers, _) = call(port, "OPTIONS", "/jobs", Some(SITE), b"");
    assert_eq!(status, 204);
    assert!(headers.contains("Access-Control-Allow-Private-Network: true"));
    assert_eq!(
        call(port, "POST", "/jobs", Some("https://evil.example"), b"x").0,
        403
    );

    let wav = song();
    let (status, _, body) = call(port, "POST", "/jobs", Some(SITE), &wav);
    assert_eq!(status, 202);
    let id = json(&body)["id"].as_u64().unwrap();
    assert_eq!(
        call(port, "GET", &format!("/jobs/{id}/lead.wav"), None, b"").0 / 100,
        4,
        "not before it is done"
    );
    let done = wait_done(port, id);
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["files"].as_array().unwrap().len(), Stem::ALL.len());
    assert!((done["secs"].as_f64().unwrap() - 0.5).abs() < 0.01);
    let (status, headers, lead) = call(
        port,
        "GET",
        &format!("/jobs/{id}/lead.wav"),
        Some(SITE),
        b"",
    );
    assert_eq!(status, 200);
    assert!(headers.contains("Content-Type: audio/wav"));
    assert!(
        headers.contains(&format!("Content-Length: {}", lead.len())),
        "sized, not chunked: {headers}"
    );
    // Lead = voices - backing = 0.5 - 0.125 of the song
    let samples: Vec<f32> = hound::WavReader::new(&lead[..])
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect();
    let original: Vec<f32> = hound::WavReader::new(&wav[..])
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect();
    let mid = samples.len() / 2;
    assert!(
        (samples[mid] - original[mid] * 0.375).abs() < 1e-3,
        "{} vs {}",
        samples[mid],
        original[mid]
    );
    assert!(
        !root.join(id.to_string()).join("upload").exists(),
        "the upload is deleted once decoded"
    );

    // A file ffmpeg cannot read fails with its message; old jobs are pruned past KEEP
    let (_, _, body) = call(port, "POST", "/jobs", Some(SITE), b"not a song");
    let bad = json(&body)["id"].as_u64().unwrap();
    let failed = wait_done(port, bad);
    assert_eq!(failed["state"], "failed");
    assert!(
        failed["error"].as_str().unwrap().starts_with("ffmpeg"),
        "{failed}"
    );
    let mut last = bad;
    for _ in 0..KEEP {
        let (_, _, body) = call(port, "POST", "/jobs", Some(SITE), &wav);
        last = json(&body)["id"].as_u64().unwrap();
        wait_done(port, last);
    }
    assert_eq!(
        call(port, "GET", &format!("/jobs/{id}"), None, b"").0,
        404,
        "pruned"
    );
    assert!(!root.join(id.to_string()).exists());
    assert_eq!(
        call(port, "GET", &format!("/jobs/{last}/music.wav"), None, b"").0,
        200
    );
    let _ = std::fs::remove_dir_all(&root);
}

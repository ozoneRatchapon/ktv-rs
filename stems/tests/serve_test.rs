mod common;

use common::{pipeline, GUITAR_SHARES, SHARES};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stems::audio::write_wav;
use stems::serve::{admit, route, serve, work, Jobs, Route, KEEP, ORIGINS};
use stems::types::{Instruments, Stem, Voices, SAMPLE_RATE};
use tiny_http::Method;

const SITE: &str = ORIGINS[0];

#[test]
fn test_routes() {
    assert_eq!(route(&Method::Get, "/health"), Route::Health);
    assert_eq!(
        route(&Method::Post, "/jobs"),
        Route::Upload(Instruments::DrumsBass)
    );
    assert_eq!(
        route(&Method::Post, "/jobs?guitar_piano=1"),
        Route::Upload(Instruments::GuitarPiano)
    );
    assert_eq!(
        route(&Method::Get, "/jobs/7/guitar.wav"),
        Route::File(7, Stem::Guitar)
    );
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
    let jobs = Arc::new(
        Jobs::new(
            root.clone(),
            queue,
            Instruments::GuitarPiano,
            Voices::MdxNet,
        )
        .unwrap(),
    );
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let splitter = pipeline();
    let worker = Arc::clone(&jobs);
    std::thread::spawn(move || work(worker, jobs_in, splitter));
    let served = Arc::clone(&jobs);
    std::thread::spawn(move || serve(server, served, ORIGINS.map(String::from).to_vec()));

    let (status, headers, body) = call(port, "GET", "/health", Some(SITE), b"");
    assert_eq!(
        (status, json(&body)["stems"].as_str()),
        (200, Some(env!("CARGO_PKG_VERSION")))
    );
    assert_eq!(json(&body)["guitar_piano"], true);
    assert_eq!(json(&body)["demucs"], true);
    assert_eq!(json(&body)["best_vocals"], false);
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
    assert_eq!(
        done["files"].as_array().unwrap().len(),
        Stem::of(Instruments::DrumsBass).len()
    );
    assert_eq!(
        call(port, "GET", &format!("/jobs/{id}/guitar.wav"), None, b"").0,
        404,
        "not split out this time"
    );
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
    // Lead is half the song (common::pipeline)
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
        (samples[mid] - original[mid] * SHARES[1]).abs() < 1e-3,
        "{} vs {}",
        samples[mid],
        original[mid]
    );
    assert!(
        !root.join(id.to_string()).join("upload").exists(),
        "the upload is deleted once decoded"
    );

    // Guitar and piano when asked for
    let (status, _, body) = call(port, "POST", "/jobs?guitar_piano=1", Some(SITE), &wav);
    assert_eq!(status, 202);
    let six = json(&body)["id"].as_u64().unwrap();
    let done = wait_done(port, six);
    let files: Vec<&str> = done["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert_eq!(files, Stem::ALL.map(|s| s.file_name()).to_vec(), "{done}");
    let (status, _, guitar) = call(
        port,
        "GET",
        &format!("/jobs/{six}/guitar.wav"),
        Some(SITE),
        b"",
    );
    assert_eq!(status, 200);
    let guitar: Vec<f32> = hound::WavReader::new(&guitar[..])
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect();
    assert!((guitar[mid] - original[mid] * GUITAR_SHARES[6]).abs() < 1e-3);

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

#[test]
fn test_a_helper_without_demucs_turns_guitar_and_piano_away_at_upload() {
    let root: PathBuf =
        std::env::temp_dir().join(format!("stems-serve-small-{}", std::process::id()));
    let (queue, _jobs_in) = std::sync::mpsc::channel();
    let jobs =
        Arc::new(Jobs::new(root.clone(), queue, Instruments::DrumsBass, Voices::MdxNet).unwrap());
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    std::thread::spawn(move || serve(server, jobs, ORIGINS.map(String::from).to_vec()));
    let (_, _, body) = call(port, "GET", "/health", Some(SITE), b"");
    assert_eq!(json(&body)["guitar_piano"], false);
    let (status, _, body) = call(port, "POST", "/jobs?guitar_piano=1", Some(SITE), b"x");
    assert_eq!(status, 400);
    assert!(json(&body)["error"]
        .as_str()
        .unwrap()
        .contains("--guitar-piano"));
    let _ = std::fs::remove_dir_all(&root);
}

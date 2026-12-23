//! `stems serve`: a loopback-only HTTP helper for the web app's stem mixer page (`/stems.html`).
//!
//! - `GET /health`: `{ "stems": "<version>", "guitar_piano": bool, "demucs": bool, "best_vocals": bool }`: with
//!   `--guitar-piano` it can split guitar and piano, and Demucs does the drums and bass of every split (one step,
//!   `guitar`); with `--best-vocals` the voices come from the RoFormer model
//! - `POST /jobs` (body: the song file; `?guitar_piano=1` for guitar and piano too): `202 { "id": n }`
//! - `GET /jobs/<n>`: `{ "state": "queued" | "running" | "done" | "failed", ... }`
//! - `GET /jobs/<n>/<stem>.wav`: a finished stem
//!
//! Only the listed web origins may call it (CORS), and only by the loopback host name it listens on, so another web
//! page cannot use it, also not through DNS rebinding.

use std::io::Read;
use std::sync::Arc;

use serde_json::json;
use tiny_http::{Header, Method, Request, Response, Server};

use super::jobs::Jobs;
use crate::types::{Instruments, Stem, Voices};

pub const PORT: u16 = 7878;
/// Biggest upload taken: a long song as a video file.
pub const MAX_UPLOAD: u64 = 512 * 1024 * 1024;
/// The live site and the local `wrangler dev`.
pub const ORIGINS: [&str; 3] = [
    "https://ktv-rs.solana-thailand.workers.dev",
    "http://localhost:8788",
    "http://127.0.0.1:8788",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Preflight,
    Health,
    Upload(Instruments),
    Status(u64),
    File(u64, Stem),
    NotFound,
}

pub fn route(method: &Method, url: &str) -> Route {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        (Method::Options, _) => Route::Preflight,
        (Method::Get, ["health"]) => Route::Health,
        (Method::Post, ["jobs"]) => {
            Route::Upload(match query.split('&').any(|p| p == "guitar_piano=1") {
                true => Instruments::GuitarPiano,
                false => Instruments::DrumsBass,
            })
        }
        (Method::Get, ["jobs", id]) => id.parse().map_or(Route::NotFound, Route::Status),
        (Method::Get, ["jobs", id, file]) => match (id.parse(), Stem::from_file_name(file)) {
            (Ok(id), Some(stem)) => Route::File(id, stem),
            _ => Route::NotFound,
        },
        _ => Route::NotFound,
    }
}

/// Who may call: the `Origin` to allow back (`None` for a non-browser client such as curl), or a refusal.
pub fn admit(
    origin: Option<&str>,
    host: Option<&str>,
    port: u16,
    origins: &[String],
) -> Result<Option<String>, u16> {
    let loopback = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if !host.is_some_and(|h| loopback.iter().any(|l| l == h)) {
        return Err(421);
    }
    match origin {
        None => Ok(None),
        Some(o) if origins.iter().any(|allowed| allowed == o) => Ok(Some(o.to_string())),
        Some(_) => Err(403),
    }
}

fn header(request: &Request, name: &'static str) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().to_string())
}

fn with_cors<R: Read>(response: Response<R>, origin: &Option<String>) -> Response<R> {
    let Some(origin) = origin else {
        return response;
    };
    [
        ("Access-Control-Allow-Origin", origin.as_str()),
        ("Vary", "Origin"),
        ("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
        ("Access-Control-Allow-Headers", "Content-Type"),
        // Chrome asks before a public page reaches a loopback address (Private / Local Network Access)
        ("Access-Control-Allow-Private-Network", "true"),
        ("Access-Control-Max-Age", "600"),
    ]
    .into_iter()
    .filter_map(|(k, v)| Header::from_bytes(k, v).ok())
    .fold(response, |r, h| r.with_header(h))
}

fn json_response(status: u16, body: serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let content_type =
        Header::from_bytes("Content-Type", "application/json").expect("static header");
    Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(content_type)
}

fn handle(mut request: Request, jobs: &Jobs, port: u16, origins: &[String]) {
    let origin = match admit(
        header(&request, "Origin").as_deref(),
        header(&request, "Host").as_deref(),
        port,
        origins,
    ) {
        Ok(origin) => origin,
        Err(status) => {
            let _ = request.respond(json_response(status, json!({ "error": "not allowed" })));
            return;
        }
    };
    let response = match route(request.method(), request.url()) {
        Route::Preflight => json_response(204, json!(null)),
        Route::Health => json_response(
            200,
            json!({
                "stems": env!("CARGO_PKG_VERSION"),
                "guitar_piano": jobs.most() == Instruments::GuitarPiano,
                "demucs": jobs.most() == Instruments::GuitarPiano,
                "best_vocals": jobs.voices() == Voices::RoFormer,
            }),
        ),
        Route::Upload(instruments) if instruments > jobs.most() => json_response(
            400,
            json!({ "error": "start the helper with --guitar-piano for guitar and piano" }),
        ),
        Route::Upload(instruments) => match request.body_length() {
            Some(len) if len as u64 > MAX_UPLOAD => {
                json_response(413, json!({ "error": "file too big" }))
            }
            _ => {
                let mut body = request.as_reader().take(MAX_UPLOAD);
                match jobs.add(&mut body, instruments) {
                    Ok(id) => json_response(202, json!({ "id": id })),
                    Err(e) => json_response(500, json!({ "error": e.to_string() })),
                }
            }
        },
        Route::Status(id) => match jobs.state(id) {
            Some(state) => json_response(200, state.to_json()),
            None => json_response(404, json!({ "error": "no such job" })),
        },
        Route::File(id, stem) => match jobs.file(id, stem).map(std::fs::File::open) {
            Some(Ok(file)) => {
                let wav = Header::from_bytes("Content-Type", "audio/wav").expect("static header");
                let _ = request.respond(with_cors(
                    Response::from_file(file)
                        .with_header(wav)
                        .with_chunked_threshold(usize::MAX),
                    &origin,
                ));
                return;
            }
            _ => json_response(404, json!({ "error": "not ready" })),
        },
        Route::NotFound => json_response(404, json!({ "error": "not found" })),
    };
    let _ = request.respond(with_cors(response, &origin));
}

/// Answers requests until the process ends, one thread per request (an upload must not hold up progress polls).
pub fn serve(server: Server, jobs: Arc<Jobs>, origins: Vec<String>) {
    let port = server.server_addr().to_ip().map_or(PORT, |a| a.port());
    let origins = Arc::new(origins);
    for request in server.incoming_requests() {
        let (jobs, origins) = (Arc::clone(&jobs), Arc::clone(&origins));
        std::thread::spawn(move || handle(request, &jobs, port, &origins));
    }
}

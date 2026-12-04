//! Local infographic dashboard for the monthly Instagram audit.
//!
//!   cargo run --release                 # http://localhost:8000
//!   cargo run --release -- --port 9000
//!   cargo run --release -- --export     # writes ../web/data.json for static hosting
//!
//! Serves ../web (static site / installable app) and GET /api/reports, which merges
//! every ../reports/YYYY-MM.json. Listens on 127.0.0.1 only.

use axum::{http::header, response::IntoResponse, routing::get, Router};
use serde_json::{json, Value};
use std::{env, fs, net::SocketAddr, path::PathBuf};
use tower_http::services::ServeDir;

fn root() -> PathBuf {
    // dashboard/ lives inside the repo; reports/ and web/ are its siblings.
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn is_month_file(name: &str) -> bool {
    let b = name.as_bytes();
    name.len() == 12
        && name.ends_with(".json")
        && b[4] == b'-'
        && b[..4].iter().chain(&b[5..7]).all(u8::is_ascii_digit)
}

fn load_reports() -> Value {
    let mut files: Vec<PathBuf> = fs::read_dir(root().join("reports"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_month_file))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let months: Vec<Value> = files
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();
    json!({ "months": months })
}

async fn api_reports() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")],
        load_reports().to_string(),
    )
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--export") {
        let out = root().join("web").join("data.json");
        fs::write(&out, load_reports().to_string()).expect("write data.json");
        println!("Wrote {} — upload the web/ folder to any static host.", out.display());
        return;
    }
    let port: u16 = args
        .iter()
        .position(|a| a == "--port")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse().ok())
        .unwrap_or(8000);

    let app = Router::new()
        .route("/api/reports", get(api_reports))
        .fallback_service(ServeDir::new(root().join("web")));

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await.expect("port in use?");
    println!("Instagram dashboard running at http://localhost:{port}  (Ctrl+C to stop)");
    axum::serve(listener, app)
        .with_graceful_shutdown(async { tokio::signal::ctrl_c().await.ok(); })
        .await
        .unwrap();
}

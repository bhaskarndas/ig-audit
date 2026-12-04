//! IG Growth — desktop app for the monthly Instagram audit.
//! Shows ../web and reads reports from $IG_AUDIT_DIR/reports, or by default
//! ~/python_work/ig-audit/reports. Read-only; nothing leaves the computer.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::{env, fs, path::PathBuf};

fn reports_dir() -> PathBuf {
    if let Ok(d) = env::var("IG_AUDIT_DIR") {
        return PathBuf::from(d).join("reports");
    }
    let home = env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("python_work").join("ig-audit").join("reports")
}

fn is_month_file(name: &str) -> bool {
    let b = name.as_bytes();
    name.len() == 12
        && name.ends_with(".json")
        && b[4] == b'-'
        && b[..4].iter().chain(&b[5..7]).all(u8::is_ascii_digit)
}

#[tauri::command]
fn get_reports() -> Value {
    let dir = reports_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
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
    json!({ "months": months, "dir": dir.display().to_string() })
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_reports])
        .run(tauri::generate_context!())
        .expect("error while running IG Growth");
}

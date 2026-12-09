//! igtools: offline Instagram writing tools, ported to Rust from the Python
//! scripts in instagram-agent-skill (MIT; Jake Schincariol, fork by Maverick
//! Maltin). No network access. Used by the `ig-tools` command and by the
//! Studio page in Creator Pulse.

pub mod beats;
pub mod caption;
pub mod detect;
pub mod hookscore;
pub mod humanize;
pub mod swipe;
pub mod util;

use serde_json::{json, Value};

/// Run one tool by name on the Studio's input. Every tool returns JSON with
/// the same fields its `--json` output has; errors come back as `{"error": …}`.
///
/// Input fields: `text` (all tools), `wpm` and `target` (beats),
/// `keywords` (caption, comma-separated), `truncate` (caption).
pub fn run_tool(name: &str, input: &Value) -> Value {
    let text = input["text"].as_str().unwrap_or("");
    let num = |k: &str| input[k].as_f64().filter(|n| *n > 0.0);
    match name {
        "hookscore" => {
            let lines: Vec<String> =
                text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            if lines.is_empty() {
                return err("Paste one hook per line.");
            }
            let mut rows = hookscore::payload(&lines);
            rows.sort_by(|a, b| b["score"].as_f64().partial_cmp(&a["score"].as_f64()).unwrap());
            json!({"hooks": rows})
        }
        "beats" => {
            let wpm = num("wpm").map(util::PyNum::Float).unwrap_or(util::PyNum::Int(165));
            beats::analyse(text, wpm, num("target")).unwrap_or_else(|| err("Paste a script first."))
        }
        "humanize" => {
            let lex = humanize::load_lexicon(None);
            let (clean, report) = humanize::humanize(text, &lex);
            let before = detect::report(text, &lex);
            let after = detect::report(&clean, &lex);
            json!({"text": clean, "report": report, "detect_before": before, "detect_after": after})
        }
        "detect" => detect::report(text, &humanize::load_lexicon(None)),
        "caption" => {
            let kws: Vec<String> =
                input["keywords"].as_str().unwrap_or("").split(',').map(String::from).collect();
            let cut = input["truncate"].as_u64().map(|n| n as usize).unwrap_or(caption::TRUNCATE);
            caption::analyse(text, cut, &kws)
        }
        "swipe" => swipe::from_tsv(text)
            .unwrap_or_else(|| err("Paste tab-separated rows with at least views and hook.")),
        _ => err(&format!("unknown tool {name}")),
    }
}

fn err(msg: &str) -> Value {
    json!({ "error": msg })
}

/// Clean an AI draft and score it: the humanized text plus before/after detection.
pub fn polish(draft: &str) -> Value {
    run_tool("humanize", &json!({ "text": draft }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_answers() {
        let t = |n: &str, v: Value| run_tool(n, &v);
        assert!(t("hookscore", json!({"text": "I lost $18,000 on one missing contract.\nhey guys"}))["hooks"][0]["score"].as_f64().unwrap() > 70.0);
        assert!(t("beats", json!({"text": "One line.\nTwo lines here.", "target": 10}))["beats"].is_array());
        assert!(t("humanize", json!({"text": "Let's delve into it — now."}))["text"].as_str().unwrap().contains("look at"));
        assert!(t("detect", json!({"text": "short"}))["verdict"].is_string());
        assert_eq!(t("caption", json!({"text": "#a opener"}))["verdict"], "FIX");
        assert!(t("swipe", json!({"text": "views\thook\n100\tStop posting daily"}))["markdown"].is_string());
        assert!(t("nope", json!({}))["error"].is_string());
        assert!(t("hookscore", json!({"text": ""}))["error"].is_string());
    }
}

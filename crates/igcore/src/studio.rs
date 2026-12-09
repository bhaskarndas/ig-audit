//! Studio: the instagram-agent-skill writing skills, run inside Creator Pulse.
//!
//! Each writer sends one skill's instructions (bundled from `crates/igcore/skills`)
//! plus the handle's real numbers to Claude, then checks the draft offline with
//! `igtools`: every `HOOK:` line is scored and the draft is run through the
//! humanizer with before/after AI-detection scores.
//!
//! The voice profile is shared with the Claude Code skills:
//! `~/.claude/instagram/voice.md`.

use super::{context_for, Settings};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}};

/// (id, label, one-line description, skill text). Order is the Studio menu order.
pub const WRITERS: &[(&str, &str, &str, &str)] = &[
    ("reel", "Reel script", "Hooks off 26 formulas, the spoken script, on-screen text and a beat sheet", include_str!("../skills/reel.md")),
    ("caption", "Caption", "The line that survives \"... more\", the body, one ask, search terms, hashtags", include_str!("../skills/caption.md")),
    ("carousel", "Carousel", "A cover that earns the swipe and slide-by-slide copy", include_str!("../skills/carousel.md")),
    ("story", "Stories", "Today's frame-by-frame sequence and stickers", include_str!("../skills/story.md")),
    ("plan", "Plan my week", "What to post, which format, when, and who to engage with", include_str!("../skills/plan.md")),
    ("profile", "Profile score", "Score the profile out of 100 and rewrite what loses points", include_str!("../skills/profile.md")),
    ("audit", "Content post-mortem", "What worked, why, and what to stop making", include_str!("../skills/audit.md")),
    ("repurpose", "Repurpose", "One long piece into a week of reels and carousels", include_str!("../skills/repurpose.md")),
    ("comment", "Comments", "Comments on other people's posts that read as a person", include_str!("../skills/comment.md")),
    ("reply", "Replies", "Replies to the comments under your own posts", include_str!("../skills/reply.md")),
    ("dm", "DMs", "Keyword delivery, first messages, collab pitches and follow-ups", include_str!("../skills/dm.md")),
];

const HOOKS_JSON: &str = include_str!("../../igtools/data/hooks.json");
const RUBRIC_JSON: &str = include_str!("../skills/rubric.json");
pub const VOICE_TEMPLATE: &str = include_str!("../skills/voice.template.md");

const APP_NOTE: &str = "You are running inside Creator Pulse, a desktop app, not Claude Code. You cannot run \
commands, open or save files, browse the web or see images. Where the skill below says to run `ig-tools`, skip that \
step: the app scores your hooks and runs the humanizer on your draft after you answer. Where it mentions files under \
~/.claude/instagram, use the VOICE and DATA sections of the message instead; if one is missing, say so in one line and \
carry on. Do not ask follow-up questions: make a sensible assumption, state it in one line at the top, and deliver the \
finished piece in plain Markdown. Put every hook option on its own line starting with `HOOK: ` followed only by the \
spoken line, so the app can score it. Write for the handle named in the message, from that account's real numbers.";

/// What the Studio page needs on load: the writers and the voice profile.
pub fn info() -> Value {
    json!({
        "writers": WRITERS.iter().map(|(id, label, about, _)| json!({"id": id, "label": label, "about": about})).collect::<Vec<_>>(),
        "voice": load_voice(),
    })
}

/// One offline tool (hookscore, beats, humanize, detect, caption, swipe).
pub fn tool(name: &str, input: &Value) -> Value {
    igtools::run_tool(name, input)
}

pub fn voice_path() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".claude").join("instagram").join("voice.md")
}

/// The saved voice profile, or the blank template (with `saved: false`).
pub fn load_voice() -> Value {
    match fs::read_to_string(voice_path()) {
        Ok(t) => json!({"text": t, "saved": true, "path": voice_path()}),
        Err(_) => json!({"text": VOICE_TEMPLATE, "saved": false, "path": voice_path()}),
    }
}

pub fn save_voice(text: &str) -> Result<()> {
    let p = voice_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&p, text)?;
    Ok(())
}

fn system_for(id: &str) -> Result<String> {
    let (_, _, _, skill) = WRITERS.iter().find(|w| w.0 == id).ok_or_else(|| anyhow!("unknown writer {id}"))?;
    let mut s = format!("{APP_NOTE}\n\n=== SKILL ===\n{skill}");
    if skill.contains("hooks.json") || id == "reel" {
        s += &format!("\n\n=== REFERENCE: hooks.json (the 26 hook formulas) ===\n{HOOKS_JSON}");
    }
    if id == "profile" {
        s += &format!("\n\n=== REFERENCE: rubric.json ===\n{RUBRIC_JSON}");
    }
    Ok(s)
}

/// Lines the model marked `HOOK: …`, in order, without the marker or quotes.
pub fn hooks_in(draft: &str) -> Vec<String> {
    draft
        .lines()
        .filter_map(|l| {
            let t = l.trim().trim_start_matches(['-', '*', '>', ' ']).trim();
            let t = t.trim_start_matches("**").trim();
            t.strip_prefix("HOOK:").or_else(|| t.strip_prefix("Hook:"))
        })
        .map(|h| h.trim().trim_matches('*').trim().trim_matches(['"', '“', '”']).trim().to_string())
        .filter(|h| !h.is_empty())
        .collect()
}

/// Score and clean a finished draft offline.
pub fn check(draft: &str) -> Value {
    let hooks = hooks_in(draft);
    let scored = if hooks.is_empty() {
        json!([])
    } else {
        igtools::run_tool("hookscore", &json!({"text": hooks.join("\n")}))["hooks"].clone()
    };
    json!({"hooks": scored, "polish": igtools::polish(draft)})
}

/// Run one writer for one handle ("all" or empty means every handle).
pub async fn write(dir: &Path, id: &str, handle: Option<&str>, brief: &str) -> Result<Value> {
    let s = Settings::load(dir)?;
    let key = s.get("ANTHROPIC_API_KEY").ok_or_else(|| anyhow!(
        "Add ANTHROPIC_API_KEY=… to .env (console.anthropic.com → API keys) to use the Studio writers."))?;
    let model = s.get("ANTHROPIC_MODEL").unwrap_or("claude-sonnet-5-5");
    let system = system_for(id)?;
    let voice = fs::read_to_string(voice_path()).unwrap_or_default();
    let who = handle.filter(|h| !h.is_empty() && *h != "all").map(|h| format!("@{h}")).unwrap_or_else(|| "all handles".into());
    let user = format!(
        "HANDLE: {who}\n\nVOICE (voice.md):\n{}\n\nDATA (JSON):\n{}\n\nREQUEST:\n{}",
        if voice.trim().is_empty() { "(not filled in yet)" } else { voice.as_str() },
        context_for(dir, handle.filter(|h| *h != "all")),
        if brief.trim().is_empty() { "Use the data to pick the best topic yourself." } else { brief.trim() },
    );
    let body = json!({"model": model, "max_tokens": 4000, "system": system,
        "messages": [{"role": "user", "content": user}]});
    let v: Value = reqwest::Client::new().post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key).header("anthropic-version", "2023-06-01")
        .json(&body).send().await?.json().await?;
    if let Some(e) = v.get("error") {
        bail!("Claude API: {}", e["message"].as_str().unwrap_or("error"));
    }
    let draft: String = v["content"].as_array().into_iter().flatten()
        .filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n");
    let mut out = check(&draft);
    out["draft"] = json!(draft);
    out["writer"] = json!(id);
    out["handle"] = json!(who);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_writer_has_a_prompt() {
        for (id, _, _, text) in WRITERS {
            assert!(text.len() > 1000, "{id} skill text looks empty");
            assert!(system_for(id).unwrap().starts_with("You are running inside Creator Pulse"));
        }
        assert!(system_for("reel").unwrap().contains("Cost Confession"));
        assert!(system_for("profile").unwrap().contains("REFERENCE: rubric.json"));
        assert!(system_for("nope").is_err());
    }

    #[test]
    fn finds_and_scores_marked_hooks() {
        let draft = "Assumed a 30s reel.\n\n## Hooks\n- HOOK: I lost $18,000 on one missing contract.\n**HOOK:** \"Hey guys, welcome back\"\n\nScript…";
        assert_eq!(hooks_in(draft), vec!["I lost $18,000 on one missing contract.", "Hey guys, welcome back"]);
        let c = check(draft);
        assert_eq!(c["hooks"].as_array().unwrap().len(), 2);
        assert!(c["hooks"][0]["score"].as_f64().unwrap() > c["hooks"][1]["score"].as_f64().unwrap());
        assert!(c["polish"]["text"].is_string());
    }
}

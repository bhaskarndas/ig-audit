//! AI connectors: one interface over many model providers, so Ask, recommendations and Studio
//! can run on whichever AI the user connects.
//!
//! Three wire formats cover them all:
//! * Anthropic Messages API (Claude)
//! * Google Gemini generateContent
//! * OpenAI-compatible chat completions (OpenAI, Mistral, Groq, xAI, DeepSeek, OpenRouter,
//!   Together, Perplexity, Ollama, LM Studio, or any custom endpoint)
//!
//! Settings live in .env (never committed): AI_KEY_<ID>, AI_MODEL_<ID>, AI_BASE_<ID> (custom
//! endpoints), AI_DEFAULT=<id>. Keys are never sent back to the UI — only whether one is set.
//! The older ANTHROPIC_API_KEY / ANTHROPIC_MODEL still work for Claude.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::Path;

use crate::youtube::set_env_line;
use crate::Settings;

#[derive(Clone, Copy, PartialEq)]
pub enum Wire { Anthropic, Gemini, OpenAi }

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub wire: Wire,
    pub base: &'static str,
    pub needs_key: bool,
    pub key_url: &'static str,
    pub note: &'static str,
}

pub const PROVIDERS: &[Provider] = &[
    Provider { id: "anthropic", name: "Claude (Anthropic)", wire: Wire::Anthropic, base: "https://api.anthropic.com/v1", needs_key: true, key_url: "https://console.anthropic.com/settings/keys", note: "Best for analysis and long reports" },
    Provider { id: "openai", name: "OpenAI (ChatGPT)", wire: Wire::OpenAi, base: "https://api.openai.com/v1", needs_key: true, key_url: "https://platform.openai.com/api-keys", note: "GPT models" },
    Provider { id: "gemini", name: "Google Gemini", wire: Wire::Gemini, base: "https://generativelanguage.googleapis.com/v1beta", needs_key: true, key_url: "https://aistudio.google.com/apikey", note: "Generous free tier" },
    Provider { id: "mistral", name: "Mistral", wire: Wire::OpenAi, base: "https://api.mistral.ai/v1", needs_key: true, key_url: "https://console.mistral.ai/api-keys", note: "European models" },
    Provider { id: "groq", name: "Groq", wire: Wire::OpenAi, base: "https://api.groq.com/openai/v1", needs_key: true, key_url: "https://console.groq.com/keys", note: "Very fast open models" },
    Provider { id: "xai", name: "xAI (Grok)", wire: Wire::OpenAi, base: "https://api.x.ai/v1", needs_key: true, key_url: "https://console.x.ai", note: "Grok models" },
    Provider { id: "deepseek", name: "DeepSeek", wire: Wire::OpenAi, base: "https://api.deepseek.com/v1", needs_key: true, key_url: "https://platform.deepseek.com/api_keys", note: "Low-cost reasoning models" },
    Provider { id: "perplexity", name: "Perplexity", wire: Wire::OpenAi, base: "https://api.perplexity.ai", needs_key: true, key_url: "https://www.perplexity.ai/settings/api", note: "Answers with live web search" },
    Provider { id: "openrouter", name: "OpenRouter", wire: Wire::OpenAi, base: "https://openrouter.ai/api/v1", needs_key: true, key_url: "https://openrouter.ai/keys", note: "One key, hundreds of models" },
    Provider { id: "together", name: "Together AI", wire: Wire::OpenAi, base: "https://api.together.xyz/v1", needs_key: true, key_url: "https://api.together.xyz/settings/api-keys", note: "Open-source models" },
    Provider { id: "ollama", name: "Ollama (on this Mac)", wire: Wire::OpenAi, base: "http://localhost:11434/v1", needs_key: false, key_url: "https://ollama.com/download", note: "Free, private, runs locally" },
    Provider { id: "lmstudio", name: "LM Studio (on this Mac)", wire: Wire::OpenAi, base: "http://localhost:1234/v1", needs_key: false, key_url: "https://lmstudio.ai", note: "Free, private, runs locally" },
    Provider { id: "custom", name: "Custom (OpenAI-compatible)", wire: Wire::OpenAi, base: "", needs_key: false, key_url: "", note: "Any endpoint that speaks the OpenAI API" },
];

fn find(id: &str) -> Result<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id).ok_or_else(|| anyhow!("unknown AI provider '{id}'"))
}

fn up(id: &str) -> String { id.to_uppercase() }

fn key_of(s: &Settings, p: &Provider) -> Option<String> {
    s.get(&format!("AI_KEY_{}", up(p.id))).map(str::to_string)
        .or_else(|| if p.id == "anthropic" { s.get("ANTHROPIC_API_KEY").map(str::to_string) } else { None })
}

fn model_of(s: &Settings, p: &Provider) -> Option<String> {
    s.get(&format!("AI_MODEL_{}", up(p.id))).map(str::to_string)
        .or_else(|| if p.id == "anthropic" { s.get("ANTHROPIC_MODEL").map(str::to_string) } else { None })
}

fn base_of(s: &Settings, p: &Provider) -> String {
    s.get(&format!("AI_BASE_{}", up(p.id))).map(str::to_string).unwrap_or_else(|| p.base.to_string()).trim_end_matches('/').to_string()
}

fn connected(s: &Settings, p: &Provider) -> bool {
    let has_key = key_of(s, p).is_some();
    let marked = s.get(&format!("AI_ON_{}", up(p.id))).is_some();
    (p.needs_key && has_key) || (!p.needs_key && (marked || has_key))
}

/// Which provider answers when none is named: AI_DEFAULT, else the first connected one.
pub fn default_id(s: &Settings) -> Option<String> {
    if let Some(d) = s.get("AI_DEFAULT") {
        if PROVIDERS.iter().any(|p| p.id == d && connected(s, p)) { return Some(d.to_string()); }
    }
    PROVIDERS.iter().find(|p| connected(s, p)).map(|p| p.id.to_string())
}

/// Catalog + connection state for the UI. No secrets.
pub fn status(dir: &Path) -> Value {
    let s = Settings::load(dir).unwrap_or_default();
    let def = default_id(&s);
    json!({
        "default": def,
        "providers": PROVIDERS.iter().map(|p| json!({
            "id": p.id, "name": p.name, "note": p.note, "key_url": p.key_url, "needs_key": p.needs_key,
            "connected": connected(&s, p), "model": model_of(&s, p), "base": base_of(&s, p),
            "default": def.as_deref() == Some(p.id),
            "editable_base": p.id == "custom" || !p.needs_key,
        })).collect::<Vec<_>>(),
    })
}

/// List the models a provider offers (needs the key saved first).
pub async fn models(dir: &Path, id: &str) -> Result<Vec<String>> {
    let s = Settings::load(dir)?;
    let p = find(id)?;
    let base = base_of(&s, p);
    if base.is_empty() { bail!("set the endpoint URL first"); }
    let key = key_of(&s, p);
    let http = reqwest::Client::new();
    let mut ids: Vec<String> = match p.wire {
        Wire::Anthropic => {
            let v: Value = http.get(format!("{base}/models?limit=100")).header("x-api-key", key.unwrap_or_default())
                .header("anthropic-version", "2023-06-01").send().await?.json().await?;
            if let Some(e) = v.get("error") { bail!("{}", e["message"].as_str().unwrap_or("Anthropic error")); }
            v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_string)).collect()
        }
        Wire::Gemini => {
            let v: Value = http.get(format!("{base}/models?pageSize=200")).header("x-goog-api-key", key.unwrap_or_default())
                .send().await?.json().await?;
            if let Some(e) = v.get("error") { bail!("{}", e["message"].as_str().unwrap_or("Gemini error")); }
            v["models"].as_array().into_iter().flatten()
                .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent")))
                .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string())).collect()
        }
        Wire::OpenAi => {
            let mut rq = http.get(format!("{base}/models"));
            if let Some(k) = key { rq = rq.bearer_auth(k); }
            let r = rq.send().await.map_err(|e| anyhow!("can't reach {base} ({e})"))?;
            let v: Value = r.json().await.unwrap_or(json!({}));
            if let Some(e) = v.get("error") { bail!("{}", e["message"].as_str().or(e.as_str()).unwrap_or("provider error")); }
            v["data"].as_array().or(v["models"].as_array()).into_iter().flatten()
                .filter_map(|m| m["id"].as_str().or(m["name"].as_str()).map(str::to_string)).collect()
        }
    };
    // hide embedding / audio / image models
    ids.retain(|m| { let l = m.to_lowercase(); !["embed", "whisper", "tts", "dall-e", "image", "moderation", "audio", "transcribe", "realtime"].iter().any(|x| l.contains(x)) });
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Save a provider's key / model / endpoint. Empty strings leave a field unchanged.
pub fn save(dir: &Path, id: &str, key: Option<&str>, model: Option<&str>, base: Option<&str>) -> Result<()> {
    let p = find(id)?;
    let u = up(p.id);
    if let Some(k) = key.map(str::trim).filter(|k| !k.is_empty()) {
        if k.contains(char::is_whitespace) { bail!("that key has spaces in it — paste it again"); }
        set_env_line(dir, &format!("AI_KEY_{u}"), k)?;
    }
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) { set_env_line(dir, &format!("AI_MODEL_{u}"), m)?; }
    if let Some(b) = base.map(str::trim).filter(|b| !b.is_empty()) {
        if !(b.starts_with("http://") || b.starts_with("https://")) { bail!("endpoint must start with http:// or https://"); }
        set_env_line(dir, &format!("AI_BASE_{u}"), b)?;
    }
    if !p.needs_key { set_env_line(dir, &format!("AI_ON_{u}"), "1")?; }
    Ok(())
}

pub fn disconnect(dir: &Path, id: &str) -> Result<()> {
    let p = find(id)?;
    let u = up(p.id);
    for k in ["AI_KEY", "AI_MODEL", "AI_BASE", "AI_ON"] { set_env_line(dir, &format!("{k}_{u}"), "")?; }
    if p.id == "anthropic" { set_env_line(dir, "ANTHROPIC_API_KEY", "")?; }
    Ok(())
}

pub fn set_default(dir: &Path, id: &str) -> Result<()> {
    find(id)?;
    set_env_line(dir, "AI_DEFAULT", id)
}

/// Send one prompt; returns (answer, "Provider · model").
pub async fn complete(dir: &Path, provider: Option<&str>, system: &str, user: &str, max_tokens: u32) -> Result<(String, String)> {
    let s = Settings::load(dir)?;
    let id = match provider.filter(|p| !p.is_empty()) {
        Some(p) => p.to_string(),
        None => default_id(&s).ok_or_else(|| anyhow!("No AI connected yet. Open Studio → AI tab and connect one (Claude, ChatGPT, Gemini, a local Ollama model…)."))?,
    };
    let p = find(&id)?;
    if !connected(&s, p) { bail!("{} isn't connected — open Studio → AI tab.", p.name); }
    let model = model_of(&s, p).or_else(|| if p.id == "anthropic" { Some("claude-sonnet-5-5".into()) } else { None })
        .ok_or_else(|| anyhow!("Pick a model for {} in Studio → AI tab.", p.name))?;
    let base = base_of(&s, p);
    let key = key_of(&s, p);
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build()?;
    let text = match p.wire {
        Wire::Anthropic => {
            let v: Value = http.post(format!("{base}/messages"))
                .header("x-api-key", key.unwrap_or_default()).header("anthropic-version", "2023-06-01")
                .json(&json!({"model": model, "max_tokens": max_tokens, "system": system, "messages": [{"role": "user", "content": user}]}))
                .send().await?.json().await?;
            if let Some(e) = v.get("error") { bail!("{}: {}", p.name, e["message"].as_str().unwrap_or("error")); }
            v["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n")
        }
        Wire::Gemini => {
            let v: Value = http.post(format!("{base}/models/{model}:generateContent"))
                .header("x-goog-api-key", key.unwrap_or_default())
                .json(&json!({"systemInstruction": {"parts": [{"text": system}]},
                              "contents": [{"role": "user", "parts": [{"text": user}]}],
                              "generationConfig": {"maxOutputTokens": max_tokens}}))
                .send().await?.json().await?;
            if let Some(e) = v.get("error") { bail!("{}: {}", p.name, e["message"].as_str().unwrap_or("error")); }
            v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join("")
        }
        Wire::OpenAi => {
            let mut rq = http.post(format!("{base}/chat/completions"))
                .json(&json!({"model": model, "max_tokens": max_tokens,
                              "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]}));
            if let Some(k) = key { rq = rq.bearer_auth(k); }
            if p.id == "openrouter" { rq = rq.header("X-Title", "Creator Pulse"); }
            let v: Value = rq.send().await.map_err(|e| anyhow!("can't reach {} ({e})", p.name))?.json().await?;
            if let Some(e) = v.get("error") { bail!("{}: {}", p.name, e["message"].as_str().or(e.as_str()).unwrap_or("error")); }
            v["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string()
        }
    };
    if text.trim().is_empty() { bail!("{} returned an empty answer", p.name); }
    Ok((text, format!("{} · {model}", p.name)))
}

/// Quick round-trip to prove the connection works.
pub async fn test(dir: &Path, id: &str) -> Result<String> {
    let (t, who) = complete(dir, Some(id), "Reply with exactly: ok", "ping", 20).await?;
    Ok(format!("✓ {who} answered: {}", t.trim().chars().take(40).collect::<String>()))
}

/// One entry point for the UI (desktop command and local server share it).
pub async fn action(dir: &Path, name: &str, a: &Value) -> Result<Value> {
    let st = |k: &str| a[k].as_str().map(str::to_string);
    let id = st("id").unwrap_or_default();
    Ok(match name {
        "status" => status(dir),
        "models" => json!({"models": models(dir, &id).await?}),
        "save" => {
            save(dir, &id, st("key").as_deref(), st("model").as_deref(), st("base").as_deref())?;
            match models(dir, &id).await {
                Ok(ms) => json!({"ok": true, "models": ms, "status": status(dir)}),
                Err(e) => json!({"ok": true, "models": [], "models_error": e.to_string(), "status": status(dir)}),
            }
        }
        "disconnect" => { disconnect(dir, &id)?; status(dir) }
        "default" => { set_default(dir, &id)?; status(dir) }
        "test" => json!({"message": test(dir, &id).await?}),
        "ask" => {
            let h = st("handle").filter(|h| h != "all");
            let (text, who) = crate::ask_with(dir, &st("question").unwrap_or_default(), h.as_deref(), st("provider").as_deref().filter(|p| !p.is_empty())).await?;
            json!({"answer": text, "model": who})
        }
        _ => bail!("unknown action {name}"),
    })
}


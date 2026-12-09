//! humanize: strip the machine fingerprint out of a draft. Port of humanize.py.
//!
//! Three passes: INVISIBLE characters, TYPOGRAPHIC (dashes, curly quotes),
//! LEXICAL (the slop lexicon). Structural tells are reported, never rewritten.

use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

pub const DEFAULT_LEXICON: &str = include_str!("../data/slop.json");

static URL_RE: LazyLock<Regex> = LazyLock::new(|| re(r"https?://\S+|www\.\S+|\S+@\S+\.\S+"));
static SENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[^.!?\n]+[.!?]*"));
static CF_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\p{Cf}"));

pub fn load_lexicon(path: Option<&str>) -> Value {
    let raw = match path {
        Some(p) => std::fs::read_to_string(p).unwrap_or_else(|e| {
            eprintln!("error reading {p}: {e}");
            std::process::exit(1)
        }),
        None => DEFAULT_LEXICON.to_string(),
    };
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("bad lexicon JSON: {e}");
        std::process::exit(1)
    })
}

fn arr<'a>(lex: &'a Value, key: &str) -> &'a Vec<Value> {
    lex[key].as_array().unwrap_or_else(|| panic!("lexicon has no {key} list"))
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn cp_class(spec: &str) -> String {
    let hex = |x: &str| u32::from_str_radix(&x[2..], 16).unwrap();
    if let Some((a, b)) = spec.split_once('-') {
        format!("[\\x{{{:X}}}-\\x{{{:X}}}]", hex(a), hex(b))
    } else {
        format!("\\x{{{:X}}}", hex(spec))
    }
}

fn protect_urls(text: &str) -> (String, Vec<String>) {
    let mut found = Vec::new();
    let mut out = String::new();
    let mut last = 0;
    for m in URL_RE.find_iter(text).filter_map(|m| m.ok()) {
        out.push_str(&text[last..m.start()]);
        out.push_str(&format!("\x00URL{}\x00", found.len()));
        found.push(m.as_str().to_string());
        last = m.end();
    }
    out.push_str(&text[last..]);
    (out, found)
}

fn restore_urls(mut text: String, found: &[String]) -> String {
    for (i, url) in found.iter().enumerate() {
        text = text.replace(&format!("\x00URL{i}\x00"), url);
    }
    text
}

fn pass_invisible(mut text: String, lex: &Value) -> (String, Vec<Value>) {
    let mut hits = Vec::new();
    for entry in arr(lex, "invisible") {
        let pattern = re(&cp_class(s(entry, "cp")));
        let n = count(&pattern, &text);
        if n > 0 {
            let action = s(entry, "action");
            hits.push(json!({"name": format!("{} {}", s(entry, "cp"), s(entry, "name")),
                             "count": n, "action": action}));
            text = sub_str(&pattern, &text, if action == "delete" { "" } else { " " });
        }
    }
    let stray = count(&CF_RE, &text);
    if stray > 0 {
        hits.push(json!({"name": "other invisible format chars", "count": stray, "action": "delete"}));
        text = sub_str(&CF_RE, &text, "");
    }
    (text, hits)
}

fn pass_typographic(mut text: String, lex: &Value) -> (String, Vec<Value>) {
    static EM1: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t]*—[ \t]*(?=\n|$)"));
    static EM2: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^([ \t]*)—[ \t]*"));
    static EM3: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t]*—[ \t]*"));
    static EN1: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t]*–[ \t]*(?=\d)"));
    static EN2: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t]+–[ \t]*(?=\n|$)"));
    static EN3: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t]+–[ \t]+"));
    static COMMA_PUNCT: LazyLock<Regex> = LazyLock::new(|| re(r",[ \t]*([,.;:!?])"));

    let mut hits = Vec::new();
    for entry in arr(lex, "typographic") {
        let ch = s(entry, "from");
        let n = text.matches(ch).count();
        if n == 0 || ch.is_empty() {
            continue;
        }
        let to = s(entry, "to");
        let shown = if to.trim().is_empty() { "(space)" } else { to.trim() };
        hits.push(json!({"name": format!("{ch} {}", s(entry, "name")), "count": n, "to": shown}));
        if ch == "—" {
            text = sub_str(&EM1, &text, ",");
            text = sub_g1(&EM2, &text);
            text = sub_str(&EM3, &text, ", ");
        } else if ch == "–" {
            text = sub_str(&EN1, &text, "-");
            text = sub_str(&EN2, &text, ",");
            text = sub_str(&EN3, &text, ", ");
            text = text.replace('–', "-");
        } else {
            text = text.replace(ch, to);
        }
    }
    if hits.iter().any(|h| dashed(h)) {
        text = sub_g1(&COMMA_PUNCT, &text);
    }
    (text, hits)
}

fn dashed(h: &Value) -> bool {
    matches!(h["name"].as_str().and_then(|n| n.chars().next()), Some('—') | Some('–'))
}

fn match_case(src: &str, repl: &str) -> String {
    if repl.is_empty() {
        return String::new();
    }
    if py_isupper(src) && clen(src) > 1 {
        return repl.to_uppercase();
    }
    if src.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut cs = repl.chars();
        let first = cs.next().unwrap();
        return first.to_uppercase().collect::<String>() + cs.as_str();
    }
    repl.to_string()
}

/// Lexicon entries, longest `find` first; ties keep list order (Python's stable sort).
pub fn sorted_entries(first: &[Value], second: &[Value]) -> Vec<Value> {
    let mut entries: Vec<Value> = first.iter().chain(second.iter()).cloned().collect();
    entries.sort_by(|a, b| clen(s(b, "find")).cmp(&clen(s(a, "find"))));
    entries
}

fn pass_lexical(mut text: String, lex: &Value) -> (String, Vec<Value>) {
    let mut hits = Vec::new();
    for entry in sorted_entries(arr(lex, "phrases"), arr(lex, "words")) {
        let find = s(&entry, "find");
        let replace = s(&entry, "replace").to_string();
        let mut core = format!(r"\b{}\b", escape_spaces_flexible(find));
        if replace.is_empty() {
            core += r"[ \t]*[,:]?";
        }
        let pattern = re(&format!("(?i){core}"));
        let n = count(&pattern, &text);
        if n == 0 {
            continue;
        }
        hits.push(json!({
            "find": find,
            "replace": if replace.is_empty() { "(deleted)" } else { replace.as_str() },
            "count": n,
            "family": s(&entry, "family"),
        }));
        text = sub(&pattern, &text, |c| match_case(&c[0], &replace));
    }
    (text, hits)
}

fn tidy(text: &str) -> String {
    static R: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        vec![
            re(r"(?<=\S)[ \t]{2,}"),
            re(r"(?m)^[ \t]*(?:[,.;:]+[ \t]*)+"),
            re(r"(?m)^[ \t](?=\S)"),
            re(r"[ \t]+([,.;:!?])"),
            re(r",[ \t]*([,.;:!?])"),
            re(r"\.[ \t]*\.+"),
            re(r"([!?])[ \t]*\."),
            re(r"(?m)^[ \t]+$"),
            re(r"\n{3,}"),
            re(r",\s*(also|so|still|basically|in the end)\s*,\s*"),
        ]
    });
    let mut t = text.replace("...", "\x00ELL\x00");
    t = sub_str(&R[0], &t, " ");
    t = sub_str(&R[1], &t, "");
    t = sub_str(&R[2], &t, "");
    t = sub_g1(&R[3], &t);
    t = sub_g1(&R[4], &t);
    t = sub_str(&R[5], &t, ".");
    t = sub_g1(&R[6], &t);
    t = t.replace("\x00ELL\x00", "...");
    t = sub_str(&R[7], &t, "");
    t = sub_str(&R[8], &t, "\n\n");
    sub(&R[9], &t, |c| {
        let g = &c[1];
        let mut cs = g.chars();
        let first = cs.next().unwrap();
        format!(". {}{}, ", first.to_uppercase(), cs.as_str())
    })
}

pub fn scan_structures(text: &str, lex: &Value) -> Vec<Value> {
    let mut flags = Vec::new();
    for st in arr(lex, "structures") {
        let Some(pattern) = try_re(&format!("(?m){}", s(st, "regex"))) else { continue };
        let n = count(&pattern, text);
        if n > 0 {
            flags.push(json!({"name": s(st, "name"), "count": n, "fix": s(st, "fix")}));
        }
    }
    let lens: Vec<f64> = findall(&SENT_RE, &spoken(text))
        .iter()
        .map(|x| split_count(x))
        .filter(|n| *n > 2)
        .map(|n| n as f64)
        .collect();
    if lens.len() >= 4 {
        let m = lens.iter().sum::<f64>() / lens.len() as f64;
        let var = lens.iter().map(|n| (n - m).powi(2)).sum::<f64>() / lens.len() as f64;
        let cv = if m != 0.0 { var.sqrt() / m } else { 0.0 };
        if cv < 0.35 {
            flags.push(json!({
                "name": format!("Uniform sentence length (variation {cv:.2})"),
                "count": lens.len(),
                "fix": "Break one sentence in half. Let another run long. Machines write even.",
            }));
        }
    }
    flags
}

fn restore_capitals(original: &str, text: &str) -> String {
    static STARTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[.!?]\s+|\n)\s*([A-Za-z])"));
    static LINE_STARTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^[ \t]*([A-Za-z])"));
    let starts = findall_g(&STARTS, original, 1);
    let upper = starts.iter().filter(|c| c.chars().all(|x| x.is_uppercase())).count();
    if starts.is_empty() || upper * 2 < starts.len() {
        return text.to_string();
    }
    let line_starts = findall_g(&LINE_STARTS, original, 1);
    let after_break =
        if line_starts.iter().all(|c| c.chars().all(|x| x.is_uppercase())) { r"|(?<=\n)" } else { "" };
    let pattern = re(&format!(
        r"(?:^|(?<=[.!?] )|(?<=[.!?]\n){after_break})\s*([a-z])(?![A-Z])"
    ));
    sub(&pattern, text, |c| {
        let m0 = &c[0];
        let keep: String = m0.chars().take(clen(m0) - 1).collect();
        keep + &c[1].to_uppercase()
    })
}

pub fn humanize(raw: &str, lex: &Value) -> (String, Value) {
    let (text, urls) = protect_urls(raw);
    let (text, inv) = pass_invisible(text, lex);
    let (text, typo) = pass_typographic(text, lex);
    let (mut text, lexi) = pass_lexical(text, lex);
    let was_dashed = typo.iter().any(dashed);
    let deleted = lexi.iter().any(|h| h["replace"] == "(deleted)");
    if was_dashed || deleted {
        text = tidy(&text);
    }
    if deleted {
        text = restore_capitals(raw, &text);
    }
    let text = restore_urls(text, &urls);
    let before: Vec<&str> = raw.trim().split('\n').collect();
    let after: Vec<&str> = text.trim().split('\n').collect();
    let changed = before.iter().zip(&after).filter(|(a, b)| a.trim_end() != b.trim_end()).count();
    let report = json!({
        "invisible": inv,
        "typographic": typo,
        "lexical": lexi,
        "structures": scan_structures(&text, lex),
        "lines": {"changed": changed + before.len().abs_diff(after.len()), "total": before.len()},
    });
    (text.trim().to_string() + "\n", report)
}

fn render_report(r: &Value) {
    let head = |t: &str| eprintln!("\n{t}\n{}", "-".repeat(clen(t)));
    let sum = |k: &str| r[k].as_array().unwrap().iter().map(|h| h["count"].as_u64().unwrap()).sum::<u64>();
    let total = sum("invisible") + sum("typographic") + sum("lexical");
    let tells = r["structures"].as_array().unwrap().len();
    let pl = |n: u64| if n == 1 { "" } else { "s" };
    head("HUMANIZE REPORT");
    eprintln!(
        "{total} machine artefact{} removed, {tells} structural tell{} flagged for rewrite",
        pl(total),
        pl(tells as u64)
    );
    let lines = &r["lines"];
    let lt = lines["total"].as_u64().unwrap();
    eprintln!("{} of {lt} line{} changed", lines["changed"], pl(lt));

    let list = |k: &str| r[k].as_array().unwrap();
    if !list("invisible").is_empty() {
        head("1. INVISIBLE CHARACTERS");
        for h in list("invisible") {
            eprintln!("  {:>3}x  {}  -> {}", h["count"].as_u64().unwrap(), s(h, "name"), s(h, "action"));
        }
    }
    if !list("typographic").is_empty() {
        head("2. TYPOGRAPHY");
        for h in list("typographic") {
            eprintln!("  {:>3}x  {}  -> {}", h["count"].as_u64().unwrap(), s(h, "name"), s(h, "to"));
        }
    }
    if !list("lexical").is_empty() {
        head("3. SLOP LEXICON");
        for h in list("lexical") {
            eprintln!("  {:>3}x  {}  -> {}   [{}]", h["count"].as_u64().unwrap(), s(h, "find"), s(h, "replace"), s(h, "family"));
        }
    }
    if !list("structures").is_empty() {
        head("4. STRUCTURAL TELLS  (not auto-fixed - rewrite these yourself)");
        for h in list("structures") {
            eprintln!("  {:>3}x  {}\n        {}", h["count"].as_u64().unwrap(), s(h, "name"), s(h, "fix"));
        }
    }
    if ["invisible", "typographic", "lexical", "structures"].iter().all(|k| list(k).is_empty()) {
        head("CLEAN");
        eprintln!("  Nothing to strip.");
    }
    eprintln!();
}

pub fn main(input: &str, out: Option<String>, report: bool, as_json: bool, lexicon: Option<String>) -> i32 {
    let raw = read_input(input);
    let lex = load_lexicon(lexicon.as_deref());
    let (clean, rep) = humanize(&raw, &lex);
    if as_json {
        println!("{}", dumps(&json!({"text": clean, "report": rep})));
        return 0;
    }
    if let Some(path) = out {
        if let Err(e) = std::fs::write(&path, &clean) {
            eprintln!("error writing {path}: {e}");
            return 1;
        }
        eprintln!("wrote {path}");
    } else {
        print!("{clean}");
    }
    if report {
        render_report(&rep);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex() -> Value {
        load_lexicon(None)
    }

    #[test]
    fn strips_invisible_and_dashes() {
        let (t, r) = humanize("This is great\u{200B} — really great.", &lex());
        assert!(!t.contains('\u{200B}'));
        assert!(!t.contains('—'));
        assert_eq!(r["invisible"][0]["count"], 1);
    }

    #[test]
    fn swaps_lexicon_and_keeps_case() {
        let (t, _) = humanize("Delve into the numbers with me.", &lex());
        assert!(t.starts_with("Look at"), "{t}");
    }

    #[test]
    fn leaves_urls_alone() {
        let (t, _) = humanize("See https://example.com/delve-into—this for more.", &lex());
        assert!(t.contains("https://example.com/delve-into—this"), "{t}");
    }

    #[test]
    fn clean_text_comes_back_unchanged() {
        let src = "I posted 3 reels last week and one hit 40k views.";
        let (t, r) = humanize(src, &lex());
        assert_eq!(t, format!("{src}\n"));
        assert_eq!(r["lines"]["changed"], 0);
    }
}

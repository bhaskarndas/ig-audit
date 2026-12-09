//! detect: five local heuristics that score how machine-written a draft looks.
//! Port of detect.py. Nothing is uploaded; this is not GPTZero or any other
//! detector, and it cannot promise their verdict.

use crate::humanize::{load_lexicon, sorted_entries};
use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

static SENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[^.!?\n]+[.!?]*"));
static WORD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z']+"));
static CONTRACTIONS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b\w+'(?:s|t|re|ve|ll|d|m)\b"));
static PRONOUNS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(i|me|my|mine|we|us|our|you|your)\b"));
static NUMBERS: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d[\d,.]*%?\b|\$\d"));
// (?<!^) under MULTILINE becomes (?<=[^\n]).
static PROPER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?<![.!?]\s)(?<=[^\n])(?<![#@])\b[A-Z][a-z](?:[a-z]+|[a-z]*[A-Z][A-Za-z]*)\b")
});
static NUMBER_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand|million|billion|dozen)\b")
});
static BULLETS: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\s*[-*•]\s+(.+)$"));
static EM_SPACE: LazyLock<Regex> = LazyLock::new(|| re(r"\s*—\s*"));
static CF_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\p{Cf}"));

pub const CHECKS: [&str; 5] = ["BURSTINESS", "SPECIFICITY", "SLOP DENSITY", "FINGERPRINT", "VOICE"];

fn scale(value: f64, human: f64, machine: f64) -> f64 {
    if human == machine {
        return 50.0;
    }
    clamp((value - machine) / (human - machine) * 100.0)
}

fn sentences(text: &str) -> Vec<String> {
    findall(&SENT_RE, text)
        .into_iter()
        .filter(|s| split_count(s) > 2)
        .map(|s| s.trim().to_string())
        .collect()
}

fn words(text: &str) -> usize {
    count(&WORD_RE, text)
}

fn check_burstiness(text: &str) -> (f64, String) {
    let lens: Vec<f64> = sentences(text).iter().map(|s| split_count(s) as f64).collect();
    if lens.len() < 4 {
        return (50.0, "too short to judge".into());
    }
    let m = mean(&lens);
    let cv = if m != 0.0 { pstdev(&lens) / m } else { 0.0 };
    (scale(cv, 0.70, 0.22), format!("variation {cv:.2} across {} sentences (want 0.55+)", lens.len()))
}

fn check_specificity(text: &str) -> (f64, String) {
    let w = words(text);
    if w < 25 {
        return (50.0, "too short to judge".into());
    }
    let per100 = 100.0 / w as f64;
    let propers: BTreeSet<String> = findall(&PROPER, text).into_iter().collect();
    let hits = count(&NUMBERS, text) + count(&NUMBER_WORDS, text) + propers.len();
    let density = hits as f64 * per100;
    (scale(density, 6.0, 0.5), format!("{hits} concrete markers, {density:.1} per 100 words (want 4+)"))
}

fn check_slop(text: &str, lex: &Value) -> (f64, String) {
    let w = words(text);
    if w == 0 {
        return (50.0, "empty".into());
    }
    let (mut hits, mut found) = (0usize, Vec::<String>::new());
    let mut scan = text.to_string();
    let wl = lex["words"].as_array().unwrap();
    let pl = lex["phrases"].as_array().unwrap();
    for entry in sorted_entries(wl, pl) {
        let find = entry["find"].as_str().unwrap_or("");
        let pattern = re(&format!(r"(?i)\b{}\b", escape_spaces_flexible(find)));
        let n = count(&pattern, &scan);
        if n > 0 {
            hits += n;
            found.push(find.to_string());
            scan = sub(&pattern, &scan, |c| " ".repeat(clen(&c[0])));
        }
    }
    let density = hits as f64 * 100.0 / w as f64;
    let mut detail = format!("{hits} stock terms, {density:.1} per 100 words");
    if !found.is_empty() {
        let mut sorted = found.clone();
        sorted.sort();
        detail += &format!(
            " ({}{})",
            sorted.iter().take(4).cloned().collect::<Vec<_>>().join(", "),
            if found.len() > 4 { ", ..." } else { "" }
        );
    }
    (scale(density, 0.0, 4.0), detail)
}

fn check_fingerprint(text: &str) -> (f64, String) {
    let invisible = count(&CF_RE, text);
    let em = text.matches('—').count();
    let curly = text.chars().filter(|c| "‘’“”".contains(*c)).count();
    let ellip = text.matches('…').count();
    let nbsp = text.chars().filter(|c| ['\u{00A0}', '\u{202F}', '\u{2009}'].contains(c)).count();
    let total = invisible * 4 + em * 2 + curly + ellip + nbsp;
    let per1k = total as f64 * 1000.0 / clen(text).max(1) as f64;
    (
        scale(per1k, 0.0, 12.0),
        format!("{invisible} invisible, {em} em dash, {curly} curly quote, {ellip} ellipsis, {nbsp} hard space"),
    )
}

fn check_voice(text: &str, lex: &Value) -> (f64, String) {
    let w = words(text);
    if w < 25 {
        return (50.0, "too short to judge".into());
    }
    let per100 = 100.0 / w as f64;
    let contractions = count(&CONTRACTIONS, text) as f64 * per100;
    let person = count(&PRONOUNS, text) as f64 * per100;
    let mut tells = 0usize;
    let mut names: Vec<String> = Vec::new();
    for st in lex["structures"].as_array().unwrap() {
        let Some(p) = try_re(&format!("(?m){}", st["regex"].as_str().unwrap_or(""))) else { continue };
        let n = count(&p, text);
        if n > 0 {
            tells += n;
            names.push(st["id"].as_str().unwrap_or("").to_string());
        }
    }
    let bullets: Vec<f64> = findall_g(&BULLETS, text, 1).iter().map(|b| split_count(b) as f64).collect();
    let uniform = bullets.len() >= 3 && pstdev(&bullets) < 1.6;
    let mut score = scale(contractions, 3.0, 0.0) * 0.35
        + scale(person, 8.0, 1.0) * 0.35
        + clamp(100.0 - tells as f64 * 22.0) * 0.30;
    if uniform {
        score -= 12.0;
        names.push("uniform-bullets".into());
    }
    let mut detail = format!(
        "{contractions:.1} contractions, {person:.1} personal pronouns per 100 words, {tells} structural tell(s)"
    );
    if !names.is_empty() {
        detail += &format!(" [{}]", names.join(", "));
    }
    (clamp(score), detail)
}

/// The text as a reader sees it: curly quotes straightened, ellipsis spelled
/// out, em dashes as commas. FINGERPRINT scores those, on the raw text.
fn plain(text: &str) -> String {
    let t: String = text
        .chars()
        .map(|c| match c {
            '‘' | '’' => '\'',
            '“' | '”' => '"',
            c => c,
        })
        .collect();
    sub_str(&EM_SPACE, &t.replace('…', "..."), ", ")
}

pub struct Detection {
    pub checks: Vec<(f64, String)>,
    pub overall: f64,
    pub verdict: &'static str,
}

pub fn run(text: &str, lex: &Value) -> Detection {
    let seen = spoken(&plain(text));
    let checks = vec![
        check_burstiness(&seen),
        check_specificity(&seen),
        check_slop(&seen, lex),
        check_fingerprint(text),
        check_voice(&seen, lex),
    ];
    let scores: Vec<f64> = checks.iter().map(|c| c.0).collect();
    let lo = min(&scores);
    let overall = mean(&scores) * 0.6 + lo * 0.4;
    let verdict = if overall >= 70.0 && lo >= 55.0 {
        "PASS"
    } else if overall >= 50.0 {
        "REVIEW"
    } else {
        "FLAGGED"
    };
    Detection { checks, overall, verdict }
}

/// JSON for one draft: checks, human_score, verdict (no "source").
pub fn report(text: &str, lex: &Value) -> Value {
    let d = run(text, lex);
    let mut checks = Map::new();
    for (i, c) in CHECKS.iter().enumerate() {
        checks.insert(c.to_string(), json!({"score": py_round(d.checks[i].0, 1), "detail": d.checks[i].1}));
    }
    json!({"checks": checks, "human_score": py_round(d.overall, 1), "verdict": d.verdict})
}

fn render(d: &Detection, label: Option<&str>) {
    let title = format!("AI DETECTION PANEL{}", label.map(|l| format!("  -  {l}")).unwrap_or_default());
    println!("\n{title}");
    println!("{}", "=".repeat(clen(&title).max(62)));
    for (i, name) in CHECKS.iter().enumerate() {
        let (score, detail) = &d.checks[i];
        println!("  {:<13} {} {:5.1}", name, bar(*score, 24), score);
        println!("  {:<13} {}", "", detail);
    }
    println!("{}", "-".repeat(62));
    println!("  {:<13} {} {:5.1}   {}", "HUMAN SCORE", bar(d.overall, 24), d.overall, d.verdict);
    if d.verdict != "PASS" {
        let mut w = 0;
        for i in 1..CHECKS.len() {
            if d.checks[i].0 < d.checks[w].0 {
                w = i;
            }
        }
        println!("\n  Weakest signal: {}. Fix that first.", CHECKS[w]);
    }
    println!();
}

pub fn main(input: &str, compare: Option<String>, as_json: bool, lexicon: Option<String>) -> i32 {
    let lex = load_lexicon(lexicon.as_deref());
    let mut targets = vec![(input.to_string(), read_input(input))];
    if let Some(c) = &compare {
        targets.push((c.clone(), read_input(c)));
    }

    let results: Vec<Detection> = targets.iter().map(|(_, t)| run(t, &lex)).collect();
    let payload: Vec<Value> = targets
        .iter()
        .zip(&results)
        .map(|((name, _), d)| {
            let mut checks = Map::new();
            for (i, c) in CHECKS.iter().enumerate() {
                checks.insert(c.to_string(), json!({"score": py_round(d.checks[i].0, 1), "detail": d.checks[i].1}));
            }
            json!({"source": name, "checks": checks, "human_score": py_round(d.overall, 1), "verdict": d.verdict})
        })
        .collect();

    if as_json {
        let v = if compare.is_some() { Value::Array(payload) } else { payload[0].clone() };
        println!("{}", dumps_ascii(&v));
        return 0;
    }

    for ((name, _), d) in targets.iter().zip(&results) {
        let label = compare.as_ref().map(|_| {
            std::path::Path::new(name).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
        });
        render(d, label.as_deref());
    }
    if compare.is_some() {
        let (a, b) = (&payload[0], &payload[1]);
        let (sa, sb) = (a["human_score"].as_f64().unwrap(), b["human_score"].as_f64().unwrap());
        println!(
            "  {sa:.1} {}  ->  {sb:.1} {}   ({:+.1})\n",
            a["verdict"].as_str().unwrap(),
            b["verdict"].as_str().unwrap(),
            sb - sa
        );
    }
    if payload.last().unwrap()["verdict"] == "PASS" {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slop_heavy_draft_scores_low() {
        let lex = load_lexicon(None);
        let slop = "In today's fast-paced world, it's important to delve into the ever-evolving landscape. \
                    Moreover, we must leverage synergy to unlock seamless value. Furthermore, this robust \
                    approach will elevate your journey. In conclusion, embrace the transformative power of innovation.";
        let d = run(slop, &lex);
        assert!(d.checks[2].0 < 50.0, "{:?}", d.checks[2]);
        assert_ne!(d.verdict, "PASS");
    }

    #[test]
    fn fingerprint_counts_special_characters() {
        let (score, detail) = check_fingerprint("It’s here — finally…\u{200B}");
        assert!(score < 100.0);
        assert!(detail.starts_with("1 invisible, 1 em dash, 1 curly quote, 1 ellipsis"), "{detail}");
    }
}

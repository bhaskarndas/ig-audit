//! hookscore: score the first line of a Reel on five properties strong hooks
//! share, and rank a batch against each other. Port of hookscore.py.
//!
//! Not a view predictor. The original was tested on 74 real hooks: AUC 0.83
//! for real vs deliberately bad hooks, 0.56 for a creator's hits vs misses.

use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

const NAME: &str = r"[A-Z][a-z](?:[a-z]+|[a-z]*[A-Z][A-Za-z]*)";
const NUMBER: &str = r"\$\s?\d[\d,]*(?:\.\d+)?|\b\d[\d,]*(?:\.\d+)?\s?(?:%|k\b|x\b|hrs?\b|hours?\b|mins?\b|minutes?\b|days?\b|weeks?\b|months?\b|years?\b)?";

static WORD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9$%'’-]+"));
static DIGIT_COMMA: LazyLock<Regex> = LazyLock::new(|| re(r"(?<=\d),(?=\d)"));
static NUMBER_RE: LazyLock<Regex> = LazyLock::new(|| re(&format!("(?i){NUMBER}")));
static NUMBER_AT_START: LazyLock<Regex> = LazyLock::new(|| re(&format!("(?i)^(?:{NUMBER})")));
// (?<!^) in Python, without MULTILINE: anywhere but position 0.
static PROPER_RE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?<=[\s\S])\b{NAME}\b")));
static NAME_RE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{NAME}(?:['’]s)?$")));
static REVEAL_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^\s*(?:so,?\s+)?this is (?:the |my )?new\b"));
static PRICE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\$\s?\d"));
static YOU_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(you|your|you're|youre|yourself)\b"));
static FIRST_PERSON_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(i|my|me|we|our)\b"));

const SPOKEN_NUMBERS: &[&str] = &[
    "zero", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty",
    "ninety", "hundred", "thousand", "million", "billion", "dozen", "half", "twice", "triple",
];
const MONEY_WORDS: &[&str] = &[
    "dollars", "dollar", "bucks", "grand", "percent", "cents", "millionaire", "billionaire",
    "revenue", "profit", "salary", "rent",
];
const STAKES: &[&str] = &[
    "stop", "never", "wrong", "mistake", "mistakes", "lost", "lose", "losing", "cost", "costs",
    "broke", "broken", "failed", "failure", "fail", "nobody", "no", "not", "don't", "dont",
    "doesn't", "didn't", "can't", "won't", "quit", "quitting", "fired", "deleted", "delete",
    "killed", "kills", "kill", "replaced", "replaces", "cut", "beat", "free", "paid", "charged",
    "hired", "saved", "first", "banned", "illegal", "worst", "hate", "hated", "wasted", "waste",
    "scam", "lie", "lied", "lying", "truth", "secret", "hidden", "stole", "stolen", "before",
    "until", "instead", "but", "except", "unless", "problem", "risk", "danger", "warning",
    "regret", "wish", "should", "shouldn't", "still", "already", "only", "without", "versus",
    "vs", "actually",
];
const WEAK_OPENERS: &[&str] = &[
    "so", "ok", "okay", "hey", "hi", "hello", "guys", "yo", "alright", "welcome", "today",
    "basically", "honestly", "look", "listen", "um", "just", "let", "lets", "let's", "i wanted",
    "i want", "one of", "have you", "did you", "do you", "are you", "in this", "in today",
    "the thing", "a lot", "there is", "there are", "this is", "it is", "as a", "when it",
    "if you've", "you know",
];
const IMPERATIVES: &[&str] = &[
    "stop", "steal", "copy", "delete", "try", "watch", "read", "save", "use", "build", "make",
    "write", "send", "take", "start", "quit", "never", "always", "don't", "dont", "do", "put",
    "run", "check",
];

static DEALBREAKERS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (re(r"(?i)^\s*(?:stop scrolling|don'?t scroll)"),
         "Opens with \"stop scrolling\". Asking for attention proves you have not earned it."),
        (re(r"(?i)\b(?:in (?:this|today'?s) (?:video|reel)|i'?m going to show you|i'?ll show you how)\b"),
         "Video preamble. Delete it and open on the payoff."),
        (re(r"(?i)^\s*(?:hey |hi |what'?s up |welcome )"),
         "Greeting. Nobody came to the feed to be greeted."),
        (re(r"(?:^|\s)#\w+"),
         "Hashtag in the hook. Hashtags belong at the bottom of the caption, if anywhere."),
        (re(r"[\x{1F300}-\x{1FAFF}\x{2600}-\x{27BF}]"),
         "Emoji in the hook. On-screen text at hook size has room for words or for an emoji, not both."),
    ]
});

pub const CHECKS: [&str; 5] = ["LENGTH", "SPECIFICITY", "STAKES", "FRONTLOAD", "ADDRESS"];

fn words(text: &str) -> Vec<String> {
    findall(&WORD_RE, &sub_str(&DIGIT_COMMA, text, ""))
}

fn low_words(text: &str) -> Vec<String> {
    words(text).iter().map(|w| strip_chars(&w.to_lowercase(), &['\'', '’'])).collect()
}

fn check_length(text: &str) -> (f64, String) {
    let n = words(text).len() as i64;
    let secs = n as f64 / 2.75;
    let chars = clen(text.trim());
    let mut score = if (5..=12).contains(&n) {
        100.0
    } else if n < 5 {
        clamp(100.0 - (5 - n) as f64 * 20.0)
    } else {
        clamp(100.0 - (n - 12) as f64 * 11.0)
    };
    if chars > 60 {
        score -= 12.0;
    }
    (clamp(score), format!("{n} words, {chars} chars, ~{secs:.1}s spoken (want 5-12 words)"))
}

fn check_specificity(text: &str) -> (f64, String) {
    let nums: Vec<String> = findall(&NUMBER_RE, text)
        .into_iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    let propers: BTreeSet<String> = findall(&PROPER_RE, text).into_iter().collect();
    let spoken: Vec<String> = low_words(text)
        .into_iter()
        .filter(|w| SPOKEN_NUMBERS.contains(&w.as_str()) || MONEY_WORDS.contains(&w.as_str()))
        .collect();
    let hits = nums.len() + propers.len() + spoken.len();
    let score = if hits == 0 { 15.0 } else { clamp(45.0 + hits as f64 * 30.0) };
    let mut found: Vec<String> = nums.iter().take(2).cloned().collect();
    found.extend(propers.iter().take(2).cloned());
    found.extend(spoken.iter().take(2).cloned());
    let found = found.join(", ");
    let detail = format!("{hits} concrete marker(s)")
        + &if !found.is_empty() {
            format!(": {found}")
        } else {
            " - no number, no name, nothing checkable".to_string()
        };
    (score, detail)
}

fn check_stakes(text: &str) -> (f64, String) {
    let hits: BTreeSet<String> =
        low_words(text).into_iter().filter(|x| STAKES.contains(&x.as_str())).collect();
    let mut markers: Vec<String> = hits.into_iter().collect();
    if is_match(&PRICE_RE, text) {
        markers.push("a price".into());
    }
    let n = markers.len();
    let score = match n {
        0 => 20.0,
        1 => 70.0,
        _ => 100.0,
    };
    let detail = format!("{n} tension marker(s)")
        + &if !markers.is_empty() {
            format!(": {}", markers.iter().take(4).cloned().collect::<Vec<_>>().join(", "))
        } else {
            " - nothing is at stake in this line".to_string()
        };
    (clamp(score), detail)
}

fn check_frontload(text: &str) -> (f64, String) {
    let w = words(text);
    if w.is_empty() {
        return (0.0, "empty".into());
    }
    let low: Vec<String> = w.iter().map(|x| strip_chars(&x.to_lowercase(), &['\'', '’'])).collect();
    let opener = low.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    let mut penalty = 0.0;
    let mut hit_opener: Option<&str> = None;
    for weak in WEAK_OPENERS {
        // Same test as the original, prefix match included ("something"
        // starts with "so").
        if opener.starts_with(weak) || low[0] == *weak {
            if *weak == "this is" && is_match(&REVEAL_RE, text) {
                continue;
            }
            penalty = 30.0;
            hit_opener = Some(weak);
            break;
        }
    }
    let mut payload: Option<usize> = None;
    for (i, token) in low.iter().enumerate() {
        let t = token.as_str();
        if STAKES.contains(&t)
            || SPOKEN_NUMBERS.contains(&t)
            || MONEY_WORDS.contains(&t)
            || first_match_start(&NUMBER_AT_START, &w[i])
            || (i > 0 && is_match(&NAME_RE, &w[i]))
        {
            payload = Some(i);
            break;
        }
    }
    let (base, where_) = match payload {
        None => (30.0, "no payload word anywhere in the line".to_string()),
        Some(p) if p <= 3 => (100.0, format!("payload at word {}", p + 1)),
        Some(p) if p <= 6 => (70.0, format!("payload at word {}, could move forward", p + 1)),
        Some(p) => (40.0, format!("payload at word {}, too late", p + 1)),
    };
    let detail = where_
        + &hit_opener.map(|h| format!("; weak opener \"{h}\"")).unwrap_or_default();
    (clamp(base - penalty), detail)
}

fn check_address(text: &str) -> (f64, String) {
    let low = text.to_lowercase();
    let w = low_words(text);
    if is_match(&YOU_RE, &low) {
        return (100.0, "speaks to the viewer".into());
    }
    if !w.is_empty() && IMPERATIVES.contains(&w[0].as_str()) {
        return (90.0, format!("imperative opener (\"{}\")", w[0]));
    }
    if is_match(&FIRST_PERSON_RE, &low) {
        return (70.0, "first person, no viewer named".into());
    }
    (35.0, "third person, nobody in the room".into())
}

pub struct HookResult {
    pub checks: Vec<(f64, String)>, // in CHECKS order
    pub overall: f64,
    pub verdict: &'static str,
    pub flags: Vec<&'static str>,
}

impl HookResult {
    pub fn weakest(&self) -> usize {
        let mut best = 0;
        for i in 1..CHECKS.len() {
            if self.checks[i].0 < self.checks[best].0 {
                best = i;
            }
        }
        best
    }
}

pub fn run(text: &str) -> HookResult {
    let checks = vec![
        check_length(text),
        check_specificity(text),
        check_stakes(text),
        check_frontload(text),
        check_address(text),
    ];
    let flags: Vec<&'static str> =
        DEALBREAKERS.iter().filter(|(p, _)| is_match(p, text)).map(|(_, m)| *m).collect();
    let scores: Vec<f64> = checks.iter().map(|c| c.0).collect();
    let lo = min(&scores);
    let overall = clamp(mean(&scores) * 0.6 + lo * 0.4 - flags.len() as f64 * 15.0);
    let verdict = if overall >= 70.0 && lo >= 55.0 && flags.is_empty() {
        "STRONG"
    } else if overall >= 50.0 {
        "OK"
    } else {
        "WEAK"
    };
    HookResult { checks, overall, verdict, flags }
}

fn render_one(text: &str, r: &HookResult) {
    println!("\nHOOK SCORE");
    println!("{}", "=".repeat(62));
    println!("  \"{}\"\n", text.trim());
    for (i, name) in CHECKS.iter().enumerate() {
        let (score, detail) = &r.checks[i];
        println!("  {:<13} {} {:5.1}", name, bar(*score, 24), score);
        println!("  {:<13} {}", "", detail);
    }
    println!("{}", "-".repeat(62));
    println!("  {:<13} {} {:5.1}   {}", "HOOK SCORE", bar(r.overall, 24), r.overall, r.verdict);
    for f in &r.flags {
        println!("\n  DEALBREAKER  {f}");
    }
    if r.verdict != "STRONG" {
        println!("\n  Weakest property: {}. Fix that one and re-run.", CHECKS[r.weakest()]);
    }
    println!();
}

pub fn main(input: &str, hook: Option<String>, as_json: bool) -> i32 {
    let lines: Vec<String> = match hook.filter(|h| !h.is_empty()) {
        Some(h) => vec![h],
        None => read_input(input)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
    };
    if lines.is_empty() {
        eprintln!("nothing to score");
        return 2;
    }

    let results: Vec<HookResult> = lines.iter().map(|l| run(l)).collect();
    let payload = payload(&lines);

    if as_json {
        let v = if payload.len() > 1 { Value::Array(payload) } else { payload[0].clone() };
        println!("{}", dumps(&v));
        return 0;
    }

    if payload.len() == 1 {
        render_one(&lines[0], &results[0]);
    } else {
        render_table(&payload);
    }

    let best = payload.iter().map(|p| p["score"].as_f64().unwrap()).fold(f64::MIN, f64::max);
    if best >= 70.0 {
        0
    } else {
        1
    }
}

/// One JSON object per hook, in input order: hook, checks, weakest, flags, score, verdict.
pub fn payload(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| (line, run(line)))
        .map(|(line, r)| {
            let mut checks = Map::new();
            for (i, name) in CHECKS.iter().enumerate() {
                checks.insert(
                    name.to_string(),
                    json!({"score": py_round(r.checks[i].0, 1), "detail": r.checks[i].1}),
                );
            }
            json!({
                "hook": line,
                "checks": checks,
                "weakest": CHECKS[r.weakest()],
                "flags": r.flags,
                "score": py_round(r.overall, 1),
                "verdict": r.verdict,
            })
        })
        .collect()
}

fn render_table(payload: &[Value]) {
    {
        let mut rows = payload.to_vec();
        rows.sort_by(|a, b| {
            b["score"].as_f64().unwrap().partial_cmp(&a["score"].as_f64().unwrap()).unwrap()
        });
        println!("\nHOOK RANKING\n{}", "=".repeat(78));
        for (i, r) in rows.iter().enumerate() {
            let mark = if i == 0 { "->" } else { "  " };
            let h = r["hook"].as_str().unwrap();
            let hook = if clen(h) <= 62 { h.to_string() } else { ctake(h, 59) + "..." };
            println!(
                "{} {:5.1} {:<7} {}",
                mark,
                r["score"].as_f64().unwrap(),
                r["verdict"].as_str().unwrap(),
                hook
            );
            let weakest = r["weakest"].as_str().unwrap();
            println!(
                "        weakest: {} ({:.0})",
                weakest,
                r["checks"][weakest]["score"].as_f64().unwrap()
            );
            for f in r["flags"].as_array().unwrap() {
                println!("        dealbreaker: {}", f.as_str().unwrap());
            }
        }
        println!("\nShoot the top one. If the top one is under 50, none of these are the hook.\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_hook_from_the_original_docs() {
        let r = run("I lost $18,000 on one missing contract.");
        // 7 words, a price, "lost", first person.
        assert_eq!(r.checks[0].0, 100.0);
        assert!(r.checks[1].0 >= 75.0, "{:?}", r.checks[1]);
        assert_eq!(r.checks[2].0, 100.0);
        assert_eq!(r.checks[4].0, 70.0);
        assert!(r.flags.is_empty());
    }

    #[test]
    fn greeting_is_a_dealbreaker() {
        let r = run("Hey guys, welcome back to my channel");
        assert!(r.flags.iter().any(|f| f.starts_with("Greeting")));
        assert_eq!(r.verdict, "WEAK");
        assert!(r.checks[3].1.contains("weak opener \"hey\""));
    }

    #[test]
    fn proper_names_skip_the_first_word() {
        assert!(findall(&PROPER_RE, "Claude beat ChatGPT").contains(&"ChatGPT".to_string()));
        assert!(!findall(&PROPER_RE, "Claude beat ChatGPT").contains(&"Claude".to_string()));
    }
}

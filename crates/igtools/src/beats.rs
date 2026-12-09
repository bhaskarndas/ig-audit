//! beats: turn a Reel script into a timed beat sheet. Port of beats.py.
//! Timings are an estimate from word count at a words-per-minute rate.

use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

static WORD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9$%'’-]+"));
static DIGIT_COMMA: LazyLock<Regex> = LazyLock::new(|| re(r"(?<=\d),(?=\d)"));
static SENT_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[^.!?]+[.!?]*"));
// (?<!^) under MULTILINE: not at the start of a line.
pub static CONCRETE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\$\s?\d|\b\d[\d,.]*\b|(?<=[^\n])\b[A-Z][a-z](?:[a-z]+|[a-z]*[A-Z][A-Za-z]*)\b")
});
static PRETTY_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(\d)(?=(\d{3})+$)"));

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "if", "of", "to", "in", "on", "for", "with", "that",
    "this", "it", "is", "are", "was", "were", "be", "been", "you", "your", "i", "my", "me", "we",
    "our", "they", "them", "he", "she", "so", "just", "not", "no", "do", "did", "does", "have",
    "has", "had", "will", "can", "at", "as", "by", "from", "out", "up", "off", "one", "all",
];

const HOOK_WINDOW: f64 = 3.0;
const MAX_BEAT: f64 = 4.0;
const ABSTRACT_RUN: usize = 3;

fn words(text: &str) -> Vec<String> {
    findall(&WORD_RE, &sub_str(&DIGIT_COMMA, text, ""))
}

fn pretty(token: &str) -> String {
    sub(&PRETTY_RE, token, |c| format!("{},", &c[1]))
}

fn tc(seconds: f64) -> String {
    let m = (seconds / 60.0).floor();
    let s = seconds - m * 60.0;
    format!("{}:{:04.1}", m as i64, s)
}

fn split_beats(raw: &str, wps: f64) -> Vec<String> {
    let mut beats = Vec::new();
    for line in raw.split('\n').map(|l| l.trim()) {
        if line.is_empty() {
            continue;
        }
        if words(line).len() as f64 / wps <= MAX_BEAT * 1.5 {
            beats.push(line.to_string());
            continue;
        }
        let parts: Vec<String> = findall(&SENT_RE, line)
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        let mut buf = String::new();
        for part in parts {
            let candidate = format!("{buf} {part}").trim().to_string();
            if !buf.is_empty() && words(&candidate).len() as f64 / wps > MAX_BEAT {
                beats.push(std::mem::replace(&mut buf, part));
            } else {
                buf = candidate;
            }
        }
        if !buf.is_empty() {
            beats.push(buf);
        }
    }
    beats
}

struct Row {
    n: usize,
    start: f64,
    dur: f64,
    words: usize,
    text: String,
    concrete: usize,
    label: String,
    flags: Vec<String>,
}

pub fn analyse(raw: &str, wpm: PyNum, target: Option<f64>) -> Option<Value> {
    let wps = wpm.f() / 60.0;
    let beats = split_beats(raw, wps);
    if beats.is_empty() {
        return None;
    }

    let mut rows = Vec::new();
    let mut clock = 0.0;
    for (i, text) in beats.into_iter().enumerate() {
        let n = words(&text).len();
        let dur = n as f64 / wps;
        rows.push(Row {
            n: i + 1,
            start: py_round(clock, 2),
            dur: py_round(dur, 2),
            words: n,
            concrete: count(&CONCRETE_RE, &text),
            text,
            label: String::new(),
            flags: vec![],
        });
        clock += dur;
    }
    let total = clock;

    for r in rows.iter_mut() {
        if r.n == 1 || r.start + r.dur <= HOOK_WINDOW {
            r.label = "HOOK".into();
        }
    }
    let last = rows.len() - 1;
    rows[last].label = if rows[last].label != "HOOK" { "CTA".into() } else { "HOOK/CTA".into() };
    let half = total / 2.0;
    for r in rows.iter_mut() {
        if r.label.is_empty() && r.start <= half && half < r.start + r.dur {
            r.label = "MID".into();
        }
    }

    let mut notes: Vec<String> = Vec::new();
    if rows[0].dur > HOOK_WINDOW {
        let d = rows[0].dur;
        rows[0].flags.push(format!("hook runs {d:.1}s, past the {HOOK_WINDOW:.0}s mark"));
        notes.push(format!(
            "Beat 1 takes {d:.1}s to say. Cut it to {} words or fewer, or the hook lands after \
             the decision has been made.",
            (HOOK_WINDOW * wps) as i64
        ));
    }
    if rows[0].concrete == 0 {
        notes.push(
            "Beat 1 has no number and no name in it. Hooks without something checkable are the \
             ones that get scrolled."
                .into(),
        );
    }

    for r in rows.iter_mut() {
        if r.dur > MAX_BEAT {
            r.flags.push(format!("{:.1}s on one beat", r.dur));
        }
    }
    let long_beats: Vec<String> =
        rows.iter().filter(|r| r.dur > MAX_BEAT).map(|r| r.n.to_string()).collect();
    if !long_beats.is_empty() {
        notes.push(format!(
            "Beat(s) {} run past {MAX_BEAT:.0}s. Either split the line or change what is on \
             screen inside it. A static frame is where people leave.",
            long_beats.join(", ")
        ));
    }

    let (mut run, mut start): (usize, Option<usize>) = (0, None);
    for r in &rows {
        if r.concrete == 0 {
            run += 1;
            start = start.or(Some(r.n));
            if run == ABSTRACT_RUN {
                notes.push(format!(
                    "Beats {}-{} have nothing concrete in them. Put a number, a name or a price \
                     in one of them.",
                    start.unwrap(),
                    r.n
                ));
            }
        } else {
            run = 0;
            start = None;
        }
    }

    let keyset = |t: &str| -> BTreeSet<String> {
        words(t)
            .into_iter()
            .map(|w| w.to_lowercase())
            .filter(|w| !STOPWORDS.contains(&w.as_str()))
            .collect()
    };
    let first = keyset(&rows[0].text);
    let lastset = keyset(&rows[last].text);
    let mut lp: Vec<String> = first.intersection(&lastset).map(|w| pretty(w)).collect();
    lp.sort();
    if !lp.is_empty() {
        notes.push(format!(
            "Loops: the last beat repeats \"{}\" from the hook. Second watches are free reach.",
            lp.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        ));
    } else {
        notes.push(
            "No loop. The last beat shares no word with the hook, so the video ends flat. \
             Echoing one word from beat 1 is the cheapest replay you get."
                .into(),
        );
    }

    if let Some(t) = target.filter(|t| *t != 0.0) {
        let delta = total - t;
        if delta.abs() <= t * 0.1 {
            notes.push(format!("Length is on target ({total:.1}s against {}s).", py_repr(t)));
        } else if delta > 0.0 {
            notes.push(format!("{delta:.1}s over target. Cut about {} words.", (delta * wps) as i64));
        } else {
            notes.push(format!(
                "{:.1}s under target. Either add {} words or shoot it short. Short is usually right.",
                -delta,
                (-delta * wps) as i64
            ));
        }
    }

    let beats_json: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "n": r.n, "start": r.start, "dur": r.dur, "words": r.words, "text": r.text,
                "concrete": r.concrete, "label": r.label, "flags": r.flags,
            })
        })
        .collect();
    Some(json!({
        "wpm": wpm.json(),
        "target": target,
        "total_seconds": py_round(total, 1),
        "total_words": rows.iter().map(|r| r.words).sum::<usize>(),
        "beats": beats_json,
        "notes": notes,
    }))
}

fn render(a: &Value, wpm: PyNum) {
    let target = a["target"].as_f64();
    let head = format!(
        "BEAT SHEET  ·  {} words  ·  ~{:.1}s at {} wpm",
        a["total_words"],
        a["total_seconds"].as_f64().unwrap(),
        wpm.repr()
    ) + &target.filter(|t| *t != 0.0).map(|t| format!("  ·  target {}s", py_repr(t))).unwrap_or_default();
    let rule = clen(&head).max(72);
    println!("\n{head}");
    println!("{}", "=".repeat(rule));
    for r in a["beats"].as_array().unwrap() {
        let label = r["label"].as_str().unwrap();
        let label = if label.is_empty() { " ".repeat(8) } else { format!("{label:<8}") };
        println!(
            "  {}  {:4.1}s  {}{}",
            tc(r["start"].as_f64().unwrap()),
            r["dur"].as_f64().unwrap(),
            label,
            r["text"].as_str().unwrap()
        );
        for f in r["flags"].as_array().unwrap() {
            println!("  {:>6}  {:>5}  {:<8}^ {}", "", "", "", f.as_str().unwrap());
        }
    }
    println!("{}", "-".repeat(rule));
    for n in a["notes"].as_array().unwrap() {
        println!("  - {}", n.as_str().unwrap());
    }
    println!();
}

pub fn main(input: &str, wpm: Option<f64>, target: Option<f64>, as_json: bool) -> i32 {
    let raw = read_input(input);
    // argparse leaves the default as the int 165; a value on the command line is a float.
    let wpm = wpm.map(PyNum::Float).unwrap_or(PyNum::Int(165));
    let Some(a) = analyse(&raw, wpm, target) else {
        eprintln!("empty script");
        return 2;
    };
    if as_json {
        println!("{}", dumps(&a));
    } else {
        render(&a, wpm);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecodes() {
        assert_eq!(tc(0.0), "0:00.0");
        assert_eq!(tc(65.25), "1:05.2");
    }

    #[test]
    fn sheet_labels_and_loop() {
        let s = "I lost $18,000 on one contract.\nHere is the clause that cost me.\nRead it.\nNow read yours.\nCheck the $18,000 line today.";
        let a = analyse(s, PyNum::Int(165), Some(30.0)).unwrap();
        let beats = a["beats"].as_array().unwrap();
        assert_eq!(beats[0]["label"], "HOOK");
        assert_eq!(beats.last().unwrap()["label"], "CTA");
        let notes: Vec<&str> = a["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert!(notes.iter().any(|n| n.starts_with("Loops:") && n.contains("$18,000")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("under target")));
    }
}

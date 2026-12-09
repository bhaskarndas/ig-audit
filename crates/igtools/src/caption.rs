//! caption: lint an Instagram caption and show what the feed shows before
//! "... more". Port of caption.py. The 125-character cut is an approximation.

use crate::beats::CONCRETE_RE;
use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

const LIMIT: usize = 2200;
pub const TRUNCATE: usize = 125;
const HASHTAG_LIMIT: usize = 5; // Instagram's cap per post since 18 Dec 2025.

static HASHTAG_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\s)(#[A-Za-z0-9_]+)"));
static MENTION_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\s)(@[A-Za-z0-9_.]+)"));
static LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)https?://\S+|\bwww\.\S+|\b[a-z0-9-]+\.(?:com|co|io|net|org|ai|app)/\S*")
});
static EMOJI_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"[\x{1F300}-\x{1FAFF}\x{2600}-\x{27BF}\x{2190}-\x{21FF}\x{FE0F}]"));

static ASKS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (re(r#"(?i)\bcomment (?:the word |")?[A-Z0-9]{2,}\b"#), "comment a keyword"),
        (re(r"(?i)\b(?:dm|message) me\b"), "DM me"),
        (re(r"(?i)\bsave (?:this|it)\b"), "save this"),
        (re(r"(?i)\bshare (?:this|it)\b"), "share this"),
        (re(r"(?i)\bfollow (?:me|for)\b"), "follow"),
        (re(r"(?i)\blink in (?:my )?bio\b"), "link in bio"),
        (re(r"(?i)\b(?:swipe|tap) (?:through|left|right|for|to)\b"), "swipe or tap"),
        (re(r"(?i)\btell me\b|\bwhat would you\b|\bwhich one\b"), "answer a question"),
    ]
});

const FILLER_TAGS: &[&str] = &[
    "#viral", "#fyp", "#explore", "#explorepage", "#foryou", "#foryoupage", "#trending",
    "#instagood", "#love", "#follow", "#like4like", "#reels", "#reelsinstagram", "#viralreels",
    "#instadaily",
];

// ---- Python textwrap.wrap(text, width) with its defaults -------------------

static WORDSEP: LazyLock<Regex> = LazyLock::new(|| {
    let ws = r"[\t\n\x0b\x0c\r ]";
    let nws = r"[^\t\n\x0b\x0c\r ]";
    let wp = r#"[\w!"'&.,?]"#;
    let lt = r"[^\d\W]";
    re(&format!(
        r"{ws}+|(?<={wp})-{{2,}}(?=\w)|{nws}+?(?:-(?:(?<={lt}{lt}-)|(?<={lt}-{lt}-))(?={lt}-?{lt})|(?={ws}|\z)|(?<={wp})(?=-{{2,}}\w))"
    ))
});

fn expand_tabs(s: &str) -> String {
    let mut out = String::new();
    let mut col = 0;
    for c in s.chars() {
        if c == '\t' {
            let n = 8 - col % 8;
            out.push_str(&" ".repeat(n));
            col += n;
        } else {
            out.push(c);
            col = if c == '\n' || c == '\r' { 0 } else { col + 1 };
        }
    }
    out
}

pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let text: String = expand_tabs(text)
        .chars()
        .map(|c| if "\t\n\x0b\x0c\r".contains(c) { ' ' } else { c })
        .collect();
    // re.split with a capturing group: the matches and the text between them.
    let mut chunks: Vec<String> = Vec::new();
    let mut last = 0;
    for m in WORDSEP.find_iter(&text).filter_map(|m| m.ok()) {
        if m.start() > last {
            chunks.push(text[last..m.start()].to_string());
        }
        chunks.push(m.as_str().to_string());
        last = m.end();
    }
    if last < text.len() {
        chunks.push(text[last..].to_string());
    }
    chunks.retain(|c| !c.is_empty());
    chunks.reverse();

    let blank = |s: &str| s.trim().is_empty();
    let mut lines: Vec<String> = Vec::new();
    while !chunks.is_empty() {
        let mut cur: Vec<String> = Vec::new();
        let mut cur_len = 0;
        if blank(chunks.last().unwrap()) && !lines.is_empty() {
            chunks.pop();
        }
        while let Some(c) = chunks.last() {
            let l = clen(c);
            if cur_len + l <= width {
                cur_len += l;
                cur.push(chunks.pop().unwrap());
            } else {
                break;
            }
        }
        if chunks.last().is_some_and(|c| clen(c) > width) {
            let space_left = if width < 1 { 1 } else { width - cur_len }.max(1);
            let chunk: Vec<char> = chunks.last().unwrap().chars().collect();
            let mut end = space_left;
            if chunk.len() > space_left {
                if let Some(h) = chunk[..space_left].iter().rposition(|c| *c == '-') {
                    if h > 0 && chunk[..h].iter().any(|c| *c != '-') {
                        end = h + 1;
                    }
                }
            }
            cur.push(chunk[..end].iter().collect());
            let rest: String = chunk[end..].iter().collect();
            *chunks.last_mut().unwrap() = rest;
            if chunks.last().unwrap().is_empty() {
                chunks.pop();
            }
        }
        if cur.last().is_some_and(|c| blank(c)) {
            cur.pop();
        }
        if !cur.is_empty() {
            lines.push(cur.concat());
        }
    }
    lines
}

// ---------------------------------------------------------------------------

pub fn analyse(text: &str, cut: usize, keywords: &[String]) -> Value {
    let stripped = text.trim_end().trim();
    let chars = clen(stripped);
    let first_line = stripped.split('\n').next().unwrap_or("").trim();
    let tags = findall_g(&HASHTAG_RE, stripped, 1);
    let mentions = findall_g(&MENTION_RE, stripped, 1);
    let links = findall(&LINK_RE, stripped);
    let emoji = count(&EMOJI_RE, stripped);
    let window = if chars <= cut { stripped.to_string() } else { ctake(stripped, cut) };
    let truncated = chars > cut;
    let asks: Vec<&str> = ASKS.iter().filter(|(p, _)| is_match(p, stripped)).map(|(_, n)| *n).collect();
    let filler: Vec<&String> = tags.iter().filter(|t| FILLER_TAGS.contains(&t.to_lowercase().as_str())).collect();
    let keywords: Vec<String> = keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();

    let mut checks: Vec<Value> = Vec::new();
    let mut add = |name: &str, status: &str, detail: String| {
        checks.push(json!({"check": name, "status": status, "detail": detail}));
    };

    add(
        "LENGTH",
        if chars > LIMIT { "FAIL" } else { "PASS" },
        format!("{chars} / {LIMIT} characters")
            + &if chars > LIMIT { format!(", {} over the limit", chars - LIMIT) } else { String::new() },
    );

    let fl = clen(first_line);
    if first_line.is_empty() {
        add("FIRST LINE", "FAIL", "the caption opens on a blank line".into());
    } else if first_line.starts_with('#') || first_line.starts_with('@') {
        add("FIRST LINE", "FAIL", "opens on a hashtag or a mention, which is the one position worth a sentence".into());
    } else if fl > cut {
        add("FIRST LINE", "WARN", format!(
            "{fl} characters, so it gets cut at {cut} mid-thought. Fine if the cut is a cliffhanger, bad if it is a subordinate clause"));
    } else {
        add("FIRST LINE", "PASS", format!("{fl} characters, lands whole"));
    }

    let concrete = count(&CONCRETE_RE, &window);
    add(
        "HOOK IS CONCRETE",
        if concrete > 0 { "PASS" } else { "WARN" },
        format!("{concrete} number(s) or name(s) in the visible window")
            + if concrete > 0 { "" } else { " - nothing checkable before the tap" },
    );

    if tags.len() > HASHTAG_LIMIT {
        add("HASHTAGS", "FAIL", format!(
            "{} tags, over Instagram's cap of {HASHTAG_LIMIT}. Tags past the fifth do not count and the block reads as old",
            tags.len()));
    } else if tags.len() == HASHTAG_LIMIT && !filler.is_empty() {
        add("HASHTAGS", "WARN", format!(
            "{} tags, at the cap, and {} of them generic. Spend the five on topics", tags.len(), filler.len()));
    } else if !filler.is_empty() {
        add("HASHTAGS", "WARN", format!(
            "{} tags, {} of them generic ({}). Those describe nothing",
            tags.len(), filler.len(),
            filler.iter().take(3).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    } else {
        add("HASHTAGS", "PASS", format!("{} tag(s)", tags.len())
            + &if tags.is_empty() { String::new() } else { format!(": {}", tags.join(" ")) });
    }

    if tags.is_empty() {
        add("TAG PLACEMENT", "PASS", "no tags to place".into());
    } else if tags.iter().any(|t| is_match(&re(&format!(r"(?:^|\s){}\b", escape(t))), &window)) {
        add("TAG PLACEMENT", "WARN", "a hashtag is inside the visible window, spending feed space on a label".into());
    } else {
        add("TAG PLACEMENT", "PASS", "tags are below the fold".into());
    }

    if links.is_empty() {
        add("LINKS", "PASS", "no dead links in the body".into());
    } else {
        add("LINKS", "WARN", format!(
            "{} link(s) in the caption, and captions are not clickable. Move it to the bio or the DM", links.len()));
    }

    match asks.len() {
        1 => add("ONE ASK", "PASS", format!("one call to action: {}", asks[0])),
        0 => add("ONE ASK", "WARN", "no call to action. Decide what this post is for".into()),
        n => add("ONE ASK", "WARN", format!("{n} asks ({}). Two asks is the same as none", asks.join(", "))),
    }

    let density = emoji as f64 * 100.0 / chars.max(1) as f64;
    add(
        "EMOJI",
        if density > 4.0 { "WARN" } else { "PASS" },
        format!("{emoji} emoji, {density:.1} per 100 characters")
            + if density > 4.0 { " - reads as decoration" } else { "" },
    );

    if !keywords.is_empty() {
        let low = stripped.to_lowercase();
        let wlow = window.to_lowercase();
        let found: Vec<&String> = keywords.iter().filter(|k| low.contains(&k.to_lowercase())).collect();
        let missing: Vec<&String> = keywords.iter().filter(|k| !low.contains(&k.to_lowercase())).collect();
        let in_window = found.iter().filter(|k| wlow.contains(&k.to_lowercase())).count();
        let status = if missing.is_empty() { "PASS" } else if !found.is_empty() { "WARN" } else { "FAIL" };
        add(
            "SEARCH TERMS",
            status,
            format!("{}/{} present", found.len(), keywords.len())
                + &if found.is_empty() { String::new() } else { format!(", {in_window} in the visible window") }
                + &if missing.is_empty() {
                    String::new()
                } else {
                    format!(". Missing: {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))
                },
        );
    }

    let fails = checks.iter().filter(|c| c["status"] == "FAIL").count();
    let warns = checks.iter().filter(|c| c["status"] == "WARN").count();
    let verdict = if fails > 0 { "FIX" } else if warns > 0 { "REVIEW" } else { "READY" };

    json!({
        "characters": chars, "limit": LIMIT, "truncate_at": cut,
        "visible": window, "truncated": truncated,
        "first_line_chars": fl,
        "hashtags": tags, "mentions": mentions, "links": links,
        "emoji": emoji, "asks": asks,
        "checks": checks, "verdict": verdict,
    })
}

fn render_box(window: &str, truncated: bool) {
    let width = 52;
    println!("\n  WHAT THE FEED SHOWS");
    println!("  +{}+", "-".repeat(width + 2));
    let mut lines: Vec<String> = Vec::new();
    for raw in window.split('\n') {
        let w = wrap(raw, width);
        if w.is_empty() {
            lines.push(String::new());
        } else {
            lines.extend(w);
        }
    }
    for line in lines.iter().take(8) {
        println!("  | {line:<width$} |");
    }
    let tail = if truncated { "... more" } else { "(whole caption fits)" };
    println!("  +{} {tail} +", "-".repeat(width + 2 - clen(tail) - 2));
}

fn render(a: &Value) {
    let head = format!(
        "CAPTION LINT  ·  {} / {} chars  ·  {} hashtags  ·  {} ask(s)",
        a["characters"], a["limit"],
        a["hashtags"].as_array().unwrap().len(),
        a["asks"].as_array().unwrap().len()
    );
    let rule = clen(&head).max(62);
    println!("\n{head}");
    println!("{}", "=".repeat(rule));
    render_box(a["visible"].as_str().unwrap(), a["truncated"].as_bool().unwrap());
    println!();
    for c in a["checks"].as_array().unwrap() {
        println!(
            "  {:<5} {:<17} {}",
            c["status"].as_str().unwrap(),
            c["check"].as_str().unwrap(),
            c["detail"].as_str().unwrap()
        );
    }
    println!("{}", "-".repeat(rule));
    println!("  VERDICT  {}\n", a["verdict"].as_str().unwrap());
}

pub fn main(input: &str, truncate: usize, keywords: &str, as_json: bool) -> i32 {
    let raw = read_input(input);
    let kws: Vec<String> = keywords.split(',').map(String::from).collect();
    let a = analyse(&raw, truncate, &kws);
    if as_json {
        println!("{}", dumps(&a));
    } else {
        render(&a);
    }
    if a["verdict"] == "READY" {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_matches_textwrap() {
        assert_eq!(wrap("", 10), Vec::<String>::new());
        assert_eq!(wrap("hello world foo", 11), vec!["hello world", "foo"]);
        assert_eq!(wrap("abcdefghijklmno", 5), vec!["abcde", "fghij", "klmno"]);
        assert_eq!(wrap("well-known thing", 7), vec!["well-", "known", "thing"]);
    }

    #[test]
    fn lint_flags_hashtag_opener_and_too_many_tags() {
        let a = analyse("#ad Look at this\n\n#a #b #c #d #e #f", TRUNCATE, &[]);
        let checks = a["checks"].as_array().unwrap();
        let get = |n: &str| checks.iter().find(|c| c["check"] == n).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!(get("FIRST LINE"), "FAIL");
        assert_eq!(get("HASHTAGS"), "FAIL");
        assert_eq!(a["verdict"], "FIX");
    }

    #[test]
    fn one_ask_and_keywords() {
        let a = analyse(
            "I sent 40 client proposals last month and 12 closed.\nComment PROPOSAL and I'll send the template.",
            TRUNCATE,
            &["client proposals".into(), "agency pricing".into()],
        );
        let checks = a["checks"].as_array().unwrap();
        let ask = checks.iter().find(|c| c["check"] == "ONE ASK").unwrap();
        assert_eq!(ask["status"], "PASS");
        let st = checks.iter().find(|c| c["check"] == "SEARCH TERMS").unwrap();
        assert_eq!(st["status"], "WARN");
    }
}

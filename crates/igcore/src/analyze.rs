//! Turn reports/deep/<user>.json into reports/deep/<user>.analysis.json:
//! per-post derived metrics + aggregates by format, hook style, CTA, weekday, hour,
//! hashtag lift and posting cadence. All arithmetic lives here so the written
//! analysis quotes numbers that code produced.

use anyhow::Result;
use chrono::{DateTime, Datelike, FixedOffset, Timelike};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, fs, path::Path};

fn f(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn hook_style(h: &str) -> &'static str {
    let l = h.to_lowercase();
    let first = l.split_whitespace().next().unwrap_or("");
    if l.contains('?') {
        "question"
    } else if l.starts_with("how ") || l.contains("how to") || l.starts_with("why ") || l.starts_with("what ") {
        "how/why explainer"
    } else if Regex::new(r"^\W*\d|\b\d+\s*(ways|tips|signs|reasons|mistakes|things|steps|minutes|days|%)").unwrap().is_match(&l) {
        "number/list"
    } else if ["i", "i'm", "i've", "my", "me", "when"].contains(&first) {
        "personal story"
    } else if l.contains("introducing") || l.contains("meet ") || l.contains("welcome") {
        "expert/guest intro"
    } else if l.contains("hallmark") || l.contains("physiology") || l.contains("#0") || l.contains("episode") || l.contains("part ") {
        "series episode"
    } else if l.contains("never") || l.contains("stop ") || l.contains("don't") || l.contains("myth") || l.contains("truth") || l.contains("secret") || l.contains("hidden") {
        "bold claim/contrarian"
    } else {
        "statement"
    }
}

fn cta_type(c: &str) -> &'static str {
    let l = c.to_lowercase();
    let checks: [(&str, &str); 7] = [
        (r"\bdm\b|direct message|message me", "DM"),
        (r"link in (my )?bio|bio link|click the link", "link"),
        (r"\bsave\b", "save"),
        (r"\bshare\b|send (this|it) to|tag (a|someone|your)", "share/tag"),
        (r"\bfollow\b", "follow"),
        (r"comment|tell me|let me know|drop a|reply|which one|what do you think", "comment"),
        (r"subscribe|join", "join"),
    ];
    for (re, name) in checks {
        if Regex::new(re).unwrap().is_match(&l) {
            return name;
        }
    }
    "none"
}

pub fn topic(caption: &str, hook: &str) -> &'static str {
    let rx = |p: &str| Regex::new(&format!("(?i){p}")).unwrap();
    if rx(r"introducing|\bdr\.? [A-Z]").is_match(hook) { return "expert intro"; }
    if rx(r"\bEMF\b|wi-?fi|electromagnetic|building biology|healthy home|your home|your bed|electrical signals").is_match(caption)
        || rx(r"\bhome\b|\bbed\b|radiation|wi-?fi").is_match(hook) { return "healthy home"; }
    if rx(r"tried|lats|bench|lunge|carry|yoga|pose|weights|side bend|shoulder|\bcore\b|workout|calisthenics|valsalva|push ?ups?|stretch|heavy lift").is_match(hook)
        || rx(r"my shoulder routine|core is something").is_match(caption) { return "movement demo"; }
    if rx(r"certified|course|done and dusted|harvard|^i started|^i am|speech|i'm angry|i am angry").is_match(hook) { return "personal milestone/story"; }
    if rx(r"\btea\b|dessert|breakfast|coffee|dining|beverage|tiramisu|chai").is_match(caption) { return "tea/food lifestyle"; }
    if rx(r"ag(e)?ing|\bage\b|cell|dna|glucose|cholesterol|inflammation|hallmark|protein|gene|telomere|longevity|hba1c|creatine|wearable|recover").is_match(caption) { return "longevity science"; }
    "personal/lifestyle"
}

fn verdict(p: &Value, med_reach: f64, reel_skip: f64, fmt_means: &BTreeMap<String, f64>, topic_means: &BTreeMap<String, f64>) -> (String, String, String) {
    let (mut good, mut bad, mut fix): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    let r = f(&p["reach"]).unwrap_or(0.0);
    let fmt = p["format"].as_str().unwrap_or("");
    let topic = p["topic"].as_str().unwrap_or("");
    let hook = p["hook"].as_str().unwrap_or("");
    let skip = f(&p["skip_rate"]);
    let (sh, sv, cm) = (f(&p["shares"]).unwrap_or(0.0), f(&p["saves"]).unwrap_or(0.0), f(&p["comments"]).unwrap_or(0.0));
    let tm = topic_means.get(topic).copied().unwrap_or(0.0);
    if med_reach > 0.0 && r >= 1.5 * med_reach { good.push(format!("Reach {r:.0} = {:.1}× your median ({med_reach:.0})", r / med_reach)); }
    if let Some(s) = skip { if s <= reel_skip - 8.0 { good.push(format!("Hook held: {s:.0}% skipped vs {reel_skip:.0}% avg")); } }
    if sh >= 2.0 || sv >= 1.0 { good.push(format!("{sh:.0} shares, {sv:.0} saves")); }
    if cm >= 2.0 { good.push(format!("{cm:.0} comments")); }
    if topic == "movement demo" { good.push(format!("You on camera doing a movement: this topic averages {tm:.0} reach")); }
    if topic == "expert intro" { good.push("Featuring a named expert borrowed their audience".into()); }
    if med_reach > 0.0 && r <= 0.6 * med_reach { bad.push(format!("Reach {r:.0}, well under your median ({med_reach:.0})")); }
    if let Some(s) = skip { if s >= reel_skip + 6.0 { bad.push(format!("{s:.0}% skipped in the first seconds (avg {reel_skip:.0}%)")); } }
    if fmt == "Carousel" { bad.push(format!("Carousels average {:.0} reach on this account — mostly shown to existing followers", fmt_means.get("Carousel").copied().unwrap_or(0.0))); }
    if p["cta"] == "save" && sv == 0.0 { bad.push("Asked for saves, got none".into()); }
    if p["cta"] == "none" { bad.push("No call to action".into()); }
    if hook.chars().count() > 90 { bad.push(format!("Opening line is {} characters — too long to land in 2 seconds", hook.chars().count())); }
    if hook.is_empty() { bad.push("No caption hook".into()); }
    match (topic, fmt) {
        ("longevity science", "Reel") => fix.push("Open on you doing a movement, then give the science (e.g. 'This 10-second test shows how fast you're ageing')".into()),
        ("longevity science", _) => fix.push("Rework as a 20–30 s Reel with you on camera; keep carousels for save-worthy checklists".into()),
        ("healthy home", _) => fix.push("Show a real room + a meter/test result in the first 2 seconds, with you on camera".into()),
        ("tea/food lifestyle", _) => fix.push("Off-niche for the new direction: tie it to home/air/water health or move it to Stories".into()),
        ("personal/lifestyle", _) => fix.push("Link the moment to your niche in the first line, or keep it for Stories".into()),
        ("movement demo", _) => fix.push("Repeat the format; add one longevity 'why' line on screen and a follow CTA".into()),
        _ => {}
    }
    if hook.chars().count() > 90 { fix.push("Cut the opening to under 8 words".into()); }
    if p["cta"] == "none" { fix.push("End with one CTA: 'Follow for part 2' or 'Send this to someone who…'".into()); }
    if let Some(h) = p["hour_ist"].as_u64() { if (17..21).contains(&h) && fmt == "Reel" { fix.push("Post Reels 10:00–14:00 IST — your evening Reels reach less".into()); } }
    let join = |v: Vec<String>| if v.is_empty() { "—".to_string() } else { v.into_iter().take(3).collect::<Vec<_>>().join("; ") };
    (join(good), join(bad), join(fix))
}

#[derive(Default)]
struct Agg {
    n: usize,
    reach: Vec<f64>,
    eng: Vec<f64>,
    shares_k: Vec<f64>,
    saves_k: Vec<f64>,
    watch: Vec<f64>,
    skip: Vec<f64>,
}

fn mean(v: &[f64]) -> Value {
    if v.is_empty() { Value::Null } else { json!((v.iter().sum::<f64>() / v.len() as f64 * 100.0).round() / 100.0) }
}
fn median(v: &[f64]) -> Value {
    if v.is_empty() { return Value::Null; }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let m = s.len() / 2;
    json!(if s.len() % 2 == 0 { (s[m - 1] + s[m]) / 2.0 } else { s[m] })
}

impl Agg {
    fn add(&mut self, p: &Value) {
        self.n += 1;
        if let Some(x) = f(&p["reach"]) { self.reach.push(x); }
        if let Some(x) = f(&p["eng_rate"]) { self.eng.push(x); }
        if let Some(x) = f(&p["shares_per_1k"]) { self.shares_k.push(x); }
        if let Some(x) = f(&p["saves_per_1k"]) { self.saves_k.push(x); }
        if let Some(x) = f(&p["avg_watch_s"]) { self.watch.push(x); }
        if let Some(x) = f(&p["skip_rate"]) { self.skip.push(x); }
    }
    fn out(&self) -> Value {
        json!({"n": self.n, "reach_mean": mean(&self.reach), "reach_median": median(&self.reach),
               "eng_rate_mean": mean(&self.eng), "shares_per_1k": mean(&self.shares_k), "saves_per_1k": mean(&self.saves_k),
               "avg_watch_s": mean(&self.watch), "skip_rate": mean(&self.skip),
               "note": if self.n < 5 { "n<5: direction only" } else { "" }})
    }
}

fn group<F: Fn(&Value) -> String>(posts: &[Value], key: F) -> Value {
    let mut m: BTreeMap<String, Agg> = BTreeMap::new();
    for p in posts {
        m.entry(key(p)).or_default().add(p);
    }
    Value::Object(m.into_iter().map(|(k, a)| (k, a.out())).collect::<Map<_, _>>())
}

pub fn analyze_file(path: &Path) -> Result<Value> {
    let d: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let ist = crate::ist();
    let mut posts: Vec<Value> = vec![];
    let mut raw: Vec<&Value> = d["posts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    raw.sort_by_key(|p| p["timestamp"].as_str().unwrap_or("").to_string());
    let mut prev: Option<DateTime<FixedOffset>> = None;
    for p in raw {
        let ts = DateTime::parse_from_str(p["timestamp"].as_str().unwrap_or(""), "%Y-%m-%dT%H:%M:%S%z").ok().map(|t| t.with_timezone(&ist));
        let i = &p["insights"];
        let reach = f(&i["reach"]);
        let per_k = |x: Option<f64>| match (x, reach) { (Some(x), Some(r)) if r > 0.0 => json!((x / r * 1000.0 * 10.0).round() / 10.0), _ => Value::Null };
        let eng = match (f(&i["total_interactions"]), reach) { (Some(t), Some(r)) if r > 0.0 => json!((t / r * 10000.0).round() / 10000.0), _ => Value::Null };
        let gap = match (ts, prev) { (Some(t), Some(pv)) => json!(((t - pv).num_minutes() as f64 / 1440.0 * 10.0).round() / 10.0), _ => Value::Null };
        if ts.is_some() { prev = ts; }
        let cap = p["caption"].as_str().unwrap_or("");
        let hook = p["hook_line"].as_str().unwrap_or("");
        posts.push(json!({
            "id": p["id"], "permalink": p["permalink"], "thumb_file": p["thumb_file"],
            "date": ts.map(|t| t.format("%Y-%m-%d").to_string()),
            "weekday": ts.map(|t| t.format("%a").to_string()), "weekday_n": ts.map(|t| t.weekday().num_days_from_monday()),
            "hour_ist": ts.map(|t| t.hour()), "gap_days": gap,
            "format": p["format"], "hook": hook, "hook_style": hook_style(hook), "cta": cta_type(cap), "topic": topic(cap, hook),
            "caption_words": p["caption_words"], "hashtags": p["hashtags"], "hashtags_n": p["hashtags"].as_array().map_or(0, |a| a.len()),
            "reach": i["reach"], "views": i["views"], "likes": i["likes"].as_f64().or(f(&p["likes"])), "comments": i["comments"].as_f64().or(f(&p["comments_count"])),
            "shares": i["shares"], "saves": i["saved"], "interactions": i["total_interactions"],
            "profile_visits": i["profile_visits"], "follows": i["follows"],
            "eng_rate": eng, "shares_per_1k": per_k(f(&i["shares"])), "saves_per_1k": per_k(f(&i["saved"])),
            "avg_watch_s": f(&i["ig_reels_avg_watch_time"]).map(|ms| (ms / 100.0).round() / 10.0),
            "skip_rate": i["reels_skip_rate"],
            "comment_texts": p["comments"].as_array().map(|c| c.iter().map(|x| x["text"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
            "caption": cap,
        }));
    }

    // per-post verdicts against this account's own baselines
    let reaches: Vec<f64> = posts.iter().filter_map(|p| f(&p["reach"])).collect();
    let med = f(&median(&reaches)).unwrap_or(0.0);
    let skips: Vec<f64> = posts.iter().filter_map(|p| f(&p["skip_rate"])).collect();
    let reel_skip = f(&mean(&skips)).unwrap_or(0.0);
    let means_by = |key: &str| -> BTreeMap<String, f64> {
        let mut m: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for p in &posts { m.entry(p[key].as_str().unwrap_or("").to_string()).or_default().push(f(&p["reach"]).unwrap_or(0.0)); }
        m.into_iter().map(|(k, v)| (k, v.iter().sum::<f64>() / v.len() as f64)).collect()
    };
    let (fmt_means, topic_means) = (means_by("format"), means_by("topic"));
    for p in posts.iter_mut() {
        let (g, b, x) = verdict(p, med, reel_skip, &fmt_means, &topic_means);
        p["what_worked"] = g.into(); p["what_didnt"] = b.into(); p["improve"] = x.into();
    }

    // hashtag lift: mean reach with tag vs without (tags used ≥3 times)
    let mut tag_count: BTreeMap<String, usize> = BTreeMap::new();
    for p in &posts {
        for t in p["hashtags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            *tag_count.entry(t.to_lowercase()).or_default() += 1;
        }
    }
    let reach_of = |p: &Value| f(&p["reach"]).unwrap_or(0.0);
    let has = |p: &Value, t: &str| p["hashtags"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|x| x.eq_ignore_ascii_case(t));
    let mut tags: Vec<Value> = tag_count.iter().filter(|(_, c)| **c >= 3).map(|(t, c)| {
        let with: Vec<f64> = posts.iter().filter(|p| has(p, t)).map(reach_of).collect();
        let without: Vec<f64> = posts.iter().filter(|p| !has(p, t)).map(reach_of).collect();
        json!({"tag": t, "uses": c, "reach_with": mean(&with), "reach_without": mean(&without)})
    }).collect();
    tags.sort_by(|a, b| b["uses"].as_u64().cmp(&a["uses"].as_u64()));

    let by_reach = {
        let mut v: Vec<&Value> = posts.iter().collect();
        v.sort_by(|a, b| reach_of(b).partial_cmp(&reach_of(a)).unwrap());
        v
    };
    let short = |p: &&Value| json!({"date": p["date"], "format": p["format"], "hook": p["hook"], "reach": p["reach"], "eng_rate": p["eng_rate"], "avg_watch_s": p["avg_watch_s"], "skip_rate": p["skip_rate"], "permalink": p["permalink"]});
    let gaps: Vec<f64> = posts.iter().filter_map(|p| f(&p["gap_days"])).collect();
    let weeks = {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for p in &posts {
            if let Some(dt) = p["date"].as_str().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) {
                let w = dt.iso_week();
                *m.entry(format!("{}-W{:02}", w.year(), w.week())).or_default() += 1;
            }
        }
        m
    };
    let all_tags_same = {
        let sets: Vec<String> = posts.iter().map(|p| {
            let mut v: Vec<String> = p["hashtags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_lowercase).collect();
            v.sort();
            v.join(" ")
        }).filter(|s| !s.is_empty()).collect();
        let mut c: BTreeMap<&String, usize> = BTreeMap::new();
        for s in &sets { *c.entry(s).or_default() += 1; }
        c.values().max().copied().unwrap_or(0)
    };

    let overall = { let mut a = Agg::default(); for p in &posts { a.add(p); } a.out() };
    let by_hour = group(&posts, |p| match p["hour_ist"].as_u64() { Some(h) if h < 9 => "00-09".into(), Some(h) if h < 13 => "09-13".into(), Some(h) if h < 17 => "13-17".into(), Some(h) if h < 21 => "17-21".into(), Some(_) => "21-24".into(), None => "?".into() });
    let by_tags_n = group(&posts, |p| match p["hashtags_n"].as_u64().unwrap_or(0) { 0 => "0".into(), 1..=5 => "1-5".into(), 6..=15 => "6-15".into(), _ => "16+".into() });
    let by_len = group(&posts, |p| match p["caption_words"].as_u64().unwrap_or(0) { 0..=30 => "short <=30w".into(), 31..=120 => "medium 31-120w".into(), _ => "long 120w+".into() });
    Ok(json!({
        "profile": d["profile"], "days": d["days"], "fetched_at": d["fetched_at"], "n_posts": posts.len(),
        "overall": overall,
        "by_format": group(&posts, |p| p["format"].as_str().unwrap_or("?").to_string()),
        "by_topic": group(&posts, |p| p["topic"].as_str().unwrap_or("?").to_string()),
        "by_hook_style": group(&posts, |p| p["hook_style"].as_str().unwrap_or("?").to_string()),
        "by_cta": group(&posts, |p| p["cta"].as_str().unwrap_or("?").to_string()),
        "by_weekday": group(&posts, |p| format!("{} {}", p["weekday_n"], p["weekday"].as_str().unwrap_or("?"))),
        "by_hour_block": by_hour,
        "by_hashtag_count": by_tags_n,
        "by_caption_length": by_len,
        "hashtags": tags, "most_reused_identical_tag_set": all_tags_same,
        "cadence": {"posts_per_week": weeks, "gap_days_mean": mean(&gaps), "gap_days_median": median(&gaps),
                     "gap_days_max": gaps.iter().cloned().fold(0.0, f64::max)},
        "top5": by_reach.iter().take(5).map(short).collect::<Vec<_>>(),
        "bottom5": by_reach.iter().rev().take(5).map(short).collect::<Vec<_>>(),
        "posts": posts,
    }))
}

pub fn analyze(dir: &Path) -> Result<()> {
    let deep = dir.join("reports").join("deep");
    for e in fs::read_dir(&deep)?.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with(".json") || name.ends_with(".analysis.json") { continue; }
        let a = analyze_file(&p)?;
        let out = deep.join(name.replace(".json", ".analysis.json"));
        fs::write(&out, serde_json::to_string_pretty(&a)?)?;
        println!("✓ {} → {} ({} posts)", name, out.file_name().unwrap().to_string_lossy(), a["n_posts"]);
    }
    Ok(())
}

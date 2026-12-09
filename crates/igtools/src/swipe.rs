//! swipe: rank collected reels by how far they beat their own account, name
//! the hook formula each used, and write the swipe file. Port of swipe.py.
//! Hook scoring calls the Rust hookscore directly; no cross-folder import.

use crate::hookscore;
use crate::util::*;
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::LazyLock;

pub const DEFAULT_HOOKS: &str = include_str!("../data/hooks.json");
static WORD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[A-Za-z0-9$%'’-]+"));
static NON_DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"[^\d]"));

pub fn load_formulas(path: Option<&str>) -> Option<Vec<(i64, String, Regex)>> {
    let raw = match path {
        Some(p) => std::fs::read_to_string(p).ok()?,
        None => DEFAULT_HOOKS.to_string(),
    };
    let d: Value = serde_json::from_str(&raw).ok()?;
    let hooks = d["hooks"].as_array()?;
    let by_id = |id: i64| hooks.iter().find(|h| h["id"].as_i64() == Some(id));
    let order: Vec<i64> = match d["classify_order"].as_array() {
        Some(o) if !o.is_empty() => o.iter().filter_map(|v| v.as_i64()).collect(),
        _ => {
            let mut ids: Vec<i64> = hooks.iter().filter_map(|h| h["id"].as_i64()).collect();
            ids.sort();
            ids
        }
    };
    let mut out = Vec::new();
    for id in order {
        if let Some(h) = by_id(id) {
            let pat = format!("(?i){}", h["match"].as_str().unwrap_or(""));
            let r = try_re(&pat).unwrap_or_else(|| panic!("hooks.json formula {id} does not compile"));
            out.push((id, h["name"].as_str().unwrap_or("").to_string(), r));
        }
    }
    Some(out)
}

fn classify(hook: &str, formulas: &Option<Vec<(i64, String, Regex)>>) -> (Option<i64>, String) {
    if let Some(fs) = formulas {
        for (id, name, p) in fs {
            if is_match(p, hook) {
                return (Some(*id), name.clone());
            }
        }
    }
    (None, "unclassified".into())
}

fn digits(s: &str) -> String {
    sub_str(&NON_DIGIT, s, "")
}

fn read_rows(path: &str) -> Vec<Map<String, Value>> {
    parse_rows(&read_input(path))
}

/// Rows from tab-separated text: a header naming views and hook, or
/// account / followers / views / hook in that order.
pub fn parse_rows(raw: &str) -> Vec<Map<String, Value>> {
    let lines: Vec<&str> = raw
        .split(['\n', '\r'])
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    if lines.is_empty() {
        return vec![];
    }
    let head: Vec<String> = lines[0].split('\t').map(|c| c.trim().to_lowercase()).collect();
    let (cols, body): (Vec<String>, &[&str]) = if head.contains(&"views".into()) && head.contains(&"hook".into()) {
        (head, &lines[1..])
    } else {
        (["account", "followers", "views", "hook"].iter().map(|s| s.to_string()).collect(), &lines[..])
    };
    let mut rows = Vec::new();
    for line in body {
        let cells: Vec<&str> = line.split('\t').collect();
        let mut r = Map::new();
        for (i, col) in cols.iter().enumerate() {
            r.insert(col.clone(), json!(cells.get(i).map(|c| c.trim()).unwrap_or("")));
        }
        let get = |r: &Map<String, Value>, k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let views: i64 = digits(&get(&r, "views")).parse().unwrap_or(0);
        r.insert("views".into(), json!(views));
        for k in ["followers", "median"] {
            let d = digits(&get(&r, k));
            r.insert(k.into(), if d.is_empty() { Value::Null } else { json!(d.parse::<i64>().unwrap_or(0)) });
        }
        if views != 0 && !get(&r, "hook").is_empty() {
            rows.push(r);
        }
    }
    rows
}

fn truthy_i(v: Option<&Value>) -> Option<i64> {
    v.and_then(|v| v.as_i64()).filter(|n| *n != 0)
}

pub fn analyse(mut rows: Vec<Map<String, Value>>, formulas: &Option<Vec<(i64, String, Regex)>>) -> Value {
    let used_median = rows.iter().any(|r| truthy_i(r.get("median")).is_some());
    for r in rows.iter_mut() {
        let base = truthy_i(r.get("median")).or(truthy_i(r.get("followers"))).unwrap_or(0);
        let views = r["views"].as_i64().unwrap();
        r.insert("baseline".into(), json!(base));
        r.insert(
            "outlier".into(),
            if base != 0 { json!(py_round(views as f64 / base as f64, 2)) } else { Value::Null },
        );
        let hook = r["hook"].as_str().unwrap().to_string();
        let (fid, fname) = classify(&hook, formulas);
        r.insert("formula_id".into(), json!(fid));
        r.insert("formula".into(), json!(fname));
        r.insert("words".into(), json!(count(&WORD_RE, &hook)));
        let h = hookscore::run(&hook);
        r.insert("hook_score".into(), json!(py_round(h.overall, 1)));
        r.insert("hook_verdict".into(), json!(h.verdict));
    }
    let key = |r: &Map<String, Value>| r["outlier"].as_f64().unwrap_or(0.0);
    let mut ranked = rows;
    ranked.sort_by(|a, b| key(b).partial_cmp(&key(a)).unwrap());
    let third = (ranked.len() / 3).max(1);
    let top = &ranked[..third.min(ranked.len())];
    let bottom = &ranked[ranked.len() - third.min(ranked.len())..];

    let med = |items: &[Map<String, Value>], k: &str| -> Value {
        let vals: Vec<PyNum> = items
            .iter()
            .filter_map(|i| match &i[k] {
                Value::Number(n) if n.is_i64() => Some(PyNum::Int(n.as_i64().unwrap())),
                Value::Number(n) => Some(PyNum::Float(n.as_f64().unwrap())),
                _ => None,
            })
            .collect();
        if vals.is_empty() { Value::Null } else { round1_num(median_num(vals)).json() }
    };

    let mut counts: Vec<(String, i64)> = Vec::new();
    for r in top {
        let f = r["formula"].as_str().unwrap().to_string();
        match counts.iter_mut().find(|(n, _)| *n == f) {
            Some(c) => c.1 += 1,
            None => counts.push((f, 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    let accounts: BTreeSet<String> =
        ranked.iter().map(|r| r.get("account").and_then(|v| v.as_str()).unwrap_or("").to_string()).collect();
    json!({
        "baseline": if used_median { "account median" } else { "follower count" },
        "n": ranked.len(),
        "accounts": accounts.len(),
        "top_formulas": counts.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
        "top_hook_score": med(top, "hook_score"),
        "bottom_hook_score": med(bottom, "hook_score"),
        "top_words": med(top, "words"),
        "bottom_words": med(bottom, "words"),
        "unclassified": ranked.iter().filter(|r| r["formula"] == "unclassified").count(),
        "reels": ranked,
    })
}

/// The whole swipe analysis for pasted TSV, with the built-in formulas.
/// None when no row has both views and a hook.
pub fn from_tsv(raw: &str) -> Option<Value> {
    let rows = parse_rows(raw);
    if rows.is_empty() {
        return None;
    }
    let mut a = ordered(analyse(rows, &load_formulas(None)));
    a["markdown"] = json!(to_markdown(&a));
    Some(a)
}

/// Put "reels" back in the position the original output has it (after "accounts").
fn ordered(a: Value) -> Value {
    let Value::Object(m) = a else { return a };
    let mut out = Map::new();
    for k in ["baseline", "n", "accounts", "reels", "top_formulas", "top_hook_score",
              "bottom_hook_score", "top_words", "bottom_words", "unclassified"] {
        out.insert(k.into(), m[k].clone());
    }
    Value::Object(out)
}

fn num_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Number(n) if n.is_i64() => n.to_string(),
        Value::Number(n) => py_repr(n.as_f64().unwrap()),
        other => other.to_string(),
    }
}

fn render(a: &Value) {
    let head = format!(
        "SWIPE FILE  ·  {} reels  ·  {} accounts  ·  baseline: {}",
        a["n"], a["accounts"], a["baseline"].as_str().unwrap()
    );
    let rule = clen(&head).max(78);
    println!("\n{head}");
    println!("{}", "=".repeat(rule));
    for r in a["reels"].as_array().unwrap() {
        let mult = match r["outlier"].as_f64().filter(|x| *x != 0.0) {
            Some(x) => format!("{x:.1}x"),
            None => "   ?".into(),
        };
        let score = match r["hook_score"].as_f64() {
            Some(s) => format!("{s:.0}"),
            None => " -".into(),
        };
        let fid = match r["formula_id"].as_i64().filter(|x| *x != 0) {
            Some(i) => format!("#{:<2}", i),
            None => "-  ".into(),
        };
        let formula = ctake(r["formula"].as_str().unwrap(), 22);
        let account = ctake(r.get("account").and_then(|v| v.as_str()).unwrap_or(""), 16);
        let views = thousands(r["views"].as_i64().unwrap());
        println!("  {mult:>7}  hook {score:>3}  {fid} {formula:<22} {account:<16} {views:>9}");
        println!("           \"{}\"", ctake(r["hook"].as_str().unwrap(), 96));
    }
    println!("{}", "-".repeat(rule));
    println!("WHAT IS WORKING IN THIS BATCH");
    let tf = a["top_formulas"].as_array().unwrap();
    if !tf.is_empty() {
        let parts: Vec<String> = tf
            .iter()
            .take(4)
            .map(|p| format!("{} x{}", p[0].as_str().unwrap(), p[1]))
            .collect();
        println!("  top third by outlier:  {}", parts.join(", "));
    }
    if let Some(t) = a["top_hook_score"].as_f64() {
        println!(
            "  median hook score:     top {t:.0}  vs bottom {:.0}",
            a["bottom_hook_score"].as_f64().unwrap_or(0.0)
        );
    }
    println!(
        "  median hook length:    top {} words  vs bottom {} words",
        num_repr(&a["top_words"]),
        num_repr(&a["bottom_words"])
    );
    println!(
        "  unclassified:          {} of {}. Read those by hand, they are where a formula you do not have yet is hiding.",
        a["unclassified"], a["n"]
    );
    println!(
        "\n  A hand-collected batch is evidence, not proof. Twelve reels shows you nothing;\n  forty across six accounts shows you something. Collect more before you believe it.\n"
    );
}

fn to_markdown(a: &Value) -> String {
    let mut lines = vec![
        "# Swipe file".to_string(),
        String::new(),
        format!(
            "{} reels across {} accounts. Ranked by multiple over {}.",
            a["n"], a["accounts"], a["baseline"].as_str().unwrap()
        ),
        String::new(),
    ];
    for r in a["reels"].as_array().unwrap() {
        let mult = match r["outlier"].as_f64().filter(|x| *x != 0.0) {
            Some(x) => format!("{x:.1}x"),
            None => "?".into(),
        };
        lines.push(format!(
            "## {mult}  {}  ({})",
            r["formula"].as_str().unwrap(),
            r.get("account").and_then(|v| v.as_str()).unwrap_or("")
        ));
        lines.push(format!(
            "- views: {}  baseline: {}",
            thousands(r["views"].as_i64().unwrap()),
            thousands(r["baseline"].as_i64().unwrap())
        ));
        lines.push(format!("- hook score: {}  words: {}", num_repr(&r["hook_score"]), r["words"]));
        lines.push(format!("- hook: \"{}\"", r["hook"].as_str().unwrap()));
        lines.push(String::new());
    }
    lines.join("\n") + "\n"
}

fn expanduser(p: &str) -> String {
    if p == "~" || p.starts_with("~/") {
        if let Ok(h) = std::env::var("HOME") {
            return format!("{h}{}", &p[1..]);
        }
    }
    p.to_string()
}

pub fn main(input: &str, hooks: Option<String>, out: Option<String>, as_json: bool) -> i32 {
    let rows = read_rows(input);
    if rows.is_empty() {
        eprintln!("no usable rows. Need a tab-separated file with at least views and hook.");
        return 2;
    }
    let formulas = load_formulas(hooks.as_deref());
    let a = ordered(analyse(rows, &formulas));
    if formulas.is_none() {
        eprintln!("note: hooks.json not found, formulas not named. Pass --hooks.");
    }
    if as_json {
        println!("{}", dumps(&a));
    } else {
        render(&a);
    }
    if let Some(o) = out {
        let path = expanduser(&o);
        if let Some(parent) = std::path::Path::new(&path).parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    eprintln!("error creating {}: {e}", parent.display());
                    return 1;
                }
            }
        }
        if let Err(e) = std::fs::write(&path, to_markdown(&a)) {
            eprintln!("error writing {path}: {e}");
            return 1;
        }
        eprintln!("wrote {path}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_formula_compiles() {
        let f = load_formulas(None).unwrap();
        assert_eq!(f.len(), 26);
    }

    #[test]
    fn classifies_known_examples() {
        let f = load_formulas(None);
        assert_eq!(classify("$18,000 is what one missing clause cost me.", &f).0, Some(1));
        assert_eq!(classify("Nobody tells you your first 30 reels flop", &f).0, Some(3));
        assert_eq!(classify("the weather is nice", &f).1, "unclassified");
    }

    #[test]
    fn ranks_by_outlier_not_raw_views() {
        let mut big = Map::new();
        big.insert("account".into(), json!("@big"));
        big.insert("views".into(), json!(400000));
        big.insert("followers".into(), json!(2000000));
        big.insert("median".into(), Value::Null);
        big.insert("hook".into(), json!("Here is my morning routine"));
        let mut small = big.clone();
        small.insert("account".into(), json!("@small"));
        small.insert("views".into(), json!(100000));
        small.insert("followers".into(), json!(4000));
        let a = analyse(vec![big, small], &load_formulas(None));
        assert_eq!(a["reels"][0]["account"], "@small");
        assert_eq!(a["reels"][0]["outlier"], 25.0);
        assert_eq!(a["baseline"], "follower count");
    }
}

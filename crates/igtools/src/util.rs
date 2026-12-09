//! Small helpers that reproduce the Python behaviour the original scripts rely on:
//! regex syntax, rounding, float repr, `{:,}`, statistics, string predicates.

use fancy_regex::{Captures, Regex};
use std::io::Read;

/// Translate the few Python-only regex escapes the scripts and data files use
/// (`\UXXXXXXXX`, `\uXXXX`, `\Z`, and needless `\"` / `\'`) into Rust syntax.
pub fn py_to_rust(p: &str) -> String {
    let cs: Vec<char> = p.chars().collect();
    let mut out = String::with_capacity(p.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\' && i + 1 < cs.len() {
            let n = cs[i + 1];
            let hex_at = |len: usize| -> Option<u32> {
                if i + 2 + len <= cs.len() {
                    let h: String = cs[i + 2..i + 2 + len].iter().collect();
                    u32::from_str_radix(&h, 16).ok()
                } else {
                    None
                }
            };
            if n == 'U' {
                if let Some(v) = hex_at(8) {
                    out.push_str(&format!("\\x{{{:X}}}", v));
                    i += 10;
                    continue;
                }
            }
            if n == 'u' {
                if let Some(v) = hex_at(4) {
                    out.push_str(&format!("\\x{{{:X}}}", v));
                    i += 6;
                    continue;
                }
            }
            if n == 'Z' {
                out.push_str("\\z");
                i += 2;
                continue;
            }
            if n == '"' || n == '\'' {
                out.push(n);
                i += 2;
                continue;
            }
            out.push('\\');
            out.push(n);
            i += 2;
            continue;
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

pub fn re(p: &str) -> Regex {
    Regex::new(&py_to_rust(p)).unwrap_or_else(|e| panic!("bad regex {p:?}: {e}"))
}

pub fn try_re(p: &str) -> Option<Regex> {
    Regex::new(&py_to_rust(p)).ok()
}

/// Python `re.escape(s).replace(r"\ ", r"\s+")`.
pub fn escape_spaces_flexible(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c == ' ' {
            out.push_str(r"\s+");
        } else {
            out.push_str(&regex::escape(&c.to_string()));
        }
    }
    out
}

pub fn escape(s: &str) -> String {
    regex::escape(s)
}

pub fn is_match(r: &Regex, t: &str) -> bool {
    r.is_match(t).unwrap_or(false)
}

pub fn count(r: &Regex, t: &str) -> usize {
    r.find_iter(t).filter(|m| m.is_ok()).count()
}

/// `re.findall` for a pattern with no groups.
pub fn findall(r: &Regex, t: &str) -> Vec<String> {
    r.find_iter(t)
        .filter_map(|m| m.ok())
        .map(|m| m.as_str().to_string())
        .collect()
}

/// `re.findall` for a pattern with one group: returns that group.
pub fn findall_g(r: &Regex, t: &str, g: usize) -> Vec<String> {
    r.captures_iter(t)
        .filter_map(|c| c.ok())
        .map(|c| c.get(g).map(|m| m.as_str().to_string()).unwrap_or_default())
        .collect()
}

pub fn first_match_start(r: &Regex, t: &str) -> bool {
    // `re.match`: the pattern must match at position 0. Callers anchor with ^.
    is_match(r, t)
}

pub fn sub<F: Fn(&Captures) -> String>(r: &Regex, t: &str, f: F) -> String {
    r.replace_all(t, |c: &Captures| f(c)).into_owned()
}

pub fn sub_str(r: &Regex, t: &str, rep: &str) -> String {
    let rep = rep.to_string();
    sub(r, t, move |_| rep.clone())
}

/// `\1`-style replacement with group 1.
pub fn sub_g1(r: &Regex, t: &str) -> String {
    sub(r, t, |c| c.get(1).map(|m| m.as_str().to_string()).unwrap_or_default())
}

pub fn clamp(n: f64) -> f64 {
    n.clamp(0.0, 100.0)
}

/// Python `round(x, nd)`: correctly rounded on the exact binary value.
pub fn py_round(x: f64, nd: usize) -> f64 {
    format!("{:.*}", nd, x).parse().unwrap_or(x)
}

/// Python `round(x)` with no digits: round half to even.
pub fn round_half_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    let r = if d > 0.5 {
        f + 1.0
    } else if d < 0.5 {
        f
    } else if (f as i64) % 2 == 0 {
        f
    } else {
        f + 1.0
    };
    r as i64
}

/// Python `repr(float)`.
pub fn py_repr(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e16 {
        format!("{:.1}", x)
    } else {
        format!("{}", x)
    }
}

/// A number that Python would hold as either an int or a float, so that
/// `str()` and `json.dumps()` print it the way the original did.
#[derive(Clone, Copy, Debug)]
pub enum PyNum {
    Int(i64),
    Float(f64),
}

impl PyNum {
    pub fn f(self) -> f64 {
        match self {
            PyNum::Int(i) => i as f64,
            PyNum::Float(f) => f,
        }
    }
    pub fn repr(self) -> String {
        match self {
            PyNum::Int(i) => i.to_string(),
            PyNum::Float(f) => py_repr(f),
        }
    }
    pub fn json(self) -> serde_json::Value {
        match self {
            PyNum::Int(i) => serde_json::json!(i),
            PyNum::Float(f) => serde_json::json!(f),
        }
    }
}

/// Python `f"{n:,}"` for ints.
pub fn thousands(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

pub fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

pub fn pstdev(v: &[f64]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / v.len() as f64).sqrt()
}

pub fn min(v: &[f64]) -> f64 {
    v.iter().cloned().fold(f64::INFINITY, f64::min)
}

/// `statistics.median`, keeping Python's int-vs-float result type.
pub fn median_num(mut v: Vec<PyNum>) -> PyNum {
    v.sort_by(|a, b| a.f().partial_cmp(&b.f()).unwrap());
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        PyNum::Float((v[n / 2 - 1].f() + v[n / 2].f()) / 2.0)
    }
}

/// Python `round(x, 1)` applied to an int-or-float.
pub fn round1_num(x: PyNum) -> PyNum {
    match x {
        PyNum::Int(i) => PyNum::Int(i),
        PyNum::Float(f) => PyNum::Float(py_round(f, 1)),
    }
}

pub fn clen(s: &str) -> usize {
    s.chars().count()
}

pub fn ctake(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Python `str.isupper()`.
pub fn py_isupper(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        if c.is_lowercase() {
            return false;
        }
        if c.is_uppercase() {
            cased = true;
        }
    }
    cased
}

/// Python `str.split()` with no arguments, counted.
pub fn split_count(s: &str) -> usize {
    s.split_whitespace().count()
}

/// Python `s.strip(chars)`.
pub fn strip_chars(s: &str, chars: &[char]) -> String {
    s.trim_matches(|c| chars.contains(&c)).to_string()
}

pub fn read_input(path: &str) -> String {
    if path == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).unwrap_or_else(|e| {
            eprintln!("error reading stdin: {e}");
            std::process::exit(1)
        });
        s
    } else {
        std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("error reading {path}: {e}");
            std::process::exit(1)
        })
    }
}

/// `json.dumps(v, indent=2, ensure_ascii=False)`.
pub fn dumps(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).unwrap()
}

/// `json.dumps(v, indent=2)` with Python's default `ensure_ascii=True`.
pub fn dumps_ascii(v: &serde_json::Value) -> String {
    let s = dumps(v);
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (c as u32) < 0x80 {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
    }
    out
}

pub fn bar(score: f64, width: i64) -> String {
    let filled = round_half_even(score / 100.0 * width as f64).clamp(0, width);
    "#".repeat(filled as usize) + &".".repeat((width - filled) as usize)
}

/// Shared by humanize and detect: script lines broken mid-sentence are read as
/// the one sentence they are.
pub fn spoken(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let prev = out.last().map(|p| p.trim_end().to_string()).unwrap_or_default();
        let nxt = line.trim_start();
        let join = !prev.is_empty()
            && !nxt.is_empty()
            && (prev.ends_with(',')
                || (!".!?:;".contains(prev.chars().last().unwrap())
                    && nxt.chars().next().unwrap().is_lowercase()));
        if join {
            let l = out.len();
            out[l - 1] = format!("{prev} {nxt}");
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_matches_python() {
        assert_eq!(round_half_even(12.5), 12);
        assert_eq!(round_half_even(13.5), 14);
        assert_eq!(py_round(2.675, 2), 2.67);
        assert_eq!(py_repr(73.0), "73.0");
        assert_eq!(py_repr(78.7), "78.7");
        assert_eq!(thousands(412000), "412,000");
        assert_eq!(thousands(18), "18");
    }

    #[test]
    fn python_escapes_translate() {
        let src = ["[", "\\", "U0001F680", "\\", "u2728]"].concat();
        assert_eq!(py_to_rust(&src), r"[\x{1F680}\x{2728}]");
        assert!(try_re(r#"^\s*[\"“\'][^\"”\']{5,120}"#).is_some());
    }

    #[test]
    fn spoken_joins_beats() {
        assert_eq!(spoken("one line,\nnext"), "one line, next");
        assert_eq!(spoken("Done.\nNext"), "Done.\nNext");
        assert_eq!(spoken("no stop\nand more"), "no stop and more");
    }
}

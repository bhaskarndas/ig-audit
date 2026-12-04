//! LinkedIn connector. Two ways in, same output (reports/linkedin/YYYY-MM.json):
//!
//! 1. Export import (works today, no approval): download the analytics export from
//!    linkedin.com (Me → Posts & activity / Creator analytics → Export) and drop the .xlsx into
//!    imports/linkedin/. `igaudit linkedin-import` reads every file there.
//! 2. API (once LinkedIn approves your app for the Community Management API):
//!    `igaudit linkedin-login` then `igaudit linkedin [YYYY-MM]`.
//!    Personal profile: memberCreatorPostAnalytics + memberFollowersCount (r_member_postAnalytics).
//!    Company page (later): set LI_ORG_ID in .env; adds reports/linkedin/org/YYYY-MM.json.
//!
//! .env keys: LI_CLIENT_ID, LI_CLIENT_SECRET, LI_ACCESS_TOKEN / LI_REFRESH_TOKEN (set by login),
//! optional LI_ORG_ID, LI_API_VERSION (default 202511).

use anyhow::{anyhow, bail, Context, Result};
use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Utc};
use serde_json::{json, Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
};

use crate::youtube::{pct_encode, set_env_line};
use crate::{ist, Settings};

const REDIRECT: &str = "http://localhost:8765/linkedin";
const MEMBER_SCOPES: &str = "r_member_postAnalytics r_member_profileAnalytics";
const ORG_SCOPES: &str = "r_organization_admin r_organization_social";

fn out_dir(dir: &Path, org: bool) -> PathBuf {
    let d = dir.join("reports").join("linkedin");
    if org { d.join("org") } else { d }
}

fn save(dir: &Path, org: bool, ym: &str, v: &Value) -> Result<PathBuf> {
    let p = out_dir(dir, org).join(format!("{ym}.json"));
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(&p, serde_json::to_string_pretty(v)?)?;
    Ok(p)
}

pub fn configured(dir: &Path) -> bool {
    Settings::load(dir).map(|s| s.get("LI_ACCESS_TOKEN").is_some()).unwrap_or(false)
}

// ---------------------------------------------------------------- export import

fn cell_str(c: &Data) -> String {
    match c {
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => if f.fract() == 0.0 { format!("{}", *f as i64) } else { f.to_string() },
        Data::Int(i) => i.to_string(),
        Data::DateTime(d) => (NaiveDate::from_ymd_opt(1899, 12, 30).unwrap() + Duration::days(d.as_f64() as i64)).format("%Y-%m-%d").to_string(),
        Data::DateTimeIso(s) => s.chars().take(10).collect(),
        Data::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn num(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    if t.is_empty() { None } else { t.parse().ok() }
}

/// M/D/YYYY, YYYY-MM-DD or D/M/YYYY-ish → date.
fn date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    for f in ["%Y-%m-%d", "%m/%d/%Y", "%-m/%-d/%Y", "%d/%m/%Y", "%b %d, %Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) { return Some(d); }
    }
    None
}

type Grid = Vec<Vec<String>>;

fn sheet(wb: &mut calamine::Sheets<std::io::BufReader<fs::File>>, want: &str) -> Option<Grid> {
    let name = wb.sheet_names().iter().find(|n| n.to_uppercase().contains(want))?.clone();
    let r = wb.worksheet_range(&name).ok()?;
    Some(r.rows().map(|row| row.iter().map(cell_str).collect()).collect())
}

/// Value in the cell right of the first label matching `key` (case-insensitive prefix).
fn kv(g: &Grid, key: &str) -> Option<String> {
    let k = key.to_lowercase();
    g.iter().find_map(|r| {
        let i = r.iter().position(|c| c.to_lowercase().starts_with(&k))?;
        r.iter().skip(i + 1).find(|c| !c.is_empty()).cloned()
    })
}

/// Rows under a header row containing all `cols`; returns maps keyed by header text.
fn table(g: &Grid, cols: &[&str]) -> Vec<BTreeMap<String, String>> {
    let Some(h) = g.iter().position(|r| cols.iter().all(|c| r.iter().any(|x| x.eq_ignore_ascii_case(c)))) else { return vec![] };
    let head = &g[h];
    g.iter().skip(h + 1)
        .take_while(|r| r.iter().any(|c| !c.is_empty()))
        .map(|r| head.iter().zip(r).filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k.to_lowercase(), v.clone())).collect())
        .collect()
}

fn parse_export(path: &Path) -> Result<Value> {
    let mut wb = open_workbook_auto(path).with_context(|| format!("open {}", path.display()))?;
    let disc = sheet(&mut wb, "DISCOVERY").unwrap_or_default();
    let eng = sheet(&mut wb, "ENGAGEMENT").unwrap_or_default();
    let top = sheet(&mut wb, "TOP POSTS").unwrap_or_default();
    let fol = sheet(&mut wb, "FOLLOWERS").unwrap_or_default();
    let demo = sheet(&mut wb, "AUDIENCE DEMOGRAPHICS").or_else(|| sheet(&mut wb, "DEMOGRAPHICS")).unwrap_or_default();
    let recent = sheet(&mut wb, "RECENT POSTS").unwrap_or_default();
    if disc.is_empty() && eng.is_empty() {
        bail!("{} doesn't look like a LinkedIn analytics export (no DISCOVERY / ENGAGEMENT sheets)", path.display());
    }

    // daily impressions + engagements
    let daily: Vec<Value> = table(&eng, &["Date", "Impressions"]).into_iter().filter_map(|r| {
        let d = date(r.get("date")?)?;
        Some(json!({"date": d.format("%Y-%m-%d").to_string(),
            "impressions": num(r.get("impressions").map(String::as_str).unwrap_or("")).unwrap_or(0.0),
            "engagements": num(r.get("engagements").map(String::as_str).unwrap_or("")).unwrap_or(0.0)}))
    }).collect();
    let new_f: BTreeMap<String, f64> = table(&fol, &["Date", "New followers"]).into_iter().filter_map(|r| {
        Some((date(r.get("date")?)?.format("%Y-%m-%d").to_string(), num(r.get("new followers")?)?))
    }).collect();

    // period: "Overall Performance  11/1/2026 - 11/30/2026", else from daily rows
    let (mut start, mut end) = (None, None);
    if let Some(p) = kv(&disc, "Overall performance") {
        let parts: Vec<&str> = p.split(['-', '–']).map(str::trim).collect();
        if parts.len() == 2 { start = date(parts[0]); end = date(parts[1]); }
    }
    let dates: Vec<NaiveDate> = daily.iter().filter_map(|d| date(d["date"].as_str()?)).collect();
    let start = start.or_else(|| dates.iter().min().copied()).ok_or_else(|| anyhow!("no dates in {}", path.display()))?;
    let end = end.or_else(|| dates.iter().max().copied()).unwrap_or(start);

    let daily: Vec<Value> = daily.into_iter().map(|mut d| {
        let k = d["date"].as_str().unwrap_or_default().to_string();
        d["new_followers"] = new_f.get(&k).copied().unwrap_or(0.0).into();
        d
    }).collect();
    let sum = |k: &str| daily.iter().map(|d| d[k].as_f64().unwrap_or(0.0)).sum::<f64>();

    // top posts: two side-by-side tables (by engagements, by impressions) → merge on URL
    let mut posts: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    if let Some(h) = top.iter().position(|r| r.iter().any(|c| c.eq_ignore_ascii_case("Post URL"))) {
        let head = &top[h];
        let url_cols: Vec<usize> = head.iter().enumerate().filter(|(_, c)| c.eq_ignore_ascii_case("Post URL")).map(|(i, _)| i).collect();
        for r in top.iter().skip(h + 1) {
            for &u in &url_cols {
                let Some(url) = r.get(u).filter(|x| x.starts_with("http")) else { continue };
                let e = posts.entry(url.clone()).or_default();
                e.insert("url".into(), url.clone().into());
                for j in u + 1..(u + 3).min(head.len()) {
                    let key = head[j].to_lowercase();
                    let val = r.get(j).cloned().unwrap_or_default();
                    if key.contains("date") { if let Some(d) = date(&val) { e.insert("published".into(), d.format("%Y-%m-%d").to_string().into()); } }
                    else if key.contains("engagement") { e.insert("engagements".into(), num(&val).unwrap_or(0.0).into()); }
                    else if key.contains("impression") { e.insert("impressions".into(), num(&val).unwrap_or(0.0).into()); }
                }
            }
        }
    }
    // per-post detail sheet (newer exports): type, reach, reactions, comments, reposts, saves…
    let recent_posts: Vec<Value> = table(&recent, &["Post URL", "Impressions"]).into_iter().filter(|r| r.get("post url").is_some_and(|u| u.starts_with("http"))).map(|r| {
        let g = |k: &str| r.get(k).cloned().unwrap_or_default();
        let nf = |k: &str| num(&g(k)).unwrap_or(0.0);
        let eng = nf("reactions") + nf("comments") + nf("reposts") + nf("saves") + nf("sends");
        json!({"url": g("post url"), "published": date(&g("post publish date")).map(|d| d.format("%Y-%m-%d").to_string()),
               "type": g("post type"), "impressions": nf("impressions"), "members_reached": nf("members reached"),
               "views": nf("views"), "watch_time": g("watch time"), "avg_watch_time": g("avg watch time"),
               "reactions": nf("reactions"), "comments": nf("comments"), "reposts": nf("reposts"), "saves": nf("saves"),
               "sends": nf("sends"), "followers_gained": nf("followers gained"), "profile_viewers": nf("profile viewers"),
               "engagements": eng})
    }).collect();
    for rp in &recent_posts {
        if let Some(e) = posts.get_mut(rp["url"].as_str().unwrap_or_default()) {
            for k in ["type", "members_reached", "reactions", "comments", "reposts", "saves", "followers_gained"] { e.insert(k.into(), rp[k].clone()); }
        }
    }
    let mut top_posts: Vec<Value> = posts.into_values().map(Value::Object).collect();
    top_posts.sort_by(|a, b| b["impressions"].as_f64().unwrap_or(0.0).total_cmp(&a["impressions"].as_f64().unwrap_or(0.0)));

    let demographics: Vec<Value> = table(&demo, &["Top Demographics", "Value"]).into_iter().map(|r| json!({
        "category": r.get("top demographics").cloned().unwrap_or_default(),
        "value": r.get("value").cloned().unwrap_or_default(),
        "pct": r.get("percentage").and_then(|p| num(p).map(|x| if !p.contains('%') && x <= 1.0 { x * 100.0 } else { x })),
    })).collect();

    let impressions = kv(&disc, "Impressions").and_then(|v| num(&v)).unwrap_or_else(|| sum("impressions"));
    let engagements = sum("engagements");
    Ok(json!({
        "month": format!("{:04}-{:02}", start.year(), start.month()),
        "source": "export", "file": path.file_name().map(|f| f.to_string_lossy().to_string()),
        "account": {"type": "member", "name": "My profile"},
        "period": {"start": start.format("%Y-%m-%d").to_string(), "end": end.format("%Y-%m-%d").to_string()},
        "fetched_at": Utc::now().with_timezone(&ist()).to_rfc3339(),
        "totals": {
            "impressions": impressions,
            "members_reached": kv(&disc, "Members reached").and_then(|v| num(&v)),
            "engagements": engagements,
            "engagement_rate": if impressions > 0.0 { Some(engagements / impressions * 100.0) } else { None },
            "new_followers": sum("new_followers"),
            "followers": kv(&fol, "Total followers").and_then(|v| num(&v)),
        },
        "daily": daily, "top_posts": top_posts, "recent_posts": recent_posts, "demographics": demographics,
    }))
}

/// Read every .xlsx/.csv in imports/linkedin/ and write one report per month (latest file wins).
pub fn import(dir: &Path) -> Result<Vec<PathBuf>> {
    let inbox = dir.join("imports").join("linkedin");
    fs::create_dir_all(&inbox)?;
    let mut files: Vec<PathBuf> = fs::read_dir(&inbox)?.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("xls"))).collect();
    files.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    if files.is_empty() {
        bail!("No exports in {} — on LinkedIn open your post analytics, choose the month, click Export, and save the .xlsx there.", inbox.display());
    }
    let mut out = vec![];
    for f in files {
        match parse_export(&f) {
            Ok(v) => {
                let ym = v["month"].as_str().unwrap_or("unknown").to_string();
                // don't overwrite API data for the same month
                let p = out_dir(dir, false).join(format!("{ym}.json"));
                if let Ok(old) = fs::read_to_string(&p) {
                    if serde_json::from_str::<Value>(&old).map(|o| o["source"] == "api").unwrap_or(false) { continue; }
                }
                let p = save(dir, false, &ym, &v)?;
                println!("✓ LinkedIn {ym} from {}: {} impressions, {} posts", f.file_name().unwrap().to_string_lossy(),
                    v["totals"]["impressions"], v["top_posts"].as_array().map_or(0, |a| a.len()));
                out.push(p);
            }
            Err(e) => println!("skipped {}: {e}", f.display()),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- API

fn client(s: &Settings) -> Result<(String, String)> {
    match (s.get("LI_CLIENT_ID"), s.get("LI_CLIENT_SECRET")) {
        (Some(i), Some(c)) => Ok((i.to_string(), c.to_string())),
        _ => bail!("Add LI_CLIENT_ID and LI_CLIENT_SECRET (developers.linkedin.com → your app → Auth) to .env"),
    }
}

/// One-time sign-in on http://localhost:8765/linkedin (add that exact URL to the app's
/// Authorized redirect URLs). Saves LI_ACCESS_TOKEN (and LI_REFRESH_TOKEN if issued); never prints them.
pub async fn login(dir: &Path) -> Result<()> {
    let s = Settings::load(dir)?;
    let (id, secret) = client(&s)?;
    let scopes = if s.get("LI_ORG_ID").is_some() { format!("{MEMBER_SCOPES} {ORG_SCOPES}") } else { MEMBER_SCOPES.to_string() };
    let listener = TcpListener::bind("127.0.0.1:8765").context("port 8765 is busy")?;
    let state = format!("cp{}", Utc::now().timestamp_millis());
    let url = format!("https://www.linkedin.com/oauth/v2/authorization?response_type=code&client_id={}&redirect_uri={}&scope={}&state={state}",
        pct_encode(&id), pct_encode(REDIRECT), pct_encode(&scopes));
    println!("Opening LinkedIn sign-in in your browser…\nIf it doesn't open, paste this link:\n{url}\n");
    let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(&url).spawn();

    let (mut stream, _) = listener.accept()?;
    let mut first = String::new();
    BufReader::new(&stream).read_line(&mut first)?;
    let q = first.split_whitespace().nth(1).unwrap_or("").split_once('?').map(|x| x.1).unwrap_or("").to_string();
    let param = |k: &str| q.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(str::to_string);
    let ok = param("code").is_some() && param("state").as_deref() == Some(state.as_str());
    let page = if ok { "Creator Pulse is connected to LinkedIn. You can close this tab." } else { "LinkedIn sign-in was cancelled or failed. Close this tab and check Terminal." };
    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><body style='font-family:system-ui;padding:40px'><h2>{page}</h2></body></html>");
    if !ok {
        bail!("LinkedIn returned: {} {}", param("error").unwrap_or_default(), param("error_description").unwrap_or_default().replace('+', " "));
    }
    let code = param("code").unwrap();
    let v: Value = reqwest::Client::new().post("https://www.linkedin.com/oauth/v2/accessToken")
        .form(&[("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", REDIRECT), ("client_id", &id), ("client_secret", &secret)])
        .send().await?.json().await?;
    let at = v["access_token"].as_str().ok_or_else(|| anyhow!("no token: {}", v["error_description"].as_str().unwrap_or("unknown error")))?;
    set_env_line(dir, "LI_ACCESS_TOKEN", at)?;
    if let Some(rt) = v["refresh_token"].as_str() { set_env_line(dir, "LI_REFRESH_TOKEN", rt)?; }
    let days = v["expires_in"].as_i64().unwrap_or(0) / 86400;
    println!("✓ Signed in. Saved LI_ACCESS_TOKEN to .env (valid ~{days} days{}).",
        if v["refresh_token"].is_string() { ", refreshes automatically" } else { "; run linkedin-login again when it expires" });
    Ok(())
}

struct Li { http: reqwest::Client, token: String, version: String }

impl Li {
    async fn new(dir: &Path, s: &Settings) -> Result<Self> {
        let http = reqwest::Client::new();
        let mut token = s.get("LI_ACCESS_TOKEN").ok_or_else(|| anyhow!("Run `igaudit linkedin-login` first"))?.to_string();
        if let (Some(rt), Ok((id, secret))) = (s.get("LI_REFRESH_TOKEN"), client(s)) {
            let v: Value = http.post("https://www.linkedin.com/oauth/v2/accessToken")
                .form(&[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", &id), ("client_secret", &secret)])
                .send().await?.json().await.unwrap_or(json!({}));
            if let Some(t) = v["access_token"].as_str() { token = t.to_string(); set_env_line(dir, "LI_ACCESS_TOKEN", t)?; }
        }
        Ok(Self { http, token, version: s.get("LI_API_VERSION").unwrap_or("202511").to_string() })
    }

    /// GET with a pre-built Rest.li query string (parentheses must stay unencoded).
    async fn get(&self, path_and_query: &str) -> Result<Value> {
        let r = self.http.get(format!("https://api.linkedin.com/rest/{path_and_query}"))
            .bearer_auth(&self.token).header("LinkedIn-Version", &self.version).header("X-Restli-Protocol-Version", "2.0.0")
            .send().await?;
        let status = r.status();
        let v: Value = r.json().await.unwrap_or(json!({}));
        if !status.is_success() {
            let msg = v["message"].as_str().unwrap_or("LinkedIn API error");
            if status.as_u16() == 403 { bail!("403 {msg} — the app isn't approved for this data yet (Community Management API)."); }
            if status.as_u16() == 401 { bail!("401 {msg} — run `igaudit linkedin-login` again."); }
            bail!("{status} {msg}");
        }
        Ok(v)
    }
}

fn restli_range(a: NaiveDate, b: NaiveDate) -> String {
    format!("(start:(day:{},month:{},year:{}),end:(day:{},month:{},year:{}))", a.day(), a.month(), a.year(), b.day(), b.month(), b.year())
}

fn elems(v: &Value) -> Vec<Value> { v["elements"].as_array().cloned().unwrap_or_default() }

fn month_bounds(ym: &str) -> Result<(NaiveDate, NaiveDate, NaiveDate)> {
    let first = NaiveDate::parse_from_str(&format!("{ym}-01"), "%Y-%m-%d").context("month must be YYYY-MM")?;
    let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
    let today = Utc::now().with_timezone(&ist()).date_naive();
    Ok((first, next.min(today), (next - Duration::days(1)).min(today - Duration::days(1))))
}

async fn member_month(li: &Li, ym: &str) -> Result<Value> {
    let (first, excl_end, last) = month_bounds(ym)?;
    let range = restli_range(first, excl_end);
    let mut totals = Map::new();
    let mut daily: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for (qt, key) in [("IMPRESSION", "impressions"), ("MEMBERS_REACHED", "members_reached"), ("REACTION", "reactions"), ("COMMENT", "comments"), ("RESHARE", "reshares")] {
        let agg = if qt == "MEMBERS_REACHED" { "TOTAL" } else { "DAILY" };
        let v = li.get(&format!("memberCreatorPostAnalytics?q=me&queryType={qt}&aggregation={agg}&dateRange={range}")).await?;
        let mut total = 0.0;
        for e in elems(&v) {
            let c = e["count"].as_f64().unwrap_or(0.0);
            total += c;
            if agg == "DAILY" {
                let s = &e["dateRange"]["start"];
                if let (Some(y), Some(m), Some(d)) = (s["year"].as_i64(), s["month"].as_i64(), s["day"].as_i64()) {
                    daily.entry(format!("{y:04}-{m:02}-{d:02}")).or_default().insert(key.into(), c.into());
                }
            }
        }
        totals.insert(key.into(), total.into());
    }
    // followers: lifetime count + daily new followers
    let lifetime = li.get("memberFollowersCount?q=me").await.ok().and_then(|v| elems(&v).first().and_then(|e| e["memberFollowersCount"].as_f64()));
    let mut new_f = 0.0;
    if let Ok(v) = li.get(&format!("memberFollowersCount?q=dateRange&dateRange={range}")).await {
        for e in elems(&v) {
            let c = e["memberFollowersCount"].as_f64().unwrap_or(0.0);
            new_f += c;
            let s = &e["dateRange"]["start"];
            if let (Some(y), Some(m), Some(d)) = (s["year"].as_i64(), s["month"].as_i64(), s["day"].as_i64()) {
                daily.entry(format!("{y:04}-{m:02}-{d:02}")).or_default().insert("new_followers".into(), c.into());
            }
        }
    }
    let f = |t: &Map<String, Value>, k: &str| t.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let engagements = f(&totals, "reactions") + f(&totals, "comments") + f(&totals, "reshares");
    let imp = f(&totals, "impressions");
    totals.insert("engagements".into(), engagements.into());
    totals.insert("engagement_rate".into(), if imp > 0.0 { json!(engagements / imp * 100.0) } else { Value::Null });
    totals.insert("new_followers".into(), new_f.into());
    totals.insert("followers".into(), lifetime.map_or(Value::Null, Value::from));

    let daily: Vec<Value> = daily.into_iter().map(|(d, mut m)| {
        let e = ["reactions", "comments", "reshares"].iter().map(|k| m.get(*k).and_then(Value::as_f64).unwrap_or(0.0)).sum::<f64>();
        m.insert("date".into(), d.into());
        m.insert("engagements".into(), e.into());
        Value::Object(m)
    }).collect();
    let me = li.http.get("https://api.linkedin.com/v2/userinfo").bearer_auth(&li.token).send().await.ok();
    let name = match me { Some(r) => r.json::<Value>().await.ok().and_then(|v| v["name"].as_str().map(str::to_string)), None => None };
    Ok(json!({
        "month": ym, "source": "api",
        "account": {"type": "member", "name": name.unwrap_or_else(|| "My profile".into())},
        "period": {"start": first.format("%Y-%m-%d").to_string(), "end": last.format("%Y-%m-%d").to_string()},
        "fetched_at": Utc::now().with_timezone(&ist()).to_rfc3339(),
        "totals": totals, "daily": daily, "top_posts": [], "demographics": [],
    }))
}

async fn org_month(li: &Li, org_id: &str, ym: &str) -> Result<Value> {
    let (first, excl_end, last) = month_bounds(ym)?;
    let ms = |d: NaiveDate| d.and_time(NaiveTime::MIN).and_utc().timestamp_millis();
    let urn = pct_encode(&format!("urn:li:organization:{org_id}"));
    let ti = format!("(timeRange:(start:{},end:{}),timeGranularityType:DAY)", ms(first), ms(excl_end));
    let shares = li.get(&format!("organizationalEntityShareStatistics?q=organizationalEntity&organizationalEntity={urn}&timeIntervals={ti}")).await?;
    let foll = li.get(&format!("organizationalEntityFollowerStatistics?q=organizationalEntity&organizationalEntity={urn}&timeIntervals={ti}")).await.unwrap_or(json!({}));
    let size = li.get(&format!("networkSizes/{urn}?edgeType=COMPANY_FOLLOWED_BY_MEMBER")).await.ok().and_then(|v| v["firstDegreeSize"].as_f64());
    let mut daily: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut tot: BTreeMap<&str, f64> = BTreeMap::new();
    let day = |e: &Value| e["timeRange"]["start"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.date_naive().format("%Y-%m-%d").to_string());
    for e in elems(&shares) {
        let t = &e["totalShareStatistics"];
        let row = daily.entry(day(&e).unwrap_or_default()).or_default();
        for (src, k) in [("impressionCount", "impressions"), ("uniqueImpressionsCount", "members_reached"), ("likeCount", "reactions"), ("commentCount", "comments"), ("shareCount", "reshares"), ("clickCount", "clicks"), ("engagement", "engagement_rate_day")] {
            let c = t[src].as_f64().unwrap_or(0.0);
            row.insert(k.into(), c.into());
            *tot.entry(k).or_default() += c;
        }
    }
    let mut new_f = 0.0;
    for e in elems(&foll) {
        let g = &e["followerGains"];
        let c = g["organicFollowerGain"].as_f64().unwrap_or(0.0) + g["paidFollowerGain"].as_f64().unwrap_or(0.0);
        new_f += c;
        daily.entry(day(&e).unwrap_or_default()).or_default().insert("new_followers".into(), c.into());
    }
    let eng = tot.get("reactions").unwrap_or(&0.0) + tot.get("comments").unwrap_or(&0.0) + tot.get("reshares").unwrap_or(&0.0) + tot.get("clicks").unwrap_or(&0.0);
    let imp = *tot.get("impressions").unwrap_or(&0.0);
    Ok(json!({
        "month": ym, "source": "api", "account": {"type": "organization", "id": org_id},
        "period": {"start": first.format("%Y-%m-%d").to_string(), "end": last.format("%Y-%m-%d").to_string()},
        "fetched_at": Utc::now().with_timezone(&ist()).to_rfc3339(),
        "totals": {"impressions": imp, "members_reached": tot.get("members_reached"), "reactions": tot.get("reactions"),
                   "comments": tot.get("comments"), "reshares": tot.get("reshares"), "clicks": tot.get("clicks"),
                   "engagements": eng, "engagement_rate": if imp > 0.0 { Some(eng / imp * 100.0) } else { None },
                   "new_followers": new_f, "followers": size},
        "daily": daily.into_iter().filter(|(d, _)| !d.is_empty()).map(|(d, mut m)| { m.insert("date".into(), d.into()); Value::Object(m) }).collect::<Vec<_>>(),
        "top_posts": [], "demographics": [],
    }))
}

/// API pull for one month: personal profile, plus the company page when LI_ORG_ID is set.
pub async fn monthly(dir: &Path, ym: &str) -> Result<()> {
    let s = Settings::load(dir)?;
    let li = Li::new(dir, &s).await?;
    let v = member_month(&li, ym).await?;
    let p = save(dir, false, ym, &v)?;
    println!("✓ LinkedIn profile {ym}: {} impressions → {}", v["totals"]["impressions"], p.display());
    if let Some(org) = s.get("LI_ORG_ID") {
        let v = org_month(&li, org, ym).await?;
        let p = save(dir, true, ym, &v)?;
        println!("✓ LinkedIn page {ym}: {} impressions → {}", v["totals"]["impressions"], p.display());
    }
    Ok(())
}

fn months_in(d: &Path) -> Vec<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    files.iter().filter_map(|p| serde_json::from_str::<Value>(&fs::read_to_string(p).ok()?).ok()).collect()
}

pub fn load(dir: &Path) -> Value {
    json!({"configured": configured(dir), "months": months_in(&out_dir(dir, false)), "org_months": months_in(&out_dir(dir, true))})
}

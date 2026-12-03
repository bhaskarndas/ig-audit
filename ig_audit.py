#!/usr/bin/env python3
"""
ig_audit.py — monthly Instagram audit fetcher (your own mini "Supermetrics").

Pulls one calendar month of Insights for each Instagram professional account
via the official Instagram Graph API and writes a JSON file per month:
    reports/YYYY-MM.json

Usage:
    python3 ig_audit.py                  # audits LAST calendar month
    python3 ig_audit.py YYYY-MM          # audits a specific month
    python3 ig_audit.py --refresh-token  # extend every handle's token by 60 days

Auth (see .env.example), either:
  A) Facebook login: one shared IG_TOKEN + IG_ID_<NAME> per handle, IG_API_HOST=graph.facebook.com
  B) Instagram login: IG_TOKEN_<NAME> per handle, IG_API_HOST=graph.instagram.com

Setup: copy .env.example to .env and fill it in (see README.md).
Requires: Python 3.9+, `pip install requests`
"""
import json
import os
import sys
import calendar
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

import requests

HERE = Path(__file__).resolve().parent
API = None  # set in main() from IG_API_HOST
IST = timezone(timedelta(hours=5, minutes=30))


def load_env():
    env = {}
    p = HERE / ".env"
    if not p.exists():
        sys.exit("Missing .env — copy .env.example to .env and fill it in.")
    for line in p.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#") and "=" in line:
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip()
    return env


def get(path, token, **params):
    params["access_token"] = token
    r = requests.get(f"{API}/{path}", params=params, timeout=30)
    data = r.json()
    if "error" in data:
        raise RuntimeError(f"{path}: {data['error'].get('message')}")
    return data


def refresh_tokens(env):
    """Extend tokens by ~60 days (Facebook: fb_exchange_token; Instagram: ig_refresh_token)."""
    host = env.get("IG_API_HOST", "graph.facebook.com")
    p = HERE / ".env"
    lines = p.read_text().splitlines()
    for i, l in enumerate(lines):
        if not (l.startswith("IG_TOKEN") and "=" in l):
            continue
        k, tok = l.split("=", 1)
        if not tok.strip():
            continue
        if "facebook" in host:
            d = requests.get(f"https://{host}/oauth/access_token", params={
                "grant_type": "fb_exchange_token", "client_id": env["META_APP_ID"],
                "client_secret": env["META_APP_SECRET"], "fb_exchange_token": tok.strip()}, timeout=30).json()
        else:
            d = requests.get(f"https://{host}/refresh_access_token", params={
                "grant_type": "ig_refresh_token", "access_token": tok.strip()}, timeout=30).json()
        if "access_token" in d:
            lines[i] = f"{k}={d['access_token']}"
            print(f"✓ refreshed {k}")
        else:
            print(f"✗ {k}: {d.get('error', d)}")
    p.write_text("\n".join(lines) + "\n")


def month_bounds(ym):
    y, m = map(int, ym.split("-"))
    start = datetime(y, m, 1, tzinfo=IST)
    last = calendar.monthrange(y, m)[1]
    end = datetime(y, m, last, 23, 59, 59, tzinfo=IST)
    return start, end


def total_value_metrics(ig_id, token, start, end, metrics):
    """Account-level totals for the period (metric_type=total_value)."""
    out = {}
    for metric in metrics:  # one call each: some metrics fail on small accounts
        try:
            d = get(f"{ig_id}/insights", token, metric=metric, period="day",
                    metric_type="total_value",
                    since=int(start.timestamp()), until=int(end.timestamp()) + 1)
            item = d["data"][0]
            out[metric] = item.get("total_value", {}).get("value")
        except Exception as e:  # noqa: BLE001
            out[metric] = None
            out.setdefault("_errors", {})[metric] = str(e)
    return out


def follows_breakdown(ig_id, token, start, end):
    """Follows vs unfollows in the period (only available for accounts with 100+ followers)."""
    try:
        d = get(f"{ig_id}/insights", token, metric="follows_and_unfollows", period="day",
                metric_type="total_value", breakdown="follow_type",
                since=int(start.timestamp()), until=int(end.timestamp()) + 1)
        res = {}
        for b in d["data"][0]["total_value"].get("breakdowns", []):
            for r in b.get("results", []):
                res[r["dimension_values"][0].lower()] = r["value"]
        return res
    except Exception as e:  # noqa: BLE001
        return {"_error": str(e)}


def month_media(ig_id, token, start, end):
    """Posts published in the month, each with its own insights."""
    posts, url_path = [], f"{ig_id}/media"
    params = {"fields": "id,caption,media_type,media_product_type,permalink,timestamp,like_count,comments_count", "limit": 50}
    while url_path:
        d = get(url_path, token, **params)
        stop = False
        for m in d.get("data", []):
            ts = datetime.strptime(m["timestamp"], "%Y-%m-%dT%H:%M:%S%z")
            if ts < start:
                stop = True
                break
            if ts <= end:
                posts.append(m)
        nxt = d.get("paging", {}).get("next")
        if stop or not nxt:
            break
        url_path, params = nxt.replace(API + "/", "").split("?")[0], dict(
            p.split("=", 1) for p in nxt.split("?", 1)[1].split("&") if not p.startswith("access_token="))
    for m in posts:
        is_reel = m.get("media_product_type") == "REELS"
        metrics = "reach,saved,shares,total_interactions,views" + ("" if is_reel else ",profile_visits")
        try:
            ins = get(f"{m['id']}/insights", token, metric=metrics)
            m["insights"] = {i["name"]: i["values"][0]["value"] for i in ins.get("data", [])}
        except Exception as e:  # noqa: BLE001
            m["insights"] = {"_error": str(e)}
        m["caption"] = (m.get("caption") or "")[:140]
    return posts


def audit_account(ig_id, token, ym):
    start, end = month_bounds(ym)
    profile = get(ig_id, token, fields="username,name,biography,followers_count,media_count,website")
    totals = total_value_metrics(ig_id, token, start, end, [
        "reach", "views", "accounts_engaged", "total_interactions", "likes", "comments",
        "saves", "shares", "profile_views", "profile_links_taps", "website_clicks",
    ])
    posts = month_media(ig_id, token, start, end)
    reels = [p for p in posts if p.get("media_product_type") == "REELS"]
    best = max(posts, key=lambda p: (p.get("insights", {}).get("reach") or 0), default=None)
    return {
        "month": ym,
        "fetched_at": datetime.now(IST).isoformat(timespec="seconds"),
        "username": profile.get("username"),
        "followers_now": profile.get("followers_count"),
        "media_count": profile.get("media_count"),
        "bio": profile.get("biography"),
        "follows": follows_breakdown(ig_id, token, start, end),
        "totals": totals,
        "posts_published": len(posts),
        "reels_published": len(reels),
        "best_post": best and {"permalink": best["permalink"], "caption": best["caption"],
                               "type": best.get("media_product_type"), "insights": best.get("insights")},
        "posts": posts,
    }


def last_month():
    first_this = date.today().replace(day=1)
    return (first_this - timedelta(days=1)).strftime("%Y-%m")


def main():
    global API
    env = load_env()
    API = f"https://{env.get('IG_API_HOST', 'graph.facebook.com')}/{env.get('IG_API_VERSION', 'v24.0')}"
    if "--refresh-token" in sys.argv:
        return refresh_tokens(env)
    ym = next((a for a in sys.argv[1:] if not a.startswith("-")), last_month())
    shared = env.get("IG_TOKEN", "")
    names = {k.split("_", 2)[2] for k in env if k.startswith(("IG_TOKEN_", "IG_ID_")) and env[k]}
    handles = {}
    for n in sorted(names):
        tok = env.get(f"IG_TOKEN_{n}") or shared
        handles[n.lower()] = (env.get(f"IG_ID_{n}", "me"), tok)
    if not handles:
        sys.exit("No IG_ID_<NAME> / IG_TOKEN_<NAME> entries in .env")
    report = {"month": ym, "accounts": []}
    for name, (ig_id, token) in handles.items():
        try:
            acct = audit_account(ig_id, token, ym)
            acct["label"] = name
            report["accounts"].append(acct)
            print(f"✓ {name} (@{acct['username']})")
        except Exception as e:  # noqa: BLE001
            report["accounts"].append({"label": name, "error": str(e)})
            print(f"✗ {name}: {e}")
    out = HERE / "reports" / f"{ym}.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(report, indent=2, ensure_ascii=False))
    print(f"Saved {out}")


if __name__ == "__main__":
    main()

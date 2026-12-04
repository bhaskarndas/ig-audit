#!/usr/bin/env python3
"""
deep_audit.py — pull everything the Instagram API offers for an in-depth profile analysis.

    python3 deep_audit.py            # last 90 days of posts, both handles
    python3 deep_audit.py --days 180

Writes, per handle (git-ignored, stays on this Mac):
    reports/deep/<username>.json     profile, every post with full caption, hashtags, format,
                                     metrics, Reel watch metrics, and comment texts
    reports/deep/<username>/thumbs/  post thumbnails + profile picture (for visual-branding review)

Uses the same .env as ig_audit.py. Read-only.
Not available from Instagram's API: Story highlights, and the video itself (so "first 3 seconds"
is judged from the opening caption line, the thumbnail and Reel watch/skip metrics).
"""
import json
import re
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

import requests

import ig_audit as base

HERE = Path(__file__).resolve().parent
OUT = HERE / "reports" / "deep"
HASHTAG = re.compile(r"#(\w+)", re.UNICODE)

MEDIA_FIELDS = ("id,caption,media_type,media_product_type,permalink,timestamp,like_count,"
                "comments_count,thumbnail_url,media_url,is_shared_to_feed")
REEL_EXTRA = ["ig_reels_avg_watch_time", "ig_reels_video_view_total_time", "reels_skip_rate"]
COMMON = ["reach", "views", "saved", "shares", "total_interactions", "likes", "comments"]


def insights(media, token):
    is_reel = media.get("media_product_type") == "REELS"
    metrics = COMMON + (REEL_EXTRA if is_reel else ["profile_visits", "follows"])
    out = {}
    # ask all at once; if Meta rejects one metric, fall back to one-by-one
    try:
        d = base.get(f"{media['id']}/insights", token, metric=",".join(metrics))
        return {i["name"]: i["values"][0]["value"] for i in d.get("data", [])}
    except Exception:  # noqa: BLE001
        for m in metrics:
            try:
                d = base.get(f"{media['id']}/insights", token, metric=m)
                out[m] = d["data"][0]["values"][0]["value"]
            except Exception:  # noqa: BLE001
                pass
    return out


def comments(media_id, token, limit=50):
    try:
        d = base.get(f"{media_id}/comments", token, fields="text,timestamp,like_count", limit=limit)
        return [{"text": c.get("text", ""), "likes": c.get("like_count", 0), "at": c.get("timestamp")}
                for c in d.get("data", [])]
    except Exception:  # noqa: BLE001
        return []


def media_since(ig_id, token, since):
    items, path, params = [], f"{ig_id}/media", {"fields": MEDIA_FIELDS, "limit": 50}
    while path:
        d = base.get(path, token, **params)
        stop = False
        for m in d.get("data", []):
            if datetime.strptime(m["timestamp"], "%Y-%m-%dT%H:%M:%S%z") < since:
                stop = True
                break
            items.append(m)
        nxt = d.get("paging", {}).get("next")
        if stop or not nxt:
            break
        path = nxt.replace(base.API + "/", "").split("?")[0]
        params = dict(p.split("=", 1) for p in nxt.split("?", 1)[1].split("&") if not p.startswith("access_token="))
    return items


def save_image(url, dest):
    try:
        r = requests.get(url, timeout=30)
        if r.ok:
            dest.write_bytes(r.content)
            return dest.name
    except Exception:  # noqa: BLE001
        pass
    return None


def fmt(m):
    if m.get("media_product_type") == "REELS":
        return "Reel"
    if m.get("media_type") == "CAROUSEL_ALBUM":
        return "Carousel"
    if m.get("media_type") == "VIDEO":
        return "Video"
    return "Image"


def deep(ig_id, token, days):
    since = datetime.now(timezone.utc) - timedelta(days=days)
    profile = base.get(ig_id, token, fields="username,name,biography,website,followers_count,follows_count,"
                                             "media_count,profile_picture_url")
    user = profile["username"]
    tdir = OUT / user / "thumbs"
    tdir.mkdir(parents=True, exist_ok=True)
    if profile.get("profile_picture_url"):
        profile["profile_picture_file"] = save_image(profile["profile_picture_url"], tdir / "_profile.jpg")
    posts = []
    for m in media_since(ig_id, token, since):
        cap = m.get("caption") or ""
        lines = [l.strip() for l in cap.splitlines() if l.strip()]
        p = {
            "id": m["id"], "permalink": m.get("permalink"), "timestamp": m["timestamp"], "format": fmt(m),
            "media_type": m.get("media_type"), "product_type": m.get("media_product_type"),
            "caption": cap, "hook_line": lines[0] if lines else "", "caption_words": len(cap.split()),
            "hashtags": HASHTAG.findall(cap), "likes": m.get("like_count"), "comments_count": m.get("comments_count"),
            "insights": insights(m, token), "comments": comments(m["id"], token) if m.get("comments_count") else [],
        }
        img = m.get("thumbnail_url") or (m.get("media_url") if m.get("media_type") == "IMAGE" else None)
        if img:
            p["thumb_file"] = save_image(img, tdir / f"{m['id']}.jpg")
        posts.append(p)
    data = {"fetched_at": datetime.now(base.IST).isoformat(timespec="seconds"), "days": days,
            "profile": profile, "posts": posts,
            "not_available_from_api": ["story highlights", "video frames/audio (first 3 seconds judged from "
                                       "hook line, thumbnail and Reel watch/skip metrics)"]}
    for k in ("profile_picture_url",):
        data["profile"].pop(k, None)  # signed URLs expire; the file is saved instead
    (OUT / f"{user}.json").write_text(json.dumps(data, indent=2, ensure_ascii=False))
    return user, len(posts)


def main():
    env = base.load_env()
    base.API = f"https://{env.get('IG_API_HOST', 'graph.facebook.com')}/{env.get('IG_API_VERSION', 'v24.0')}"
    days = int(sys.argv[sys.argv.index("--days") + 1]) if "--days" in sys.argv else 90
    shared = env.get("IG_TOKEN", "")
    names = sorted({k.split("_", 2)[2] for k in env if k.startswith(("IG_TOKEN_", "IG_ID_")) and env[k]})
    OUT.mkdir(parents=True, exist_ok=True)
    for n in names:
        ig_id, tok = env.get(f"IG_ID_{n}", "me"), env.get(f"IG_TOKEN_{n}") or shared
        try:
            user, count = deep(ig_id, tok, days)
            print(f"✓ @{user}: {count} posts from the last {days} days → reports/deep/{user}.json")
        except Exception as e:  # noqa: BLE001
            print(f"✗ {n.lower()}: {e}")


if __name__ == "__main__":
    main()

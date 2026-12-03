#!/usr/bin/env python3
"""Flatten every reports/YYYY-MM.json into two CSVs for the web report:
    reports/monthly.csv  one row per handle per month
    reports/posts.csv    one row per post
"""
import csv
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
REP = HERE / "reports"

M_COLS = ["month", "handle", "followers", "reach", "views", "accounts_engaged", "interactions",
          "likes", "comments", "saves", "shares", "profile_views", "link_taps",
          "follows", "unfollows", "posts", "reels"]
P_COLS = ["post_id", "handle", "date", "type", "reach", "views", "interactions", "shares", "saves",
          "caption", "permalink"]


def main():
    months, posts = [], []
    for f in sorted(REP.glob("[0-9][0-9][0-9][0-9]-[0-9][0-9].json")):
        r = json.loads(f.read_text())
        for a in r.get("accounts", []):
            if "error" in a:
                continue
            t, fo = a.get("totals", {}), a.get("follows", {})
            months.append({
                "month": r["month"], "handle": "@" + a["username"], "followers": a.get("followers_now"),
                "reach": t.get("reach"), "views": t.get("views"), "accounts_engaged": t.get("accounts_engaged"),
                "interactions": t.get("total_interactions"), "likes": t.get("likes"), "comments": t.get("comments"),
                "saves": t.get("saves"), "shares": t.get("shares"), "profile_views": t.get("profile_views"),
                "link_taps": t.get("profile_links_taps"), "follows": fo.get("follower"),
                "unfollows": fo.get("non_follower"), "posts": a.get("posts_published"),
                "reels": a.get("reels_published"),
            })
            for p in a.get("posts", []):
                i = p.get("insights", {})
                posts.append({
                    "post_id": p["id"], "handle": "@" + a["username"], "date": p["timestamp"][:10],
                    "type": "Reel" if p.get("media_product_type") == "REELS" else "Post",
                    "reach": i.get("reach"), "views": i.get("views"), "interactions": i.get("total_interactions"),
                    "shares": i.get("shares"), "saves": i.get("saved"),
                    "caption": (p.get("caption") or "").replace("\n", " ")[:90], "permalink": p.get("permalink"),
                })
    for name, cols, rows in (("monthly.csv", M_COLS, months), ("posts.csv", P_COLS, posts)):
        with open(REP / name, "w", newline="") as fh:
            w = csv.DictWriter(fh, fieldnames=cols)
            w.writeheader()
            w.writerows(rows)
        print(f"{name}: {len(rows)} rows")


if __name__ == "__main__":
    main()

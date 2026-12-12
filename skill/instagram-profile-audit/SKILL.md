---
name: instagram-profile-audit
description: In-depth, data-backed Instagram profile audit for Bhaskar's handles (@meditative_urban_monk, @healthy_homes_ambassador) from the ig-audit repo's deep data. Produces a strategy doc, a post-by-post table and a 30-day plan.
---

# Instagram profile audit

Use when asked to analyse an Instagram profile in depth, review content performance, or make a
content plan for one of the handles that the `ig-audit` project tracks.

## Inputs

- Repo on the Mac: `~/rust_projects/creator-pulse` (GitHub `bhaskarndas/creator-pulse`).
- Fresh data: the user runs `./target/release/igaudit deep` (Rust) in Terminal. The device shell cannot reach Instagram.
  It writes `reports/deep/<username>.json` and `reports/deep/<username>/thumbs/*.jpg`.
- Monthly totals: `reports/YYYY-MM.json`. These are account-level reach and follows.
- Optional: screenshots from the user of the profile header and the highlights row. The API
  doesn't provide highlights.
- Never open or print `.env`.

Stage the JSON files plus the profile picture and 10–15 thumbnails. Pick the top and bottom
performers plus a spread of the rest. Look at the images yourself: visual-branding claims must come
from what you saw.

## Compute first, in Rust code (igcore), never by eye

For each post derive these:
- `format`
- `topic`: your own 2–4 word label
- `hook`: the caption's first line
- `reach`, `views`, `likes`, `comments`, `shares`, `saves`
- `eng_rate` = total_interactions / reach
- `share_rate` and `save_rate` per 1,000 reached
- `profile_visits` and `follows` for posts that aren't Reels
- For Reels: `avg_watch_s` = ig_reels_avg_watch_time / 1000, `skip_rate` (reels_skip_rate)
- weekday and hour, in IST
- caption length
- `hashtags_n`
- `cta_type`: none / follow / save / share / comment / link / DM

Then aggregate:
- mean, median and n by format
- by topic cluster
- by hook style: question / bold claim / number / personal story / "how to" / statement
- by CTA type, weekday and posting gap
- hashtag frequency, with average reach when each tag is present vs absent (n≥3 only)
- comment themes, coded by emotion: relatability / motivation / authority / curiosity / gratitude / question

With n < 5, say "too few posts to conclude", and treat it as a direction, not a finding. Name
specific posts by date and topic as evidence.

## Judgement rules

- Every claim cites a number or a named post. No generic advice ("be consistent", "use trending
  audio") unless it's tied to this account's data.
- First 3 seconds: judge from the hook line, the cover image, `reels_skip_rate` and `avg_watch_s`.
  Say plainly that the video itself wasn't watched.
- 5-second test: read the bio + name + top 9 thumbnails as a stranger would. Ask: who is this for,
  what will I get, and why follow now?
- Niche cohesion: share of posts in the top 2 topic clusters, and the visual consistency you saw.
- Schedule: recommend days and times from this account's best-performing slots. If the data is too
  thin to tell, say so and give a test schedule instead.
- Hashtags: flag broad, very large tags with no reach benefit, tags that don't match the niche, and
  tag sets reused on every post.

## Outputs (one set per handle)

1. **Strategy doc** (Claude Docs), with these sections:
   - Snapshot (key numbers)
   - Profile & 5-second test
   - Content formats
   - Hooks
   - Frequency & schedule
   - Cohesion & niche
   - Visual branding
   - Audience response
   - Captions & CTAs
   - Hashtags
   - What's working / What's not / Fix immediately (ranked by impact) / Keep doing / New angles to test

   Each section gives the finding, then the evidence, then the action.
2. **Post-by-post table** (Claude Sheet, one tab per handle). Columns:
   - Date, Format, Topic, Hook
   - Reach, Views, Likes, Comments, Shares, Saves
   - Eng. rate, Avg watch (s), Skip rate, Hashtags
   - What worked, What didn't, Improve
   - Link
3. **30-day plan**, in the same doc, as a table. Columns:
   - Day/date, Format, Topic/angle, Hook (written out)
   - Caption direction, CTA
   - Goal: reach / follows / saves / trust
   - Why: the data point behind it
4. **Dashboard feed**: write `recommendations/<username>.json` in the repo.
   - Shape: `{generated_at, handle, summary, fixes:[...], keep:[...], test:[...], tips:[{text, why}], schedule:[{day, time, format}]}`
   - The desktop and local dashboard shows these and rotates the `tips` as pop-ups.

## Finish

Check that the totals and rates quoted in the doc match the data. Then reply with:
- 3 lines per handle: the biggest win, the biggest fix, and the first post to make
- the links to each output

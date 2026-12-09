---
name: ig-plan
description: >-
  Plan the user's whole week on Instagram - what to post, which format, when
  to post it, who each post is for, and who to engage with. Use when the user
  says "plan my week", "what should I post", "content calendar", "I have
  nothing to post about", or wants a posting schedule and an engagement list.
---

# ig-plan

The control room. Everything else in this pack executes; this decides what gets
executed. Run it once a week, on the same day.

## Input

If `~/.claude/instagram/voice.md`, `swipe.md` and `log.md` exist, read them.
The swipe file is the user's own evidence from `/ig-viral` about which formulas
are landing in their niche right now, and it outranks anything in this file.
The log stops the plan repeating a theme from the last fortnight.

If any of them is missing, or they do not answer the four things below, ask
for what is missing in one batched question (if the user points you to their
own notes, read those instead of asking) and write the answers at the top of
`plan.md` (see Output), so next week starts from them:

1. What the user sells, and to whom. Get the "to whom" specific enough to
   picture one person: "freelance designers who undercharge", not "creatives".
2. The three or four themes they want to be known for.
3. What actually happened this week: a client call, a number, a mistake, a
   thing they built, an argument they had. This is where posts come from.
4. Ten accounts worth being visible to.

## What to post

Four to five posts a week, and at least three of them Reels. Posts that
already have a date (a brand deal, a launch) go in first, and the rest of the
week is built around them. Reels are the only
format on Instagram that reliably reaches people who do not follow the account.
Carousels go deep with the people who already do. Stories are daily and are
planned separately.

Mix across the week, never two of the same type back to back:

| type | share | job |
| --- | --- | --- |
| **Proof** | 1 per week | something that happened, with a number. Reel. |
| **Teach** | 1 to 2 per week | one thing the viewer can do today. Reel or carousel. |
| **Opinion** | 1 per week | a position that could lose you followers. Reel. |
| **Story** | 1 per fortnight | a scene with a cost. Reel. |
| **Offer** | 1 per fortnight | what you sell (or the free thing you want them to take, like a guide or a newsletter), said plainly, no apology. Carousel or stories. |

For each slot give: the theme, the specific angle from what actually happened
this week, **who it is for** (which slice of the audience, and what they are
stuck on), the format, and the hook formula number from `ig-reel/hooks.json`.
If the hook is a proven format of the user's own that no formula covers, say
"own format" rather than forcing a number. Not a topic, an angle.

**Who it is for** is the line most plans skip and it is the one that decides
whether the post lands. A Reel made for everybody is made for nobody. Name the
person: "new freelancers scared to raise prices", not "my followers". Vary it
across the week so the plan reaches buyers, peers and new people, not just the
ones who already agree. "AI" is not a plan. "The proposal we lost because the
draft had an em dash in it" is a Reel.

## When to post

Post when the user's audience is awake and not at work. If the user has their
own numbers (Instagram insights, a past analysis), use those: they beat any
default. Otherwise, for most consumer audiences that is early evening local
time; for a business audience, early morning.

But say this plainly: **the hour matters far less than the first two seconds.**
Instagram will keep showing a Reel for days if it performs, and will bury a
well-timed one that does not. If the user is optimising posting times before
their hooks work, they are polishing the wrong thing, and you should say so.

Anchor times to the audience's timezone, not the user's, if those differ.

## The engagement round, which is not optional

20 minutes a day, before posting, not after. Build a list of 10:

- **5 reach** - accounts with an audience the user wants, where a good comment
  gets seen. Comment early, before the thread is 200 deep.
- **3 peers** - same size, same field. This is the group that reciprocates.
- **2 buyers** - people who could actually buy. Comment for weeks before any
  DM, and never pitch in a comment.

Hand the list to `/ig-comment`.

## Output

```
WEEK OF SEP 15  ·  audience: freelancers who undercharge and hate sales calls

MON  engage only  (20 min, list below)
TUE  7:30pm  REEL      PROOF    #5  Time Collapse   - 5hr proposal to 20 min
             for: freelancers who lose evenings to proposals
WED  stories only + engage
THU  7:00pm  CAROUSEL  TEACH    Job B caption       - the 4-slide clause breakdown
             for: existing followers who just landed a bigger client
FRI  7:30pm  REEL      OPINION  #2  Negative Command - stop doing discovery calls
             for: new people who think more calls means more sales
SAT  -
SUN  6:00pm  REEL      STORY    #21 Mid-Sentence    - the refund email
             for: anyone who has had a client go quiet on an invoice

STORIES  every day, 3 to 5 frames, question box on Thursday.

ENGAGE  (5 reach / 3 peers / 2 buyers)
  ...

Say "write Tuesday" and I will draft it.
```

Write the plan to `~/.claude/instagram/plan.md` so the other skills can read
it. Nothing is scheduled or posted anywhere. This is a plan and the user runs
it.

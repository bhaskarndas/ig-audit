# Creator Pulse — social growth analytics (Rust)

Monthly audits, an in-depth analyser, a dashboard and an AI advisor for your social accounts.
Instagram is live; YouTube and LinkedIn pages are ready for their connectors.

Reads your own Instagram professional accounts through Meta's official Graph API, keeps monthly
reports on your computer, shows them in a dashboard (browser or desktop app), and can ask Claude
for advice based on your real numbers.

```
crates/igcore    library: Graph API client, monthly audit, deep pull, CSV, Claude "ask", Studio writers
crates/igaudit   command-line tool + local web server
crates/igtools   offline writing tools (hook score, beat sheet, humanizer, AI check, caption lint,
                 swipe file); also the `ig-tools` command
app/             Tauri desktop app (Creator Pulse.app)
web/             dashboard UI (HTML/CSS/JS + bundled Chart.js), also an installable web app
skill/           the analysis skill used to write recommendations/<handle>.json
```

## Setup

1. Each handle must be a **Professional account** linked to a **Facebook Page**.
2. Create a Meta app (developers.facebook.com → My Apps → Create App → "Manage messaging &
   content on Instagram"), add `instagram_basic`, `instagram_manage_insights`, `pages_show_list`,
   `pages_read_engagement`, `business_management`.
3. In Graph API Explorer generate a token, extend it in the Access Token Debugger, and get each
   account ID from `me/accounts?fields=name,instagram_business_account`.
4. `cp .env.example .env` and fill it in yourself — never paste keys into a chat.
5. Build: `cargo build --release` (the tool is `target/release/igaudit`).

## Use

```bash
./target/release/igaudit monthly 2026-11      # one month → reports/2026-11.json
./target/release/igaudit deep                 # last 90 days, full detail → reports/deep/
./target/release/igaudit serve                # dashboard at http://localhost:8000
./target/release/igaudit ask "Which hooks work best on Urban Monk?" --handle meditative_urban_monk
./target/release/igaudit run-monthly          # refresh token + last month + CSV
```

Desktop app: `cargo install tauri-cli --version "^2" --locked` once, then `cd app && cargo tauri build`
→ `target/release/bundle/macos/Creator Pulse.app`.

## Studio

The Studio page (sidebar → Create → Studio) brings in the
[instagram-agent-skill](https://github.com/bhaskarndas/instagram-agent-skill) pack (MIT).

- **Write**: reel scripts, captions, carousels, stories, a weekly plan, a profile score, a
  content post-mortem, repurposing, comments, replies and DMs. Claude writes each one from the
  handle's real numbers and your voice profile, using that skill's instructions
  (`crates/igcore/skills/`). Creator Pulse then scores every hook and runs the humanizer offline.
  Needs `ANTHROPIC_API_KEY` in `.env`, like Ask.
- **Tools**: the offline checks on their own. They need no key and nothing leaves your Mac.
- **Voice**: your voice profile, saved at `~/.claude/instagram/voice.md`. It's the same file the
  Claude Code skills read.

The virality skill (`/ig-viral`) browses Instagram, so it stays a Claude Code skill. Its swipe-file
ranking is in Tools.

Website later: `igaudit export` writes `web/data.json`; upload `web/` to any static host
(this publishes your numbers and captions).

`.env`, `reports/` and `recommendations/` are git-ignored and stay on your computer.

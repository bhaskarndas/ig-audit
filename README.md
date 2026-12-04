# Creator Pulse — social growth analytics (Rust)

Monthly audits, an in-depth analyser, a dashboard and an AI advisor for your social accounts.
Instagram is live; YouTube and LinkedIn pages are ready for their connectors.

Reads your own Instagram professional accounts through Meta's official Graph API, keeps monthly
reports on your computer, shows them in a dashboard (browser or desktop app), and can ask Claude
for advice based on your real numbers.

```
crates/igcore    library: Graph API client, monthly audit, deep pull, CSV, Claude "ask"
crates/igaudit   command-line tool + local web server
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

Website later: `igaudit export` writes `web/data.json`; upload `web/` to any static host
(this publishes your numbers and captions).

`.env`, `reports/` and `recommendations/` are git-ignored and stay on your computer.

# ig-audit — your own Instagram Insights fetcher

Free alternative to Supermetrics, using Instagram's official Graph API.
A monthly scheduled job runs this on the 1st, reads `reports/YYYY-MM.json`,
and the results feed your audit sheet / report.

## One-time setup (you do this — it involves your Meta/Instagram logins)

Uses Meta's current **Instagram API with Instagram / Unified login** — no Facebook Page needed.

1. Each handle must be a **Professional account** (Creator or Business) and **public**.
2. developers.facebook.com → My Apps → Create App → use case **"Manage messaging & content on
   Instagram"**.
3. **Facebook login (Option A):** link each handle to a Facebook Page, generate a user token in Graph API Explorer, extend it, and put it plus each account ID (from `me/accounts?fields=name,instagram_business_account`) in `.env`.
   **Instagram login (Option B):** Use cases → Customize → **API setup with Instagram login** (or **Unified login**, which asks you
   to pick a business portfolio). Add permissions `instagram_business_basic` and
   `instagram_business_manage_insights`.
4. Under **Generate access tokens**, **Add account** for each handle, then **Generate token** next
   to each and log in as that handle. Dashboard tokens last 60 days.
5. `cp .env.example .env` and paste each token into its `IG_TOKEN_<NAME>=` line.
   **Type these yourself — don't paste them into a chat.**
6. Test: `pip3 install requests && python3 ig_audit.py YYYY-MM`

If Unified-login tokens are rejected on graph.instagram.com, set `IG_API_HOST=graph.facebook.com`.

## Ongoing
- Tokens last ~60 days. Run `--refresh-token` monthly (tokens must be at least 24h old) to keep
  them alive.
- Some metrics (follows/unfollows, demographics) only work for accounts with 100+ followers.

## Privacy
`.env` (keys) and `reports/` (your metrics) are git-ignored and never committed.

## Infographic dashboard (Rust)

A local web dashboard reads every `reports/YYYY-MM.json`:

```bash
cd dashboard && cargo run --release      # open http://localhost:8000
```

- `dashboard/` — small Rust (axum) server: serves `web/` and `GET /api/reports`. Listens on 127.0.0.1 only.
- `web/` — plain HTML/CSS/JS + Chart.js (bundled in `web/vendor`), installable as an app (PWA).
- **Website later:** `cargo run --release -- --export` writes `web/data.json`; upload the `web/` folder
  to any static host (Netlify, GitHub Pages). Note: that publishes your numbers and captions.
- **App later:** the site is already a PWA (Add to Home Screen); it can be wrapped with Tauri (Rust)
  for desktop or Capacitor for the app stores.

## Desktop app (Tauri, Rust)

The same `web/` dashboard as a Mac app that reads `reports/` straight from disk — no server, nothing online.

```bash
cargo install tauri-cli --version "^2" --locked   # once
cd app && cargo tauri build                        # → app/target/release/bundle/macos/IG Growth.app (+ .dmg)
```
Drag **IG Growth.app** into Applications. It reads `~/python_work/ig-audit/reports`
(set `IG_AUDIT_DIR` to use another folder). For quick testing: `cd app && cargo tauri dev`.

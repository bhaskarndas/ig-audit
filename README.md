# ig-audit — your own Instagram Insights fetcher

Free alternative to Supermetrics, using Instagram's official Graph API.
A monthly scheduled job runs this on the 1st, reads `reports/YYYY-MM.json`,
and the results feed your audit sheet / report.

## One-time setup (~20 minutes, you do this — it involves your Meta login)

1. **Both handles must be Professional accounts** (Creator or Business), each linked to a
   Facebook Page you manage (Instagram app → Settings → Account type and tools / Accounts Center).
2. Go to **developers.facebook.com → My Apps → Create App** → use case
   "Other" → type **Business**. Name it e.g. "IG Audit". This is free; the app stays in
   Development mode, which is fine for your own accounts.
3. In the app, **Add product → Instagram** (API setup *with Facebook login*).
4. Open **Tools → Graph API Explorer**, pick your app, click **Generate Access Token**, and tick:
   `instagram_basic`, `instagram_manage_insights`, `pages_show_list`, `pages_read_engagement`,
   `business_management`. Approve both Pages/Instagram accounts in the popup.
5. Turn that short-lived token into a 60-day one: **Tools → Access Token Debugger** → paste →
   **Extend Access Token**.
6. In Graph API Explorer run `me/accounts?fields=name,instagram_business_account` — each
   `instagram_business_account.id` is an Instagram account ID.
7. `cp .env.example .env` and fill in App ID + App Secret (App settings → Basic), the long-lived
   token and both account IDs. **Type these yourself — don't paste them into a chat.**
8. Test: `pip3 install requests && python3 ig_audit.py YYYY-MM`

## Ongoing
- Token lasts ~60 days. The monthly task runs `--refresh-token` each time, which keeps it alive
  as long as a run succeeds at least every 60 days.
- Some metrics (follows/unfollows, demographics) only work for accounts with 100+ followers.

## Privacy
`.env` (keys) and `reports/` (your metrics) are git-ignored and never committed.

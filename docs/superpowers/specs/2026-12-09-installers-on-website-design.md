# Installers, updates, changelog and download metrics on tallylight.dev

Date: 2026-12-09 · Status: agreed with the owner in conversation

## Goal

Installers and in-app updates come from `tallylight.dev`, not from GitHub, so the website never sends people to the app repo. Every download, update and update check is counted.

## Decisions

- **Domain:** `tallylight.dev` (Vercel project `tally-light`, repo `brunogfranca/tally-light`).
- **Files:** Vercel Blob, attached to the website project. Every version is kept forever under `releases/<version>/`; nothing is deleted. Old versions (0.1.0–0.2.0) are copied in from their GitHub releases.
- **GitHub releases stay, for history:** each version still gets a GitHub release with its changelog. It carries no installers, only a `latest.json` whose URLs point at `tallylight.dev`, so copies still on v0.2.0 (which read GitHub's latest `latest.json`) keep updating, through the website.
- **Bridge:** v0.3.0 is the first release built this way. Inside it, the updater endpoint becomes `https://tallylight.dev/updates/{{target}}/{{arch}}/{{current_version}}`.
- **Draft → publish gate kept:** a tag builds, signs and uploads to `releases/<version>/` (staged, not live). A manual "Publish" workflow makes it live: notes, `index.json`, `latest.json`, the GitHub release, and a website refresh.
- **The website always shows the latest version** (from `releases/index.json`; refreshed on publish, hourly fallback).
- **Changelog page:** `tallylight.dev/changelog`, newest first, user-facing "What's new" text. One notes file per release in the app repo, `release-notes/<version>.md`, feeds the changelog page, the GitHub release and the in-app update notes. The app's "What's new" link opens `tallylight.dev/changelog#v<version>`.
- **Download links:** `tallylight.dev/download/mac` and `/download/windows` always give the latest installer.

## Metrics

- **Events:** `download` (site download link), `update` (the updater downloading an update), `check` (the updater asking for updates; every check is logged).
- **Fields per event:** `type`, `platform`, `arch`, `version`, `cc` (country, from Vercel), `ref` (referring site's host, downloads only), `vid` (visitor code), plus the time from the event's ID.
- **Unique and total counts:** every summary has both. `vid` = first 16 hex chars of HMAC-SHA256(daily key, ip + user agent), where the daily key is HMAC-SHA256(`VISITOR_SALT_SECRET`, `YYYY-MM-DD`). Neither the IP nor the key is stored, so a `vid` can't be traced back and doesn't match across days: unique counts are per day.
- **Never stored:** IP addresses, user IDs, cookies.
- **Storage:** each event is one `XADD` to the Redis Stream `events` (Upstash). An hourly Vercel Cron job archives new events to Blob (`events/<day>/<hour>-<firstId>.jsonl`), trims them from Redis, and rebuilds the daily summaries (`stats/daily/<day>.json`) and the all-time summary (`stats/summary.json`) from the archive. Blob is the permanent record; Redis holds at most the last hour or so.
- **`/stats`:** password-protected page reading the summaries: totals and daily uniques by type, platform, version, country and referrer; versions in use from checks.
- **Logging never blocks a download or update:** if Redis fails or is slow, the redirect still happens.

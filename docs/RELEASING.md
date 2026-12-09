# Releasing Tally Light

## One-time setup (GitHub secrets)

Settings → Secrets and variables → Actions on the repo, or `gh secret set NAME` in a terminal
(type or pipe the value; never paste secrets into chats or commit them).

| Secret | What it is |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Contents of `~/.tauri/aitl-updater.key` (signs updates; the public half is in `tauri.conf.json`). Keep the file safe: losing it means installed apps can't verify new updates. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password. The current key has none: leave this secret unset (GitHub can't store an empty one). |
| `APPLE_CERTIFICATE` | Your "Developer ID Application" certificate exported as .p12, base64: `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | The password you set when exporting the .p12. |
| `APPLE_SIGNING_IDENTITY` | The certificate's name, e.g. `Developer ID Application: Your Name (TEAMID)` (`security find-identity -v -p codesigning`). |
| `APPLE_ID` | Your Apple ID email. |
| `APPLE_PASSWORD` | An app-specific password from appleid.apple.com (not your Apple ID password). |
| `APPLE_TEAM_ID` | Your 10-character Team ID (developer.apple.com → Membership). |
| `BLOB_READ_WRITE_TOKEN` | The tallylight.dev Blob store's read-write token (the `BLOB_READ_WRITE_TOKEN` variable in the Vercel project, added by the store's connection). Stages and publishes releases. Only reaches this one store. If it's rotated in Vercel, update this copy. |
| `REVALIDATE_SECRET` | The same value as the Vercel project's `REVALIDATE_SECRET`. Lets Publish refresh tallylight.dev at once. |

Until the Apple secrets are set, a tag still builds a Windows-only draft (the macOS job fails); set them before the first public release.

Windows builds are unsigned for now: SmartScreen shows "Windows protected your PC" → More info → Run anyway.

## Each release

Installers and updates are served from tallylight.dev (files in Vercel Blob under `releases/<version>/`). Every version is kept there forever. GitHub keeps one release per version for history: its changelog and a `latest.json` (for copies still on v0.2.0, which check GitHub) pointing at tallylight.dev.

1. Write the user-facing notes in `release-notes/X.Y.Z.md`: a `## What's new` section (shown on tallylight.dev/changelog and in the app's update notes) and a `## Install` section (GitHub only). Commit them.
2. On an up-to-date, clean `main`: `python3 scripts/release.py X.Y.Z`, then `git push origin main vX.Y.Z`.
3. GitHub Actions → **Release** builds, signs and notarizes both installers (about 20 minutes) and **stages** them in Blob. Nothing is live yet.
4. Check the stage: the `stage` job lists six update targets, and `$BLOB_BASE_URL/releases/X.Y.Z/manifest.json` exists.
5. GitHub Actions → **Publish** → Run workflow → version `X.Y.Z`. This makes it live: tallylight.dev shows it, `/download/mac` and `/download/windows` serve it, installed apps update to it, and the GitHub release is created.
6. Confirm: `curl -s https://tallylight.dev/updates/darwin/aarch64/0.0.0 | jq .version` prints `X.Y.Z`.

Installed apps pick it up within 6 hours (or Settings → General → Check now).

## Download metrics

tallylight.dev/stats (user `tally`, the `STATS_PASSWORD` set in Vercel) shows downloads, updates and update checks, with totals and daily unique visitors. Numbers appear after the hourly archive job runs.

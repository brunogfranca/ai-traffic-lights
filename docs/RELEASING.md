# Releasing AI Traffic Lights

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

Until the Apple secrets are set, a tag still builds a Windows-only draft (the macOS job fails); set them before the first public release.

Windows builds are unsigned for now: SmartScreen shows "Windows protected your PC" → More info → Run anyway.

## Each release

1. On an up-to-date, clean `main`: `python3 scripts/release.py 0.2.0`
2. `git push origin main v0.2.0`
3. GitHub Actions → Release builds both installers (about 20 minutes) into a **draft** release.
4. Check the draft has the `.dmg`, the `-setup.exe` and `latest.json`, write release notes, and publish.
5. Installed apps pick it up within 6 hours (or Settings → General → Check now).

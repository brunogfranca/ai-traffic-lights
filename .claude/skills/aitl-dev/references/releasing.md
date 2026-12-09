# Releasing

A published release reaches every installed copy through the in-app updater, so a release is outward-facing. Ask the owner before tagging and before publishing.

## Each release

Installers and updates are served from tallylight.dev (Vercel Blob, `releases/<version>/`, every version kept forever). The full steps are in `docs/RELEASING.md`; in short:

1. **Notes:** write `release-notes/X.Y.Z.md` (`## What's new`, then `## Install`), and get the owner's OK on the wording.
2. **Get main ready:** merge the branch (fast-forward) and run the Linux, page and release-script tests on `main` (`cd scripts/release && npm test`). CI must be green on the branch first.
3. **Tag:** `python3 scripts/release.py X.Y.Z` on a clean, up-to-date `main`.
4. **Push:** `git push origin main vX.Y.Z`. The Release workflow builds, signs and notarizes, then **stages** the files in Blob. Nothing is live.
5. **Check the stage:** the `stage` job's log says "Staged X.Y.Z: 6 update targets"; notarization shows "Notarizing Finished with status Accepted" in the macOS job.
6. **Publish** once the owner says so: Actions → Publish → version `X.Y.Z`. It updates `releases/index.json`, creates the GitHub release (notes + `latest.json`), and refreshes tallylight.dev.
7. **Confirm the updater sees it:**
   ```
   curl -s https://tallylight.dev/updates/darwin/aarch64/0.0.0 | python3 -c "import json,sys; print(json.load(sys.stdin)['version'])"
   ```

The website (repo `brunogfranca/tally-light`) reads `releases/index.json` for its download links, version, changelog and the updater's answers, and logs every download, update and check for `/stats`.

## Release notes

Short and user-facing, matching the latest release:
- `## What's new`: one bold lead per change, said the way a user would notice it.
- `## Install`: the DMG for Mac (drag to Applications). The `-setup.exe` for Windows, with the SmartScreen "More info → Run anyway" step while the Windows build is unsigned.
- A closing line on updating from the app: Settings → General → Check now, or automatic when no session needs you.

## Testing an update

The updater only sees the newest **published** release.

- **Installed app:** Settings → General → Check now → Install and restart.
- **Windows:** the installer closes the app itself, so automatic updates download in the background and install only when all is quiet.

## Secrets (GitHub Actions)

| Secret | Notes |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | The updater key file `~/.tauri/aitl-updater.key` on the owner's machine; the public half is in `tauri.conf.json`. Losing it means installed apps can't verify new updates. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Leave unset (the key has none; GitHub can't store an empty secret). |
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` | A "Developer ID Application" `.p12`, base64-encoded, and its export password. |
| `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID` | For example `Developer ID Application: <Name> (<TEAMID>)` and the 10-character Team ID. |
| `APPLE_ID`, `APPLE_PASSWORD` | Apple ID email and an app-specific password (appleid.apple.com). |
| `BLOB_READ_WRITE_TOKEN` | The tallylight.dev Blob store's read-write token (the `BLOB_READ_WRITE_TOKEN` variable in the Vercel project, added by the store's connection). Stages and publishes releases. Only reaches this one store. If it's rotated in Vercel, update this copy. |
| `REVALIDATE_SECRET` | The same value as the Vercel project's `REVALIDATE_SECRET`. Lets Publish refresh tallylight.dev at once. |

Set them with `gh secret set NAME -R brunogfranca/ai-traffic-lights`. It prompts for the value, so it never lands in shell history or a chat. Never paste secret values into a conversation.

## Apple certificate pitfalls

- **"Communication with Apple failed … only the Account Holder"** in Xcode, even for the Account Holder: Xcode's certificate manager is wrong here. Create a certificate request in Keychain Access (Certificate Assistant → Request a Certificate From a Certificate Authority → save to disk), then go to developer.apple.com → Certificates → + → Developer ID Application → G2 Sub-CA, and upload it.
- **Keychain error `-25294` on double-click:** the default keychain points to a missing file. Import explicitly with `security import <file>.cer -k ~/Library/Keychains/login.keychain-db`. Check with `security find-identity -v -p codesigning`.
- **Until the Apple secrets are set,** a tag still produces a Windows-only draft; the macOS job fails.

## If the source repo goes private

Installers and updates come from tallylight.dev, so a private repo no longer breaks downloads or updates from v0.3.0 on. Only copies still on v0.2.0 (which check GitHub's latest release for `latest.json`) would stop seeing updates; they'd need a manual reinstall from tallylight.dev.

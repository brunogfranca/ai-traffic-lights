# Releasing

A published release reaches every installed copy through the in-app updater, so a release is outward-facing. Ask the owner before tagging and before publishing.

## Each release

1. **Get main ready:** merge the branch into `main` (fast-forward) and run the Linux, page and release-script tests on `main`. CI must be green on the branch first.
2. **Tag:** run `python3 scripts/release.py X.Y.Z` on a clean, up-to-date `main`. It sets the version in `app/src-tauri/tauri.conf.json`, `app/src-tauri/Cargo.toml` and `Cargo.lock`, commits `release: vX.Y.Z` and tags `vX.Y.Z`. If the version is already set, it only tags.
3. **Push:** `git push origin main vX.Y.Z`. The Release workflow builds the universal macOS DMG (signed and notarized) and the Windows NSIS installer, plus `latest.json`, into a **draft** release. It takes about 10 minutes.
4. **Check the draft:**
   ```
   gh release view vX.Y.Z --json isDraft,assets -q '.isDraft, (.assets[].name)'
   ```
   Expect the `.dmg`, the `-setup.exe` and its `.sig`, the `.app.tar.gz` and its `.sig`, and `latest.json`. Notarization shows in the macOS job log as "Notarizing Finished with status Accepted".
5. **Publish** once the owner says so: write notes to a file and run
   ```
   gh release edit vX.Y.Z --notes-file notes.md --draft=false --latest
   ```
6. **Confirm the updater sees it:**
   ```
   curl -sL https://github.com/brunogfranca/ai-traffic-lights/releases/latest/download/latest.json | python3 -c "import json,sys; print(json.load(sys.stdin)['version'])"
   ```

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

Set them with `gh secret set NAME -R brunogfranca/ai-traffic-lights`. It prompts for the value, so it never lands in shell history or a chat. Never paste secret values into a conversation.

## Apple certificate pitfalls

- **"Communication with Apple failed … only the Account Holder"** in Xcode, even for the Account Holder: Xcode's certificate manager is wrong here. Create a certificate request in Keychain Access (Certificate Assistant → Request a Certificate From a Certificate Authority → save to disk), then go to developer.apple.com → Certificates → + → Developer ID Application → G2 Sub-CA, and upload it.
- **Keychain error `-25294` on double-click:** the default keychain points to a missing file. Import explicitly with `security import <file>.cer -k ~/Library/Keychains/login.keychain-db`. Check with `security find-identity -v -p codesigning`.
- **Until the Apple secrets are set,** a tag still produces a Windows-only draft; the macOS job fails.

## If the source repo goes private

The updater and downloads can't read a private repo's releases. Point `RELEASE_OWNER` and `RELEASE_REPO` in `.github/workflows/release.yml`, and the updater endpoint in `tauri.conf.json`, at a public releases repo.

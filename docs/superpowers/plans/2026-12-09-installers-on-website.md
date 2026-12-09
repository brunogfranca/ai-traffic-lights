# Installers, updates, changelog and metrics on tallylight.dev — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Installers and in-app updates are served from `tallylight.dev` (Vercel Blob behind website routes), with a changelog page and download/update/check metrics; GitHub keeps one release per version for history.

**Architecture:** The app repo's CI builds and signs as today, then uploads each version to Blob under `releases/<version>/` (staged). A manual Publish workflow adds it to `releases/index.json`, which the website reads for its download links, version, changelog and updater responses. Website routes log one event per request to a Redis Stream and redirect to Blob; an hourly cron archives events to Blob and rebuilds daily/all-time summaries for a password-protected `/stats` page.

**Tech Stack:** Next.js 16 App Router (website), `@vercel/blob`, `@upstash/redis`, `marked`, Node 22 `node:test` (scripts and website pure functions), GitHub Actions, Tauri 2 updater.

**Spec:** `docs/superpowers/specs/2026-12-09-installers-on-website-design.md`

**Repos:** app = `brunogfranca/ai-traffic-lights` (this repo; branch `installers-on-website`, worktree `/mnt/c/Users/bgfra/dev/ai-traffic-lights-dist`); website = `brunogfranca/tally-light` (`/home/bruno/dev/tally-light`; work on a branch `installers-on-website`, never push `main` without the owner).

## Global Constraints

- Domain: `https://tallylight.dev`. Updater endpoint in the app: `https://tallylight.dev/updates/{{target}}/{{arch}}/{{current_version}}`.
- Versions are plain `X.Y.Z`. Published versions are immutable: never overwrite or delete anything under `releases/<version>/` once that version is in `index.json`.
- Never commit secrets. Secrets live in Vercel env vars and GitHub Actions secrets; the owner sets them, nobody pastes them in chat.
- Logging must never block or fail a download, update or check: 300 ms timeout, errors swallowed.
- Never store IP addresses, user IDs or cookies. `vid` = first 16 hex of HMAC-SHA256(dailyKey, ip + "\n" + userAgent), dailyKey = HMAC-SHA256(`VISITOR_SALT_SECRET`, `YYYY-MM-DD` UTC).
- Metrics blobs live under `m-${METRICS_PREFIX}/` (an unguessable prefix; Blob URLs are public).
- Website: read the relevant guide in `node_modules/next/dist/docs/` before using a Next API (this Next version has breaking changes; middleware is `proxy.ts`).
- App repo rules (CLAUDE.md): ask the owner before merging, pushing `main`, tagging or publishing.

**Environment (owner sets these in Task 1):**
- Vercel (website): `BLOB_READ_WRITE_TOKEN` (added by connecting the Blob store), `BLOB_BASE_URL` (the store's public base URL, e.g. `https://<id>.public.blob.vercel-storage.com`), `UPSTASH_REDIS_REST_URL`, `UPSTASH_REDIS_REST_TOKEN` (added by the Upstash integration; if it names them `KV_REST_API_URL`/`KV_REST_API_TOKEN`, Task 7 maps them), `CRON_SECRET`, `REVALIDATE_SECRET`, `STATS_PASSWORD`, `VISITOR_SALT_SECRET`, `METRICS_PREFIX`.
- GitHub Actions (app repo): `BLOB_READ_WRITE_TOKEN`, `REVALIDATE_SECRET`, plus the existing signing/Apple secrets.

**Blob layout:**
```
releases/<v>/<installer and update files>     immutable
releases/<v>/manifest.json                    written at stage time
releases/<v>/notes.md                         written at publish time
releases/index.json                           { "versions": [ReleaseEntry, ...] }, newest first; cacheControlMaxAge 60
m-<METRICS_PREFIX>/events/<YYYY-MM-DD>/<HH>-<firstId>.jsonl
m-<METRICS_PREFIX>/stats/daily/<YYYY-MM-DD>.json
m-<METRICS_PREFIX>/stats/summary.json
```

**Shared shapes** (identical in both repos; the app repo's scripts produce them, the website reads them):
```ts
type UpdateKey = "darwin-aarch64" | "darwin-x86_64" | "darwin-aarch64-app" | "darwin-x86_64-app" | "windows-x86_64" | "windows-x86_64-nsis";
type Manifest = { version: string; files: { mac: string; windows: string };          // blob pathnames
                  updates: Record<UpdateKey, { file: string; signature: string }> };
type ReleaseEntry = Manifest & { date: string /* ISO */; notes: string /* markdown "What's new" */ };
type Event = { id: string; type: "download" | "update" | "check"; platform: string; arch: string;
               version: string; cc: string; ref: string; vid: string };            // "-" when unknown
```

## Review Focus

1. **The v0.2.0 updater following a redirect** from `tallylight.dev/updates/file/...` to Blob: expected to work (reqwest follows redirects), proven only by a real update in Task 13. Test there.
2. **Redis down or slow:** downloads, updates and checks still redirect/answer within ~300 ms. Test in Task 7 (`logEvent` resolves within timeout when the client hangs) and Task 8.
3. **Unknown platform/version/key in a route:** `/download/linux` → 404; `/updates/file/9.9.9/darwin-aarch64` → 404; `/updates/darwin/aarch64/0.0.9` (old or unknown current version) → still the latest JSON. Tests in Tasks 8 and 9.
4. **Archive cron runs twice or overlaps:** no duplicate counts. Daily summaries are rebuilt from the archive files and deduplicated by event `id`. Test in Task 10.
5. **Publishing a version that wasn't fully staged:** publish refuses if the manifest or any file is missing, and `index.json` is untouched. Test in Task 4.

---

### Task 1: Owner setup (no code)

**Files:** none.

- [ ] **Step 1:** Owner adds `tallylight.dev` to the Vercel project and points DNS at it; confirm `https://tallylight.dev` serves the current site.
- [ ] **Step 2:** Owner creates a Blob store (public) in the Vercel project, connects it (adds `BLOB_READ_WRITE_TOKEN`), and adds `BLOB_BASE_URL`.
- [ ] **Step 3:** Owner adds the Upstash Redis integration from the Vercel Marketplace (free plan), with eviction off.
- [ ] **Step 4:** Owner adds `CRON_SECRET`, `REVALIDATE_SECRET`, `STATS_PASSWORD`, `VISITOR_SALT_SECRET`, `METRICS_PREFIX` (random strings, `openssl rand -hex 24`) in Vercel.
- [ ] **Step 5:** Owner runs `gh secret set BLOB_READ_WRITE_TOKEN -R brunogfranca/ai-traffic-lights` and `gh secret set REVALIDATE_SECRET -R brunogfranca/ai-traffic-lights`.
- [ ] **Step 6:** Verify: `gh secret list -R brunogfranca/ai-traffic-lights` lists both; Vercel → Settings → Environment Variables lists all of the above.

### Task 2: Manifest and updater JSON builders (app repo)

**Files:**
- Create: `scripts/release/package.json` (private; deps `@vercel/blob`; `"type": "module"`; `"test": "node --test"`), `scripts/release/lib.mjs`
- Test: `scripts/release/lib.test.mjs`

**Interfaces:**
- Produces: `manifestFrom(version: string, files: string[], signatures: Record<string,string>): Manifest` — `files` are the artifact file names; picks the `.dmg` (mac), the `-setup.exe` (windows), and maps update keys: the `*.app.tar.gz` to all four `darwin-*` keys, the `-setup.exe` to both `windows-*` keys; pathnames are `releases/<v>/<name>`; signature for a file = contents of `<name>.sig`. Throws `Error("missing <what>")` if the dmg, exe, app.tar.gz or any `.sig` is absent.
- Produces: `updaterJson(entry: ReleaseEntry, fileUrl: (key: UpdateKey) => string): object` — Tauri static format `{ version, notes, pub_date: entry.date, platforms: { [key]: { url, signature } } }`.
- Produces: `withRelease(index: {versions: ReleaseEntry[]}, entry: ReleaseEntry): {versions: ReleaseEntry[]}` — replaces an entry with the same version or inserts; sorted newest first by numeric semver.
- Produces: `whatsNew(markdown: string): string` — the text of the `## What's new` section (heading excluded), up to the next `## `; the whole text if there's no such heading.

- [ ] **Step 1: Write failing tests** in `lib.test.mjs`:
  - `manifestFrom("0.3.0", ["Tally.Light_0.3.0_universal.dmg","Tally.Light_0.3.0_x64-setup.exe","Tally.Light_universal.app.tar.gz"], {"Tally.Light_0.3.0_x64-setup.exe.sig":"S1","Tally.Light_universal.app.tar.gz.sig":"S2"})` → `files.mac === "releases/0.3.0/Tally.Light_0.3.0_universal.dmg"`, `updates["windows-x86_64-nsis"].signature === "S1"`, `updates["darwin-x86_64-app"].file === "releases/0.3.0/Tally.Light_universal.app.tar.gz"`.
  - Missing `.app.tar.gz.sig` → throws `/missing/`.
  - `updaterJson` with `fileUrl = k => "https://tallylight.dev/updates/file/0.3.0/" + k` → `platforms["darwin-aarch64"].url` ends with `/darwin-aarch64`, has all six keys, `version === "0.3.0"`.
  - `withRelease` with versions `0.2.0, 0.10.0, 0.9.1` added in any order → order `0.10.0, 0.9.1, 0.2.0`; adding `0.9.1` again replaces it (length unchanged).
  - `whatsNew("## What's new\n\n- A\n\n## Install\n\n- B")` → `"- A"`.
- [ ] **Step 2:** Run `cd scripts/release && npm install && npm test` — FAIL (module not found).
- [ ] **Step 3:** Implement the four functions in `lib.mjs`.
- [ ] **Step 4:** Run `npm test` — PASS.
- [ ] **Step 5:** Commit `feat(release): manifest, updater JSON and index builders`.

### Task 3: Stage script (app repo)

**Files:**
- Create: `scripts/release/stage.mjs`
- Test: `scripts/release/stage.test.mjs`

**Interfaces:**
- Consumes: `manifestFrom` (Task 2).
- Produces: `stage({ version, dir, store }): Promise<Manifest>` where `store = { put(path, data, {overwrite}): Promise<void>, exists(path): Promise<boolean>, readJson(path): Promise<any|null> }`. CLI: `node stage.mjs <version> <artifactsDir>` uses a Blob-backed store (`@vercel/blob` `put` with `access: "public"`, `addRandomSuffix: false`, `allowOverwrite`; `head` for `exists`).
- Rules: refuses (`Error("already published")`) if `releases/index.json` already lists `version`; otherwise uploads every file in `dir` (recursively, the six artifact kinds only) to `releases/<v>/<name>` with `overwrite: true` (re-staging before publish is allowed), then writes `releases/<v>/manifest.json`.

- [ ] **Step 1: Write failing tests** with an in-memory `store`: staging a temp dir with the three files and two `.sig` files writes those 5 paths + `manifest.json`; staging a version already in `releases/index.json` rejects with `/already published/` and writes nothing.
- [ ] **Step 2:** Run `npm test` — FAIL.
- [ ] **Step 3:** Implement `stage` and the Blob store adapter.
- [ ] **Step 4:** Run `npm test` — PASS.
- [ ] **Step 5:** Commit `feat(release): stage builds to Blob`.

### Task 4: Publish script (app repo)

**Files:**
- Create: `scripts/release/publish.mjs`
- Test: `scripts/release/publish.test.mjs`

**Interfaces:**
- Consumes: `withRelease`, `whatsNew`, `updaterJson` (Task 2), the store shape (Task 3).
- Produces: `publish({ version, notesMarkdown, date, store }): Promise<{ entry: ReleaseEntry, githubLatestJson: object }>`. CLI: `node publish.mjs <version> <notesFile> <outLatestJson>` — writes the GitHub bridge `latest.json` to `<outLatestJson>`, URLs `https://tallylight.dev/updates/file/<v>/<key>`.
- Rules: reads `releases/<v>/manifest.json`; refuses (`Error("not staged: …")`) if it or any file it names is missing; writes `releases/<v>/notes.md` (the full notes), then `releases/index.json` = `withRelease(old ?? {versions: []}, {...manifest, date, notes: whatsNew(notesMarkdown)})`. `index.json` is written last.

- [ ] **Step 1: Write failing tests:** happy path writes `notes.md` then `index.json` (assert write order) and the entry's `notes` is the What's-new text; manifest present but one file missing → rejects `/not staged/` and `index.json` is unchanged (Review Focus 5).
- [ ] **Step 2:** Run `npm test` — FAIL.
- [ ] **Step 3:** Implement `publish`.
- [ ] **Step 4:** Run `npm test` — PASS.
- [ ] **Step 5:** Commit `feat(release): publish a staged version to the index`.

### Task 5: Release notes files and backfill of 0.1.0–0.2.0 (app repo)

**Files:**
- Create: `release-notes/0.1.0.md` … `release-notes/0.2.0.md` (7 files), each copied from its GitHub release body (`gh release view vX -R brunogfranca/ai-traffic-lights --json body -q .body`), with any GitHub-specific install text kept under `## Install`.
- Create: `.github/workflows/backfill.yml` (`workflow_dispatch`, one job on `ubuntu-latest`): for each tag v0.1.0…v0.2.0: `gh release download` the `.dmg`, `-setup.exe`, `.app.tar.gz` and their `.sig` into `dist/<v>/`, then `node scripts/release/stage.mjs <v> dist/<v>` and `node scripts/release/publish.mjs <v> release-notes/<v>.md /dev/null` with `date` = the GitHub release's `publishedAt`.
  - Extend Task 4's CLI with an optional 4th arg `<dateISO>` (default now).
  - Releases whose assets lack the `.app.tar.gz` or `.sig` files (check with `gh release view --json assets`): stage with whatever exists; `manifestFrom` gains `{ partial: true }` that skips missing update keys instead of throwing. Add a test for `partial`.

- [ ] **Step 1:** Write the partial-manifest failing test; run — FAIL; implement; run — PASS.
- [ ] **Step 2:** Write the 7 notes files.
- [ ] **Step 3:** Commit `feat(release): notes files and a backfill workflow`; push the branch (not `main`).
- [ ] **Step 4:** Owner runs the Backfill workflow from the Actions tab on the branch. Verify: `curl -s "$BLOB_BASE_URL/releases/index.json" | jq '.versions[].version'` lists 0.2.0 … 0.1.0, newest first.

### Task 6: Website reads the release index (website repo)

**Files:**
- Create: `lib/releases.ts`; Test: `lib/releases.test.ts`
- Modify: `app/page.tsx` (buttons → `/download/mac`, `/download/windows`; version from the index), delete `lib/release.ts` and `lib/release.test.ts`
- Modify: `package.json` (deps `@vercel/blob`, `@upstash/redis`, `marked`)

**Interfaces:**
- Produces: `parseIndex(json: unknown): { versions: ReleaseEntry[] }` (drops malformed entries), `latestEntry(index): ReleaseEntry | null`, `findEntry(index, version): ReleaseEntry | null`, `blobUrl(pathname: string): string` (= `${BLOB_BASE_URL}/${pathname}`), `getIndex(): Promise<{versions: ReleaseEntry[]}>` — `fetch(blobUrl("releases/index.json"), { next: { revalidate: 3600, tags: ["releases"] } })`, empty index on any error.

- [ ] **Step 1: Write failing tests:** `parseIndex` keeps valid entries and drops one missing `files`; `latestEntry` returns the first; `findEntry(idx, "0.1.5")` finds it and `findEntry(idx, "9.9.9")` is `null`.
- [ ] **Step 2:** `npm test` — FAIL. **Step 3:** implement. **Step 4:** `npm test` — PASS; `npm run build` passes; home shows `v0.2.0` from the index (needs Task 5 done and `BLOB_BASE_URL` in `.env.local`).
- [ ] **Step 5:** Commit `Read releases from Blob; download buttons use /download/*`.

### Task 7: Event logging (website repo)

**Files:**
- Create: `lib/events.ts`; Test: `lib/events.test.ts`

**Interfaces:**
- Produces: `visitorId(ip: string, ua: string, day: string, secret: string): string` (16 hex), `refHost(referer: string | null, ownHost: string): string` (host only; `"-"` for missing, unparsable or own host), `eventFrom(req: Request, fields: Pick<Event,"type"|"platform"|"arch"|"version">, now: Date): Omit<Event,"id">` (cc from `x-vercel-ip-country`, ip from the first `x-forwarded-for` entry, ua from `user-agent`; `ref` only for `download`), `logEvent(e: Omit<Event,"id">, client?: { xadd(key, id, fields): Promise<unknown> }): Promise<void>` — `XADD events * …`, raced against a 300 ms timeout, never rejects. Default client: `Redis.fromEnv()` (map `KV_REST_API_*` to `UPSTASH_REDIS_REST_*` here if that's what the integration provides).

- [ ] **Step 1: Write failing tests:**
  - `visitorId` is stable for the same inputs and differs for another day or another ip.
  - `refHost("https://news.ycombinator.com/item?id=1","tallylight.dev") === "news.ycombinator.com"`; own host and `null` give `"-"`.
  - `eventFrom` reads country and ip from headers and sets `ref:"-"` for `check`.
  - `logEvent` with a client whose `xadd` never resolves resolves within 400 ms; one that throws resolves (Review Focus 2).
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** PASS.
- [ ] **Step 5:** Commit `Event logging: one XADD per event, never blocking`.

### Task 8: Download routes (website repo)

**Files:**
- Create: `app/download/[platform]/route.ts`, `lib/routes.ts`; Test: `lib/routes.test.ts`

**Interfaces:**
- Consumes: `getIndex`, `latestEntry`, `blobUrl` (Task 6); `eventFrom`, `logEvent` (Task 7).
- Produces: `downloadTarget(index, platform: string): { version: string, pathname: string } | null` — `mac` → `files.mac`, `windows` → `files.windows` of the latest entry; anything else → `null`.
- Route: `GET` → 404 if `null`; otherwise `await logEvent(...)` (bounded by its timeout) then 302 to `blobUrl(pathname)`. `HEAD` → same redirect, no log. Empty index → 302 to `/` (no log).

- [ ] **Step 1: Write failing tests:** `downloadTarget(idx,"mac")` → latest dmg; `"linux"` → `null` (Review Focus 3); empty index → `null`.
- [ ] **Step 2:** FAIL. **Step 3:** implement the helper and the route. **Step 4:** PASS; `npm run dev`, `curl -sI localhost:3000/download/mac` shows `302` and the Blob URL.
- [ ] **Step 5:** Commit `Download routes count and redirect to the latest installer`.

### Task 9: Updater routes (website repo)

**Files:**
- Create: `app/updates/[target]/[arch]/[version]/route.ts`, `app/updates/file/[version]/[key]/route.ts`
- Modify: `lib/routes.ts`; Test: `lib/routes.test.ts`

**Interfaces:**
- Produces: `updaterResponse(index, origin: string): object | null` — the latest entry in Tauri static format (same shape as Task 2's `updaterJson`), urls `${origin}/updates/file/<v>/<key>`, `notes` = the entry's notes; `null` if the index is empty.
- Produces: `updateFile(index, version: string, key: string): string | null` — the blob pathname, or `null` if the version or key is unknown.
- Check route: logs `{type:"check", platform: target, arch, version}` and returns `updaterResponse` as JSON (`cache-control: no-store`); `204` if the index is empty. The current version in the path is only logged, never validated.
- File route: logs `{type:"update", platform: <key's os>, arch: <key's arch>, version}` and 302s to the blob URL; 404 if `null`.

- [ ] **Step 1: Write failing tests:** `updaterResponse` has six platforms pointing at `/updates/file/0.2.0/…`; `updateFile(idx,"0.2.0","windows-x86_64")` → the exe; `updateFile(idx,"9.9.9","darwin-aarch64")` → `null` (Review Focus 3).
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** PASS; `curl -s localhost:3000/updates/darwin/aarch64/0.0.9 | jq .version` → `"0.2.0"`.
- [ ] **Step 5:** Commit `Updater routes on tallylight.dev, counted`.

### Task 10: Archive cron and summaries (website repo)

**Files:**
- Create: `lib/summary.ts`, `app/api/cron/archive/route.ts`, `vercel.json` (`{"crons":[{"path":"/api/cron/archive","schedule":"7 * * * *"}]}`)
- Test: `lib/summary.test.ts`

**Interfaces:**
- Produces: `groupByHour(events: Event[]): Map<string /* "YYYY-MM-DD/HH" */, Event[]>` (time from the stream id's millisecond prefix, UTC).
- Produces: `summarize(day: string, events: Event[]): DaySummary`, where `DaySummary = { day, totals: Record<Type, number>, uniques: Record<Type, number>, by: Record<"platform"|"arch"|"version"|"cc"|"ref", Record<Type, Record<string, { total: number, unique: number }>>> }`. Duplicate `id`s count once; uniques = distinct `vid` (excluding `"-"`).
- Produces: `allTime(days: DaySummary[]): Summary = { totals, days: [{ day, totals, uniques }], versionsInUse: Record<string, number> /* check totals by version over the last 7 days */ }`.
- Route (`GET`, requires `Authorization: Bearer ${CRON_SECRET}`):
  1. Read cursor `events:archived` (default `"0-0"`), then `XRANGE events (<cursor> +`, up to 10,000 entries.
  2. Write each hour group to `m-<prefix>/events/<day>/<HH>-<firstId>.jsonl`.
  3. Set the cursor to the last id, then `XTRIM events MINID <lastId>`.
  4. For each affected day: list `m-<prefix>/events/<day>/`, read every file, `summarize`, and write `stats/daily/<day>.json` (overwrite).
  5. Rebuild `stats/summary.json` from all daily files.

- [ ] **Step 1: Write failing tests:**
  - `groupByHour` splits events at 13:59:59.999 and 14:00 UTC.
  - `summarize` with the same event twice counts it once (Review Focus 4).
  - Two `download` events from the same `vid` give total 2, unique 1.
  - `by.version.check["0.2.0"].total` counts checks.
  - `allTime` sums totals across days.
- [ ] **Step 2:** FAIL. **Step 3:** implement. **Step 4:** PASS; locally, with `.env.local`, hit `/api/cron/archive` with the bearer: XADD a few events first, then check the daily file appears.
- [ ] **Step 5:** Commit `Hourly archive of events to Blob with daily and all-time summaries`.

### Task 11: Changelog page and refresh endpoint (website repo)

**Files:**
- Create: `app/changelog/page.tsx`, `app/api/revalidate/route.ts`
- Modify: `app/page.tsx` (nav link "Changelog"; meta line links the version to `/changelog#v<version>`), `app/globals.css`

**Interfaces:**
- Consumes: `getIndex` (Task 6).
- Changelog: every entry newest first, `<section id="v<version>">` with the version, the date (e.g. "9 December 2026") and the entry's `notes` rendered with `marked`. Notes are first-party text from the app repo.
- Revalidate: `POST` with `Authorization: Bearer ${REVALIDATE_SECRET}` → `revalidateTag("releases", "max")` and `revalidatePath("/")`, `revalidatePath("/changelog")`; 401 without the secret.
- Pure helper in `lib/routes.ts`: `bearerOk(req: Request, secret: string | undefined): boolean` — false when the secret is unset. Test it: right token true, wrong or missing token false, unset secret false.

- [ ] **Step 1:** Write the `bearerOk` failing test; FAIL; implement; PASS.
- [ ] **Step 2:** Build the page; `npm run build`; screenshot `/changelog` at 1280 px and in a 390 px frame (as in the site's earlier checks) and read both.
- [ ] **Step 3:** Commit `Changelog page and an on-publish refresh endpoint`.

### Task 12: /stats page (website repo)

**Files:**
- Create: `proxy.ts` (Basic auth for `/stats`, user `tally`, password `STATS_PASSWORD`; 401 with `WWW-Authenticate` otherwise), `app/stats/page.tsx`
- Modify: `lib/routes.ts` (`basicAuthOk(header: string | null, password: string | undefined): boolean`); Test: `lib/routes.test.ts`

**Interfaces:**
- Consumes: `Summary`, `DaySummary` (Task 10).
- Page (dynamic, no cache):
  - Header tiles: all-time totals per type.
  - A last-30-days table: day, downloads (total/unique), updates (total/unique), checks (total/unique).
  - Versions in use, from `versionsInUse`.
  - Top countries and top referrers for the last 30 days.
  - Plain tables in the site's look, no chart library.

- [ ] **Step 1:** Write failing `basicAuthOk` tests: correct `Basic dGFsbHk6<pw-b64>` true; wrong password false; unset password false. FAIL; implement; PASS.
- [ ] **Step 2:** Build the page; check locally with seeded summaries; `curl -sI localhost:3000/stats` → 401.
- [ ] **Step 3:** Commit `Password-protected stats page`.
- [ ] **Step 4:** Push the website branch; owner reviews the Vercel preview, then the owner merges to `main` (or asks me to).

### Task 13: Release workflows and the app's update address (app repo)

**Files:**
- Modify: `.github/workflows/release.yml`:
  - Keep the build matrix, but call `tauri-action` **without** `owner/repo/tagName` (build only), and add `actions/upload-artifact` of `app/src-tauri/target/**/bundle/**/*.{dmg,exe,sig,tar.gz}`.
  - Add a `stage` job (`needs: build`) that downloads the artifacts and runs `node scripts/release/stage.mjs ${GITHUB_REF_NAME#v} artifacts`.
- Create: `.github/workflows/publish.yml` (`workflow_dispatch`, input `version`):
  1. Run `node scripts/release/publish.mjs <v> release-notes/<v>.md latest.json`.
  2. `gh release create v<v> --title "Tally Light v<v>" --notes-file release-notes/<v>.md latest.json` (published, `--latest`).
  3. `curl -fsS -X POST -H "Authorization: Bearer $REVALIDATE_SECRET" https://tallylight.dev/api/revalidate`.
- Modify: `app/src-tauri/tauri.conf.json` `plugins.updater.endpoints` → `["https://tallylight.dev/updates/{{target}}/{{arch}}/{{current_version}}"]`.
- Modify: `app/src-tauri/src/updates.rs:227`: extract `pub fn release_notes_url(version: &str) -> String` returning `https://tallylight.dev/changelog#v<version>`, with a unit test.
- Create: `release-notes/0.3.0.md`, in the style of the v0.2.0 notes; the owner approves the text.
- Modify: `docs/RELEASING.md`, `.claude/skills/aitl-dev/references/releasing.md`: tag → staged in Blob; check `releases/<v>/manifest.json`; run Publish; confirm `curl -s https://tallylight.dev/updates/darwin/aarch64/0.0.0 | jq .version`.

- [ ] **Step 1:** Write the failing `release_notes_url` test (`release_notes_url("0.3.0") == "https://tallylight.dev/changelog#v0.3.0"`); run on Windows `cargo.exe test -p aitl-app release_notes_url` — FAIL; implement; PASS.
- [ ] **Step 2:** Edit config, workflows and docs; `cargo.exe clippy -p aitl-app --all-targets -- -D warnings` clean; `actionlint` (if available) on both workflows.
- [ ] **Step 3:** Commit `Release to tallylight.dev: staged builds, publish workflow, new update address`; push the branch; CI green.

### Task 14: v0.3.0, the bridge release (both repos; each gated by the owner)

- [ ] **Step 1:** Ask the owner, then merge the app branch to `main`, run `python3 scripts/release.py 0.3.0`, and push `main` and the tag. Verify: the Release workflow is green and `releases/0.3.0/manifest.json` exists with six update keys.
- [ ] **Step 2:** Ask the owner, then run Publish for `0.3.0`. Verify:
  - `https://tallylight.dev` shows v0.3.0.
  - `/download/mac` and `/download/windows` redirect to the 0.3.0 files.
  - `/changelog#v0.3.0` shows the notes.
  - GitHub's latest `latest.json` points at `tallylight.dev/updates/file/0.3.0/…`.
- [ ] **Step 3 (Review Focus 1):** The owner opens a v0.2.0 install on Windows and on the Mac, then Settings → Check now → Install. Expect it to update to 0.3.0 and restart.
- [ ] **Step 4:** After the next cron run, `/stats` shows the downloads, `update` events from step 3, and `check` events from v0.3.0 copies.

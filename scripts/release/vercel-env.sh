#!/usr/bin/env bash
# For a GitHub Actions job: log in to the tallylight.dev Vercel project with VERCEL_TOKEN and
# export the named variables (masked in logs) to later steps. The Blob store's read-write
# token lives in the Vercel project (added by the store connection), not in GitHub.
# Usage: scripts/release/vercel-env.sh BLOB_READ_WRITE_TOKEN [REVALIDATE_SECRET]
set -euo pipefail
: "${VERCEL_TOKEN:?set the VERCEL_TOKEN secret}"
VERCEL="npx -y vercel@59"
file="$RUNNER_TEMP/vercel.env"
$VERCEL link --yes --project tally-light --scope brunogomesfrancas-projects --token "$VERCEL_TOKEN" >/dev/null
$VERCEL env pull "$file" --environment=production --yes --token "$VERCEL_TOKEN" >/dev/null
for name in "$@"; do
  value=$(grep -E "^${name}=" "$file" | head -1 | cut -d= -f2- | sed -e 's/^"//' -e 's/"$//')
  if [ -z "$value" ]; then rm -f "$file"; echo "$name is missing from the Vercel project"; exit 1; fi
  echo "::add-mask::$value"
  echo "$name=$value" >> "$GITHUB_ENV"
done
rm -f "$file" .env.local
echo "Logged in to Vercel: exported $*"

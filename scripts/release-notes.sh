#!/bin/bash
set -euo pipefail

version="${1:-}"
changelog="${2:-$(dirname "$0")/../CHANGELOG.md}"
notes="$(awk -v version="$version" '
  /^## / { found = (version != "" && $2 == version); next }
  found && (started || NF) { started = 1; print }
' "$changelog")"
if [[ -z "$notes" ]]; then
  echo "CHANGELOG.md has no text for version '$version'" >&2
  exit 1
fi
printf '%s\n' "$notes"

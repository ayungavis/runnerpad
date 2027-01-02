#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

FAILURES=0
CHANGELOG='# Changelog

## Unreleased

- Not out yet

## 1.10.0 (2027-02-01)

Ten.

### Fixed

- A bug

## 1.1.0 (2027-01-01)

One.

## 1.0.0 (2026-12-31)
'

check() {
  if [[ "$2" == "$3" ]]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: expected '$3', got '$2'"
    FAILURES=$((FAILURES + 1))
  fi
}

notes() { ./scripts/release-notes.sh "$1" /dev/stdin <<<"$CHANGELOG" 2>/dev/null || echo "refused"; }

check "prints the whole entry without its heading" "$(notes 1.10.0)" $'Ten.\n\n### Fixed\n\n- A bug'
check "does not mix up similar versions" "$(notes 1.1.0)" "One."
check "refuses an empty entry" "$(notes 1.0.0)" "refused"
check "refuses a missing version" "$(notes 1.1)" "refused"
check "treats dots as dots" "$(notes 1x1x0)" "refused"
check "refuses no version" "$(notes "")" "refused"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)"
if ./scripts/release-notes.sh "$version" >/dev/null; then
  echo "ok    CHANGELOG.md covers $version, the version in Cargo.toml"
else
  echo "FAIL  add $version to CHANGELOG.md"
  FAILURES=$((FAILURES + 1))
fi

[[ $FAILURES -eq 0 ]] || {
  echo "$FAILURES failed"
  exit 1
}
echo "All release note tests passed"

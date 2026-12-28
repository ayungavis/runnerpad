#!/usr/bin/env bash
set -euo pipefail

SOURCE="$(cd "$(dirname "$0")/.." && pwd)/install.sh"
SANDBOX="$(mktemp -d)"
trap 'rm -rf "$SANDBOX"' EXIT
FAILURES=0
CASE=""

new_case() {
  CASE="$1"
  export FAKE="$SANDBOX/$RANDOM$RANDOM"
  TOOLS="$FAKE/tools"
  BIN="$FAKE/home/.local/bin"
  mkdir -p "$TOOLS" "$FAKE/home" "$FAKE/release"
  echo arm64 >"$FAKE/arch"
  echo 1 >"$FAKE/apple-silicon"
  publish aarch64
  publish x86_64

  cat >"$TOOLS/curl" <<'FAKE_CURL'
#!/usr/bin/env bash
url="" output=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -o) output="$2" && shift ;;
    https://*) url="$1" ;;
  esac
  shift
done
echo "$url" >>"$FAKE/urls"
cp "$FAKE/release/${url##*/}" "$output" 2>/dev/null || exit 22
FAKE_CURL
  cat >"$TOOLS/uname" <<'FAKE_UNAME'
#!/usr/bin/env bash
[[ "$1" == "-s" ]] && { cat "$FAKE/system" 2>/dev/null || echo Darwin; } || cat "$FAKE/arch"
FAKE_UNAME
  cat >"$TOOLS/sysctl" <<'FAKE_SYSCTL'
#!/usr/bin/env bash
cat "$FAKE/apple-silicon"
FAKE_SYSCTL
  chmod +x "$TOOLS/"*
}

publish() {
  local name="runnerpad-$1-apple-darwin.tar.gz" program="$FAKE/build/runnerpad"
  mkdir -p "$FAKE/build"
  printf '#!/bin/sh\necho "runnerpad 9.9.9 %s"\n' "$1" >"$program"
  chmod +x "$program"
  tar czf "$FAKE/release/$name" -C "$FAKE/build" runnerpad
  (cd "$FAKE/release" && shasum -a 256 "$name" >"$name.sha256")
}

install() {
  STATUS=0
  OUTPUT="$(env HOME="$FAKE/home" PATH="$TOOLS:${EXTRA_PATH:-}/usr/bin:/bin" "$@" sh "$SOURCE" 2>&1)" || STATUS=$?
}

check() {
  local label="$1"
  shift
  if "$@"; then
    echo "ok    $CASE: $label"
  else
    echo "FAIL  $CASE: $label (exit $STATUS): $OUTPUT"
    FAILURES=$((FAILURES + 1))
  fi
}

prints() { [[ $STATUS -eq 0 && "$OUTPUT" == *"$1"* ]]; }
silent_about() { [[ $STATUS -eq 0 && "$OUTPUT" != *"$1"* ]]; }
fails_with() { [[ $STATUS -ne 0 && "$OUTPUT" == *"$1"* ]]; }
installed() { [[ "$("$BIN/runnerpad")" == "runnerpad 9.9.9 $1" ]]; }
only_program_in() { [[ "$(ls -A "$1")" == "runnerpad" ]]; }

new_case "apple silicon"
install env
check "installs the right build" installed aarch64
check "reports the version" prints "Installed runnerpad 9.9.9"
check "explains PATH" prints "export PATH=\"$BIN:\$PATH\""
check "leaves no temporary files" only_program_in "$BIN"
check "uses the latest release" grep -q '/releases/latest/download/runnerpad-aarch64' "$FAKE/urls"

new_case "intel"
echo x86_64 >"$FAKE/arch"
echo 0 >"$FAKE/apple-silicon"
install env
check "installs the right build" installed x86_64

new_case "rosetta terminal"
echo x86_64 >"$FAKE/arch"
install env
check "installs the native build" installed aarch64

new_case "chosen version and folder"
BIN="$FAKE/tools of mine"
install env RUNNERPAD_VERSION=1.2.3 RUNNERPAD_INSTALL_DIR="$BIN"
check "installs there" installed aarch64
check "downloads that version" grep -q '/releases/download/v1.2.3/runnerpad-aarch64' "$FAKE/urls"

new_case "already on PATH"
EXTRA_PATH="$BIN:"
install env
check "does not repeat PATH advice" silent_about "export PATH"
EXTRA_PATH=""

new_case "another runnerpad first"
printf '#!/bin/sh\n' >"$TOOLS/runnerpad"
chmod +x "$TOOLS/runnerpad"
install env
check "warns about it" prints "$TOOLS/runnerpad"

new_case "damaged download"
mkdir -p "$BIN"
echo old >"$BIN/runnerpad"
echo damaged >>"$FAKE/release/runnerpad-aarch64-apple-darwin.tar.gz"
install env
check "is refused" fails_with "checksum"
check "keeps the old program" grep -qx old "$BIN/runnerpad"

new_case "missing release"
rm "$FAKE/release/"*
install env
check "is explained" fails_with "could not download"

new_case "other systems"
echo Linux >"$FAKE/system"
install env
check "are refused" fails_with "only supports Macs"

[[ $FAILURES -eq 0 ]] || {
  echo "$FAILURES failed"
  exit 1
}
echo "All installer tests passed"

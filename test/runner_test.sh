#!/usr/bin/env bash
set -euo pipefail

SOURCE="$(cd "$(dirname "$0")/.." && pwd)/bin/runner"
SANDBOX="$(mktemp -d)"
trap 'rm -rf "$SANDBOX"' EXIT
FAILURES=0
CASE=""

new_case() {
  CASE="$1"
  HOME_DIR="$SANDBOX/$RANDOM$RANDOM"
  export FAKE="$HOME_DIR/fake"
  mkdir -p "$HOME_DIR/bin" "$FAKE/bin" "$FAKE/app"
  cp "$SOURCE" "$HOME_DIR/bin/runner"
  RUNNER="$HOME_DIR/bin/runner"
  RUNNER_DIR="$HOME_DIR/repos/me__App"

  cat >"$FAKE/app/config.sh" <<'FAKE_CONFIG'
#!/usr/bin/env bash
echo "config $*" >>"$FAKE/calls"
[[ ! -e "$FAKE/fail-config" ]] || exit 1
[[ "$1" == "remove" ]] || echo '  "agentName": "mac-app",' >.runner
FAKE_CONFIG
  cat >"$FAKE/app/svc.sh" <<'FAKE_SVC'
#!/usr/bin/env bash
echo "svc $*" >>"$FAKE/calls"
[[ "$1" != "install" ]] || touch .service
FAKE_SVC
  cat >"$FAKE/app/run.sh" <<'FAKE_RUN'
#!/usr/bin/env bash
echo "run" >>"$FAKE/calls"
FAKE_RUN
  chmod +x "$FAKE/app/"*.sh
  tar czf "$FAKE/app.tar.gz" -C "$FAKE/app" .
  echo "sha256:$(shasum -a 256 "$FAKE/app.tar.gz" | cut -d' ' -f1)" >"$FAKE/digest"
  echo true >"$FAKE/private"
  echo "online  [app]" >"$FAKE/runners"
  touch "$FAKE/calls"

  cat >"$FAKE/bin/gh" <<'FAKE_GH'
#!/usr/bin/env bash
echo "gh $*" >>"$FAKE/calls"
case "$*" in
  "auth token") [[ ! -e "$FAKE/logged-out" ]] ;;
  *releases/latest*) echo v1.2.3 ;;
  *releases/tags/*) cat "$FAKE/digest" ;;
  "release download"*)
    [[ ! -e "$FAKE/fail-download" ]] || exit 1
    while [[ "$1" != "-D" ]]; do shift; done
    cp "$FAKE/app.tar.gz" "$2/actions-runner-osx-arm64-1.2.3.tar.gz"
    ;;
  *-token*) [[ ! -e "$FAKE/fail-token" ]] && echo secret ;;
  *actions/runners*) [[ ! -e "$FAKE/fail-list" ]] && cat "$FAKE/runners" ;;
  *) cat "$FAKE/private" ;;
esac
FAKE_GH
  cat >"$FAKE/bin/uname" <<'FAKE_UNAME'
#!/usr/bin/env bash
[[ "$1" == "-s" ]] && echo Darwin || cat "$FAKE/arch" 2>/dev/null || echo arm64
FAKE_UNAME
  chmod +x "$FAKE/bin/"*
}

runner() {
  STATUS=0
  OUTPUT="$(PATH="$FAKE/bin:$PATH" "$RUNNER" "$@" 2>&1)" || STATUS=$?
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

succeeds() { [[ $STATUS -eq 0 ]]; }
fails_with() { [[ $STATUS -ne 0 && "$OUTPUT" == *"$1"* ]]; }
prints() { [[ $STATUS -eq 0 && "$OUTPUT" == *"$1"* ]]; }
called() { grep -qF -- "$1" "$FAKE/calls"; }
not_called() { ! called "$1"; }
missing() { [[ ! -e "$1" ]]; }
no_leftovers() { [[ -z "$(find "$HOME_DIR/dist" -name '.download.*')" ]]; }

new_case "lifecycle"
runner add me/App
check "add registers" prints "runs-on: [self-hosted, macOS, app]"
runner start me/App
check "start installs the service" called "svc install"
runner start me/App
check "second start does not reinstall" test "$(grep -c 'svc install' "$FAKE/calls")" -eq 1
runner run me/App
check "run starts the app" grep -qx run "$FAKE/calls"
runner list
check "list shows the state" prints "online  [app]"
runner remove me/App
check "remove succeeds" succeeds
check "remove uninstalls the service" called "svc uninstall"
check "remove unregisters" called "config remove --token secret"
check "remove deletes the folder" missing "$RUNNER_DIR"

new_case "failed download"
touch "$FAKE/fail-download"
runner update
check "reports it" fails_with "could not download"
check "leaves nothing behind" no_leftovers
rm "$FAKE/fail-download"
runner update
check "retry works" succeeds
check "retry installs the app" test -x "$HOME_DIR/dist/current/config.sh"

new_case "half-installed app"
mkdir -p "$HOME_DIR/dist/1.2.3"
runner update
check "is repaired" test -x "$HOME_DIR/dist/current/config.sh"

new_case "checksum"
echo "sha256:$(printf '0%.0s' {1..64})" >"$FAKE/digest"
runner update
check "mismatch is refused" fails_with "checksum mismatch"
check "mismatch installs nothing" missing "$HOME_DIR/dist/1.2.3"
: >"$FAKE/digest"
runner update
check "missing checksum is reported" fails_with "no published checksum"

new_case "failed add"
touch "$FAKE/fail-config"
runner add me/App
check "reports it" fails_with "could not register"
check "leaves no folder" missing "$RUNNER_DIR"
rm "$FAKE/fail-config"
runner add me/App
check "retry works" succeeds
runner add me/App
check "duplicate is refused" fails_with "already has a runner"
check "duplicate keeps the runner" test -f "$RUNNER_DIR/.runner"

new_case "public repo"
echo false >"$FAKE/private"
runner add me/App
check "is refused" fails_with "is public"
check "is not registered" not_called "config"
runner add me/App --allow-public
check "can be overridden" succeeds

new_case "unreachable repo"
runner add me/App
runner start me/App
touch "$FAKE/fail-token"
runner remove me/App
check "remove explains --local" fails_with "--local"
check "failed remove keeps the service" not_called "svc uninstall"
runner remove me/App --local
check "local remove works" succeeds
check "local remove uninstalls the service" called "svc uninstall"
check "local remove deletes the folder" missing "$RUNNER_DIR"

new_case "list"
runner add me/App
runner add me/Other
: >"$FAKE/runners"
runner list
check "one line per runner" test "$(grep -c 'not registered on GitHub' <<<"$OUTPUT")" -eq 2
touch "$FAKE/fail-list"
runner list
check "shows request failures" prints "GitHub request failed"

new_case "bad input"
for repo in "" app a/b/c me/.. ../app 'me/a b' 'me/a"b'; do
  runner remove "$repo"
  check "rejects '$repo'" fails_with "OWNER/REPO"
done
runner remove me/App --force
check "rejects unknown options" fails_with "unknown option"
runner stop me/App
check "names a missing runner" fails_with "no runner for me/App"
runner nonsense
check "rejects unknown commands" fails_with "unknown command"
runner --help
check "help succeeds" prints "Usage: runner"

new_case "requirements"
touch "$FAKE/logged-out"
runner add me/App
check "needs a gh login" fails_with "gh auth login"
rm "$FAKE/logged-out"
echo x86_64 >"$FAKE/arch"
runner add me/App
check "needs Apple Silicon" fails_with "Apple Silicon"

new_case "symlink"
ln -s "$RUNNER" "$HOME_DIR/linked-runner"
RUNNER="$HOME_DIR/linked-runner"
runner add me/App
check "uses the real project folder" test -d "$RUNNER_DIR"

[[ $FAILURES -eq 0 ]] || {
  echo "$FAILURES failed"
  exit 1
}
echo "All tests passed"

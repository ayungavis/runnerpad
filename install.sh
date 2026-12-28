#!/bin/sh
set -eu

RELEASES="https://github.com/ayungavis/runnerpad/releases"

fail() {
  echo "runnerpad install: $*" >&2
  exit 1
}

build_name() {
  [ "$(uname -s)" = "Darwin" ] || fail "runnerpad only supports Macs for now"
  if [ "$(uname -m)" = "arm64" ] || [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = "1" ]; then
    echo "runnerpad-aarch64-apple-darwin.tar.gz"
  else
    echo "runnerpad-x86_64-apple-darwin.tar.gz"
  fi
}

download() {
  curl --proto '=https' --tlsv1.2 -fsSL -o "$2" "$1" || fail "could not download $1"
}

main() {
  bin="${RUNNERPAD_INSTALL_DIR:-$HOME/.local/bin}"
  archive="$(build_name)"
  if [ -n "${RUNNERPAD_VERSION:-}" ]; then
    source="$RELEASES/download/v$RUNNERPAD_VERSION"
  else
    source="$RELEASES/latest/download"
  fi

  temporary="$(mktemp -d)"
  trap 'rm -rf "$temporary"' EXIT
  download "$source/$archive" "$temporary/$archive"
  download "$source/$archive.sha256" "$temporary/$archive.sha256"
  (cd "$temporary" && shasum -a 256 -c "$archive.sha256" >/dev/null 2>&1) ||
    fail "the checksum of $archive does not match; try again"
  tar xzf "$temporary/$archive" -C "$temporary" runnerpad
  version="$("$temporary/runnerpad" --version)" || fail "the downloaded program does not run on this Mac"

  mkdir -p "$bin"
  cp "$temporary/runnerpad" "$bin/.runnerpad.new"
  mv -f "$bin/.runnerpad.new" "$bin/runnerpad"
  echo "Installed $version in $bin"

  found="$(command -v runnerpad || true)"
  if [ -z "$found" ]; then
    echo "Add it to your PATH, then open a new terminal:"
    echo "  echo 'export PATH=\"$bin:\$PATH\"' >> ~/.zshrc"
  elif [ "$found" != "$bin/runnerpad" ]; then
    echo "Warning: your PATH finds another runnerpad first: $found"
  fi
}

main

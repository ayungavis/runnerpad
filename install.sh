#!/bin/sh
set -eu

RELEASES="https://github.com/ayungavis/runnerpad/releases"

fail() {
  echo "runnerpad install: $*" >&2
  exit 1
}

build_name() {
  case "$(uname -s)" in
    Darwin) system="apple-darwin" ;;
    Linux) system="unknown-linux-musl" ;;
    MINGW* | MSYS* | CYGWIN*) fail "on Windows, run this in PowerShell: irm $RELEASES/latest/download/install.ps1 | iex" ;;
    *) fail "this installer only supports Mac and Linux" ;;
  esac
  processor="$(uname -m)"
  if [ "$system" = "apple-darwin" ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = "1" ]; then
    processor="arm64"
  fi
  case "$processor" in
    arm64 | aarch64) echo "runnerpad-aarch64-$system.tar.gz" ;;
    x86_64) echo "runnerpad-x86_64-$system.tar.gz" ;;
    *) fail "there is no build for this processor: $processor" ;;
  esac
}

verify() {
  if command -v shasum >/dev/null; then
    shasum -a 256 -c "$1" >/dev/null 2>&1
  else
    sha256sum -c "$1" >/dev/null 2>&1
  fi
}

shell_settings() {
  case "${SHELL:-}" in
    */zsh) echo ".zshrc" ;;
    */bash) if [ "$(uname -s)" = "Darwin" ]; then echo ".bash_profile"; else echo ".bashrc"; fi ;;
    *) echo ".profile" ;;
  esac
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
  (cd "$temporary" && verify "$archive.sha256") ||
    fail "the checksum of $archive does not match; try again"
  tar xzf "$temporary/$archive" -C "$temporary" runnerpad
  version="$("$temporary/runnerpad" --version)" || fail "the downloaded program does not run on this machine"

  mkdir -p "$bin"
  cp "$temporary/runnerpad" "$bin/.runnerpad.new"
  mv -f "$bin/.runnerpad.new" "$bin/runnerpad"
  echo "Installed $version in $bin"

  found="$(command -v runnerpad || true)"
  if [ -z "$found" ]; then
    echo "Add it to your PATH, then open a new terminal:"
    echo "  echo 'export PATH=\"$bin:\$PATH\"' >> ~/$(shell_settings)"
  elif [ "$found" != "$bin/runnerpad" ]; then
    echo "Warning: your PATH finds another runnerpad first: $found"
  fi
}

main

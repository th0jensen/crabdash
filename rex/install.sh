#!/bin/sh
# Installs crabdash-tui and Bless, the log pager, into ~/.local/bin from their
# prebuilt releases, and updates them when run again. Amber's build step runs
# it from a checkout and gets the release of that checkout's version; piped to
# sh, it gets the latest. Without a matching release it builds with cargo.
set -eu
bin="$HOME/.local/bin"
mkdir -p "$bin"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
  *) target= ;;
esac

# fetch REPO TAG ASSET PROGRAM: installs PROGRAM from a release archive.
fetch() {
  [ -n "$target" ] || return 1
  case "$2" in
    latest) url="https://github.com/$1/releases/latest/download/$3" ;;
    *) url="https://github.com/$1/releases/download/$2/$3" ;;
  esac
  rm -rf "$tmp/x" && mkdir -p "$tmp/x"
  curl -fsSL "$url" -o "$tmp/archive.tar.gz" 2>/dev/null || return 1
  tar -xzf "$tmp/archive.tar.gz" -C "$tmp/x" || return 1
  found=$(find "$tmp/x" -type f -name "$4" | head -n 1)
  [ -n "$found" ] || return 1
  install -m 755 "$found" "$bin/$4"
}

root=$(cd "$(dirname "$0")/.." 2>/dev/null && pwd || true)
tag=latest
if [ -n "$root" ] && [ -f "$root/crates/tui/Cargo.toml" ]; then
  version=$(awk -F'"' '/^version/ {print $2; exit}' "$root/Cargo.toml")
  tag="v$version"
else
  root=
fi

if fetch th0jensen/crabdash "$tag" "crabdash-tui-$target.tar.gz" crabdash-tui; then
  echo "Installed crabdash-tui ($tag) in $bin."
else
  cargo=$(command -v cargo 2>/dev/null || echo "$HOME/.cargo/bin/cargo")
  if [ ! -x "$cargo" ]; then
    echo "No crabdash-tui release for $(uname -sm) ($tag), and cargo isn't installed to build it." >&2
    echo "Install Rust from https://rustup.rs, then run this again." >&2
    exit 1
  fi
  echo "No crabdash-tui release for $(uname -sm) ($tag); building it with cargo."
  # Use the rustc beside this cargo: a PATH that mixes Homebrew's cargo with
  # rustup's rustc fails with E0514.
  real=$(realpath "$cargo" 2>/dev/null || echo "$cargo")
  if [ -z "${RUSTC:-}" ] && [ -x "$(dirname "$real")/rustc" ]; then
    RUSTC="$(dirname "$real")/rustc"
    export RUSTC
  fi
  if [ -n "$root" ]; then
    "$cargo" install --locked --root "$HOME/.local" --path "$root/crates/tui"
  else
    "$cargo" install --locked --root "$HOME/.local" --git https://github.com/th0jensen/crabdash crabdash-tui
  fi
fi

if fetch th0jensen/bless latest "bless-$target.tar.gz" bless; then
  ln -sf bless "$bin/bls"
  echo "Installed Bless in $bin."
else
  echo "Couldn't install Bless; logs use the built-in viewer."
fi

case ":$PATH:" in
  *":$bin:"*) ;;
  *) echo "Add $bin to PATH to run crabdash-tui from a shell." ;;
esac

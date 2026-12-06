#!/bin/sh
# Installs crabdash-tui and Bless, the log pager, and updates them when run
# again. Amber's build step runs it from the checkout; piped to sh, it
# installs crabdash-tui from GitHub instead.
set -eu
cargo=$(command -v cargo 2>/dev/null || echo "$HOME/.cargo/bin/cargo")
if [ ! -x "$cargo" ]; then
  echo "cargo isn't on $(uname -n). Install Rust from https://rustup.rs, then run this again." >&2
  exit 1
fi
# Build with the rustc installed beside this cargo: a PATH that mixes
# Homebrew's cargo with rustup's rustc fails with E0514.
real=$(realpath "$cargo" 2>/dev/null || echo "$cargo")
if [ -z "${RUSTC:-}" ] && [ -x "$(dirname "$real")/rustc" ]; then
  RUSTC="$(dirname "$real")/rustc"
  export RUSTC
fi
root=$(cd "$(dirname "$0")/.." 2>/dev/null && pwd || true)
if [ -n "$root" ] && [ -f "$root/crates/tui/Cargo.toml" ]; then
  "$cargo" install --locked --path "$root/crates/tui"
else
  "$cargo" install --locked --git https://github.com/th0jensen/crabdash crabdash-tui
fi

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
  *) echo "No Bless release for $(uname -sm); logs use the built-in viewer."; exit 0 ;;
esac
bin="$HOME/.local/bin"
mkdir -p "$bin"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
if curl -fsSL "https://github.com/th0jensen/bless/releases/latest/download/bless-$target.tar.gz" -o "$tmp/bless.tar.gz" \
  && tar -xzf "$tmp/bless.tar.gz" -C "$tmp"; then
  found=$(find "$tmp" -type f -name bless | head -n 1)
  install -m 755 "$found" "$bin/bless"
  ln -sf bless "$bin/bls"
  echo "Installed Bless in $bin."
else
  echo "Couldn't download Bless; logs use the built-in viewer."
fi

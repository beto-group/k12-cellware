#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$DIR"

rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl >/dev/null
LLD="$(find "$(rustc --print sysroot)" -name rust-lld | head -n 1)"
if [[ -z "$LLD" ]]; then
  echo "ERROR: rust-lld not found in rustc sysroot" >&2
  exit 1
fi

echo "Building static Linux musl binaries with $LLD"
RUSTFLAGS="-C linker-flavor=ld.lld -C target-feature=+crt-static" \
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="$LLD" \
  cargo build --release --target x86_64-unknown-linux-musl

RUSTFLAGS="-C linker-flavor=ld.lld -C target-feature=+crt-static" \
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="$LLD" \
  cargo build --release --target aarch64-unknown-linux-musl

file target/x86_64-unknown-linux-musl/release/k12_pure target/aarch64-unknown-linux-musl/release/k12_pure
ls -lh target/x86_64-unknown-linux-musl/release/k12_pure target/aarch64-unknown-linux-musl/release/k12_pure

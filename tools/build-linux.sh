#!/bin/sh
# Build the headless server as a static Linux binary (x86_64, musl) from any OS, without a
# Linux toolchain: Rust's bundled linker (rust-lld) and musl's self-contained startup files.
# Output: dist/linux/j2me-server (copy it to the Ubuntu server and chmod +x).
set -e
cd "$(dirname "$0")/.."
rustup target add x86_64-unknown-linux-musl >/dev/null
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
    cargo build --release --target x86_64-unknown-linux-musl -p j2me-server
mkdir -p dist/linux
cp target/x86_64-unknown-linux-musl/release/j2me-server dist/linux/
ls -l dist/linux/j2me-server

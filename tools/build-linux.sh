#!/bin/sh
# Build the headless server and the control tool as static Linux binaries (x86_64, musl) from
# any OS, without a Linux toolchain: Rust's bundled linker (rust-lld) and musl's self-contained
# startup files. Output: dist/linux/rustjar-server, dist/linux/rustjar-ctl (copy them to the
# Ubuntu server and chmod +x).
set -e
cd "$(dirname "$0")/.."
rustup target add x86_64-unknown-linux-musl >/dev/null
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
    cargo build --release --target x86_64-unknown-linux-musl -p j2me-server -p rustjar-ctl
mkdir -p dist/linux
for b in rustjar-server rustjar-ctl; do
    cp "target/x86_64-unknown-linux-musl/release/$b" dist/linux/
done
ls -l dist/linux

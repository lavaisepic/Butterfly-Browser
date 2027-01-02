#!/bin/sh
# Builds Butterfly for Linux. Run on Linux: sh build-linux.sh
# Needs: Rust, git, and the WebKitGTK development packages.
# Debian / Ubuntu: sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libssl-dev
set -e
cd "$(dirname "$0")"
cargo build --release
mkdir -p dist
# One file with the program inside. The updater downloads this same file.
tar -czf dist/Butterfly-Linux.tar.gz -C target/release butterfly
echo "Done: dist/Butterfly-Linux.tar.gz"
echo "Run it with: ./target/release/butterfly"

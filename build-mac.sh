#!/bin/sh
# Builds Butterfly.app for Intel and Apple silicon Macs. Run on a Mac: sh build-mac.sh
set -e
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
echo "Building Butterfly $version from: $(pwd)"
# Both kinds, so the same app runs on Intel Macs and on Apple silicon.
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null 2>&1 || true
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
app=target/Butterfly.app/Contents
rm -rf target/Butterfly.app
mkdir -p $app/MacOS $app/Resources
lipo -create target/aarch64-apple-darwin/release/butterfly target/x86_64-apple-darwin/release/butterfly -output $app/MacOS/butterfly
lipo -archs $app/MacOS/butterfly
# A ready-made Mac icon. The build stops if it is missing.
cp assets/butterfly.icns $app/Resources/
cat > $app/Info.plist <<P
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Butterfly</string>
<key>CFBundleIdentifier</key><string>com.lavaisepic.butterfly</string>
<key>CFBundleExecutable</key><string>butterfly</string>
<key>CFBundleIconFile</key><string>butterfly</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>10.15</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSCameraUsageDescription</key><string>A website wants to use your camera.</string>
<key>NSMicrophoneUsageDescription</key><string>A website wants to use your microphone.</string>
</dict></plist>
P
codesign --force -s - target/Butterfly.app
# The file to upload to the GitHub release. Butterfly updates itself from it.
ditto -c -k --keepParent target/Butterfly.app target/Butterfly-Mac.zip
echo "Done: target/Butterfly.app and target/Butterfly-Mac.zip"
# Quit any older copy first, or macOS just brings that one forward.
pkill -x butterfly || true
sleep 1
open target/Butterfly.app

#!/bin/sh
# Builds Butterfly.app. Run on a Mac: sh build-mac.sh
set -e
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
echo "Building Butterfly $version from: $(pwd)"
cargo build --release
app=target/Butterfly.app/Contents
rm -rf target/Butterfly.app
mkdir -p $app/MacOS $app/Resources
cp target/release/butterfly $app/MacOS/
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
<key>NSHighResolutionCapable</key><true/>
<key>NSCameraUsageDescription</key><string>A website wants to use your camera.</string>
<key>NSMicrophoneUsageDescription</key><string>A website wants to use your microphone.</string>
</dict></plist>
P
codesign --force -s - target/Butterfly.app
# The file to upload to the GitHub release. Butterfly updates itself from it.
ditto -c -k --keepParent target/Butterfly.app target/Butterfly-MACOS.zip
echo "Done: target/Butterfly.app and target/Butterfly-MACOS.zip"
# Quit any older copy first, or macOS just brings that one forward.
pkill -x butterfly || true
sleep 1
open target/Butterfly.app

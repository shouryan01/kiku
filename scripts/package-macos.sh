#!/bin/bash
# Run from the repository root after cargo build --release.
set -euo pipefail
target_dir=${CARGO_TARGET_DIR:-target}
app="$target_dir/release/Kiku.app"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
icons="$work/Kiku.iconset"
mkdir -p "$icons" "$app/Contents/MacOS" "$app/Contents/Resources"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/kiku-logo.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$((2*size))" "$((2*size))" assets/kiku-logo.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/Kiku.icns"
install -m 755 "$target_dir/release/kiku" "$app/Contents/MacOS/kiku"
version=$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.shouryan01.kiku</string>
<key>CFBundleName</key><string>Kiku</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleExecutable</key><string>kiku</string>
<key>CFBundleIconFile</key><string>Kiku.icns</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>${GITHUB_RUN_NUMBER:-1}</string>
<key>LSUIElement</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Kiku records speech while you hold your dictation key.</string>
<key>NSAppleEventsUsageDescription</key><string>Kiku pauses and resumes music while you dictate.</string>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"

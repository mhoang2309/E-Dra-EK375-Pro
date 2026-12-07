#!/usr/bin/env bash
# Build the EK375 desktop app for macOS: tests, release build, dist/EK375.app and
# dist/EK375-<version>-macos-<arch>.zip. The .app opens like any Mac app (no Terminal window).
#
#   tools/build-app-mac.sh              build everything (tests included)
#   tools/build-app-mac.sh --skip-tests build without running the tests
#   tools/build-app-mac.sh --install    build, then copy EK375.app to /Applications
#
# Skin: if `E-Dra EK375Pro Driver/` sits at the repo root its skin, fonts and GIF are embedded
# (the UI looks like the original app); otherwise the built-in drawn skin is used.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
skip_tests=0
install=0
for a in "$@"; do
    case "$a" in
        --skip-tests) skip_tests=1 ;;
        --install) install=1 ;;
        *) echo "unknown option: $a" >&2; exit 2 ;;
    esac
done

step() { printf '\n== %s\n' "$1"; }

step "Prerequisites"
command -v cargo >/dev/null || { echo "cargo not found (install Rust from https://rustup.rs)" >&2; exit 1; }
version="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -1)"
arch="$(uname -m)"
echo "version: $version ($arch)"
if [ -f "$root/E-Dra EK375Pro Driver/skins/theme1/main_bkg.png" ]; then
    echo "skin: vendor folder found, embedding the original E-Dra skin"
else
    echo "skin: built-in (vendor folder not present)"
fi

if [ "$skip_tests" -eq 0 ]; then
    step "Tests"
    (cd "$root" && cargo test --quiet)
    (cd "$root/ui" && cargo test --quiet)
fi

step "Release build"
(cd "$root/ui" && cargo build --release)
bin="$root/ui/target/release/ek375-ui"

step "Packaging"
dist="$root/dist"
app="$dist/EK375.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/EK375"

# Icon: ui/assets/app.ico -> AppIcon.icns.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
iconset="$tmp/AppIcon.iconset"
mkdir -p "$iconset"
sips -s format png "$root/ui/assets/app.ico" --out "$tmp/icon.png" >/dev/null
for s in 16 32 128 256 512; do
    sips -z $s $s "$tmp/icon.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z $d $d "$tmp/icon.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>EK375</string>
    <key>CFBundleDisplayName</key><string>EK375 Keyboard Manager</string>
    <key>CFBundleIdentifier</key><string>io.github.mhoang2309.ek375</string>
    <key>CFBundleExecutable</key><string>EK375</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSHumanReadableCopyright</key><string>Copyright (c) 2026 hoangnguyen. MIT License.</string>
    <key>NSAudioCaptureUsageDescription</key><string>EK375 nghe âm thanh đang phát để làm đèn bàn phím nháy theo nhạc.</string>
    <key>NSMicrophoneUsageDescription</key><string>EK375 nghe âm thanh để làm đèn bàn phím nháy theo nhạc.</string>
</dict>
</plist>
EOF

# Ad-hoc signature over the whole bundle so macOS keeps the audio permission for the app.
codesign --force --deep --sign - "$app"

zip="$dist/EK375-$version-macos-$arch.zip"
rm -f "$zip"
(cd "$dist" && ditto -c -k --keepParent EK375.app "$(basename "$zip")")

if [ "$install" -eq 1 ]; then
    step "Install"
    rm -rf "/Applications/EK375.app"
    cp -R "$app" /Applications/
    echo "installed: /Applications/EK375.app"
fi

step "Produced"
du -sh "$app" "$zip"

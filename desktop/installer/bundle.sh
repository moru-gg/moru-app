#!/bin/sh
# Makes the app for a Mac out of a built program: `.app.tar.gz` is what the updater fetches, `.dmg` what people download.
#
#   installer/bundle.sh target/aarch64-apple-darwin/release/moru 3.0.0 moru_3.0.0_aarch64
set -eu
program=$1 version=$2 out=$3
here=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# It has been called that since moru 2: whoever drags this one into Applications replaces the other. People see `moru`.
name="moru 2.app"
app="$work/$name"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/moru2"
chmod 755 "$app/Contents/MacOS/moru2"
cp "$here/../../app/src-tauri/icons/icon.icns" "$app/Contents/Resources/moru.icns"
sed -e "s/@VERSION@/$version/" -e "s/@NUMBERS@/${version%%-*}/" "$here/Info.plist" > "$app/Contents/Info.plist"

# There is no Developer ID yet. Apple silicon starts nothing that isn't signed at all.
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

# Otherwise tar packs a second file for each one that has attributes.
COPYFILE_DISABLE=1 tar -czf "$out.app.tar.gz" -C "$work" "$name"

mkdir "$work/disk"
mv "$app" "$work/disk/"
ln -s /Applications "$work/disk/Applications"
hdiutil create -quiet -volname moru -srcfolder "$work/disk" -format UDZO -ov "$out.dmg"

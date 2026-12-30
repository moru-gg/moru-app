#!/bin/sh
# macOS 앱 생성. .app.tar.gz는 업데이트용, .dmg는 배포용
#
#   installer/bundle.sh target/aarch64-apple-darwin/release/moru 3.0.0 moru_3.0.0_aarch64
set -eu
program=$1 version=$2 out=$3
here=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# 모루 2와 같은 이름으로 Applications 폴더의 앱을 교체. 화면에는 moru로 표시
name="moru 2.app"
app="$work/$name"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/moru2"
chmod 755 "$app/Contents/MacOS/moru2"
cp "$here/../../app/src-tauri/icons/icon.icns" "$app/Contents/Resources/moru.icns"
sed -e "s/@VERSION@/$version/" -e "s/@NUMBERS@/${version%%-*}/" "$here/Info.plist" > "$app/Contents/Info.plist"

# Developer ID가 없어 임시 서명 사용. Apple Silicon은 서명되지 않은 앱을 실행하지 않음
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

# 확장 속성이 저장되는 보조 파일(._*) 제외
COPYFILE_DISABLE=1 tar -czf "$out.app.tar.gz" -C "$work" "$name"

mkdir "$work/disk"
mv "$app" "$work/disk/"
ln -s /Applications "$work/disk/Applications"
hdiutil create -quiet -volname moru -srcfolder "$work/disk" -format UDZO -ov "$out.dmg"

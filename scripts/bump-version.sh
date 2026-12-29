#!/usr/bin/env bash
# 엔진, 모루 2, 모루 3의 버전을 변경하고 릴리스 커밋 생성
#
#   scripts/bump-version.sh 3.0.0                 # 버전 변경, 커밋
#   scripts/bump-version.sh 3.0.0-beta.1 --tag    # 버전 변경, 커밋, 태그 v3.0.0-beta.1
#
# 태그를 올리면 .github/workflows/release.yml이 버전을 확인하고 릴리스 초안 생성
set -euo pipefail

VERSION="${1:?usage: bump-version.sh <semver> [--tag]}"
semver='^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$'
if ! [[ "$VERSION" =~ $semver ]]; then
  echo "error: '$VERSION' is not X.Y.Z or X.Y.Z-pre (2.0.0-beta.1)" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# 엔진. 모든 crate가 workspace의 버전을 사용
sed -i.bak '/^\[workspace\.package\]/,/^\[/ s/^version = ".*"/version = "'"$VERSION"'"/' Cargo.toml
rm -f Cargo.toml.bak
grep -q "^version = \"$VERSION\"" Cargo.toml || { echo "error: Cargo.toml version not updated" >&2; exit 1; }

# Cargo.lock에서 workspace crate의 버전만 갱신
cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null

sed -i.bak 's/^  "version": ".*",$/  "version": "'"$VERSION"'",/' app/package.json
rm -f app/package.json.bak
grep -q "\"version\": \"$VERSION\"" app/package.json || { echo "error: app/package.json version not updated" >&2; exit 1; }

# 모루 2 (별도의 workspace). 앱 버전은 tauri.conf.json에서 사용
sed -i.bak '/^\[package\]/,/^\[/ s/^version = ".*"/version = "'"$VERSION"'"/' app/src-tauri/Cargo.toml
rm -f app/src-tauri/Cargo.toml.bak
grep -q "^version = \"$VERSION\"" app/src-tauri/Cargo.toml || { echo "error: app/src-tauri/Cargo.toml version not updated" >&2; exit 1; }
(cd app/src-tauri && { cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null; })

sed -i.bak 's/^  "version": ".*",$/  "version": "'"$VERSION"'",/' app/src-tauri/tauri.conf.json
rm -f app/src-tauri/tauri.conf.json.bak
grep -q "\"version\": \"$VERSION\"" app/src-tauri/tauri.conf.json || { echo "error: app/src-tauri/tauri.conf.json version not updated" >&2; exit 1; }

# 모루 3 (별도의 workspace)
sed -i.bak '/^\[workspace\.package\]/,/^\[/ s/^version = ".*"/version = "'"$VERSION"'"/' desktop/Cargo.toml
rm -f desktop/Cargo.toml.bak
grep -q "^version = \"$VERSION\"" desktop/Cargo.toml || { echo "error: desktop/Cargo.toml version not updated" >&2; exit 1; }
(cd desktop && { cargo update --workspace --offline >/dev/null 2>&1 || cargo update --workspace >/dev/null; })

git add Cargo.toml Cargo.lock app/package.json desktop/Cargo.toml desktop/Cargo.lock \
  app/src-tauri/Cargo.toml app/src-tauri/Cargo.lock app/src-tauri/tauri.conf.json
git commit -m "release: v$VERSION"

if [[ "${2:-}" == "--tag" ]]; then
  git tag "v$VERSION"
  echo "tagged v$VERSION. Push: git push origin HEAD v$VERSION"
else
  echo "bumped to $VERSION. Tag: git tag v$VERSION"
fi

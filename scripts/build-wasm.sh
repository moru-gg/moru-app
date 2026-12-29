#!/usr/bin/env bash
# 브라우저용 모루(moru-wasm) 빌드
#
#   scripts/build-wasm.sh <출력 폴더>
#
# 출력: WASM 모듈, JavaScript와 타입, 게임 언어 파일, 빌드 커밋이 적힌 README.md
#
# 필요한 도구
# - wasm32-unknown-unknown 타깃
# - wasm-bindgen (Cargo.lock과 같은 버전)
# - wasm-opt (binaryen)
set -euo pipefail

OUT="${1:?usage: build-wasm.sh <folder>}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BINDGEN="$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)"
if [[ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $BINDGEN" ]]; then
  echo "error: needs wasm-bindgen $BINDGEN: cargo install wasm-bindgen-cli --version $BINDGEN" >&2
  exit 1
fi
command -v wasm-opt >/dev/null || { echo "error: needs wasm-opt (binaryen)" >&2; exit 1; }

# 오류 메시지에 들어가는 소스 경로에서 빌드 환경의 경로 제거
CARGO="${CARGO_HOME:-$HOME/.cargo}"
export RUSTFLAGS="--remap-path-prefix=$ROOT=moru --remap-path-prefix=$CARGO/registry/src=crates"
cargo build --locked -p moru-wasm --profile wasm --target wasm32-unknown-unknown

rm -rf "$OUT"/{moru.js,moru.d.ts,moru_bg.wasm,lang,README.md}
wasm-bindgen --target web --out-name moru --out-dir "$OUT" \
  "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/wasm/moru_wasm.wasm"
rm "$OUT/moru_bg.wasm.d.ts"
# 타입은 moru.d.ts에 있으므로 JavaScript 타입 검사에서 제외
{ echo '// @ts-nocheck'; cat "$OUT/moru.js"; } > "$OUT/moru.js.new" && mv "$OUT/moru.js.new" "$OUT/moru.js"
wasm-opt -Oz --enable-bulk-memory --enable-multivalue --enable-mutable-globals \
  --enable-nontrapping-float-to-int --enable-reference-types --enable-sign-ext \
  --strip-debug --strip-producers -o "$OUT/moru_bg.wasm" "$OUT/moru_bg.wasm"
mkdir "$OUT/lang"
cp crates/moru-core/assets/vanilla/*/*.json "$OUT/lang/"

COMMIT="$(git rev-parse HEAD)"
[[ -z "$(git status --porcelain -- Cargo.toml Cargo.lock rust-toolchain.toml crates scripts/build-wasm.sh)" ]] || COMMIT="$COMMIT with changes"
SHA="$( (sha256sum "$OUT/moru_bg.wasm" 2>/dev/null || shasum -a 256 "$OUT/moru_bg.wasm") | cut -d' ' -f1)"
cat > "$OUT/README.md" <<EOF
# moru for the browser

Built with \`scripts/build-wasm.sh\` from [moru-app](https://github.com/moru-gg/moru-app); nothing here is edited by hand.

- commit \`$COMMIT\`
- \`moru_bg.wasm\` sha256 \`$SHA\`
EOF
cat "$OUT/README.md"

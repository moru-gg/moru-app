#!/bin/sh
# Windows 설치 파일 생성. NSIS 3 필요. Linux에서도 실행 가능
#
#   installer/build.sh target/release/moru.exe 3.0.0 moru_3.0.0_x64-setup.exe [preview]
#
# preview: 설치된 모루와 별도로 설치되는 버전
set -eu
program=$(realpath "$1") version=$2 out=$(realpath -m "$3") kind=${4:-}
case $kind in '' | preview) ;; *) echo "there is no $kind" >&2; exit 1 ;; esac
cd "$(dirname "$0")"
icon=$(realpath ../../app/src-tauri/icons/icon.ico)
# Git Bash에서는 NSIS에 Windows 경로 전달
if command -v cygpath > /dev/null; then
  program=$(cygpath -w "$program") out=$(cygpath -w "$out") icon=$(cygpath -w "$icon")
fi
kilobytes=$(($(wc -c < "$program") / 1024 + 1))
# Windows 버전 정보는 숫자 네 개로 구성
numbers="${version%%-*}.0"
# 필요한 저장 공간: 새 버전, 이전 버전, 백신의 검사용 사본
megabytes=$((kilobytes * 3 / 1024 + 50))
makensis -V2 -INPUTCHARSET UTF8 "-DPROGRAM=$program" "-DVERSION=$version" "-DNUMBERS=$numbers" "-DOUT=$out" \
  "-DKILOBYTES=$kilobytes" "-DMEGABYTES=$megabytes" "-DICON=$icon" ${kind:+-DPREVIEW} moru.nsi

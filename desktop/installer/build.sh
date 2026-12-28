#!/bin/sh
# Makes the installer for Windows out of a built program. NSIS 3 has to be there; it makes it on Linux too.
#
#   installer/build.sh target/release/moru.exe 3.0.0 moru_3.0.0_x64-setup.exe [preview]
#
# With `preview` it goes beside the moru that is there, and doesn't touch it.
set -eu
program=$(realpath "$1") version=$2 out=$(realpath -m "$3") kind=${4:-}
case $kind in '' | preview) ;; *) echo "there is no $kind" >&2; exit 1 ;; esac
cd "$(dirname "$0")"
icon=$(realpath ../../app/src-tauri/icons/icon.ico)
# In Git's shell on Windows, where NSIS wants Windows' own paths.
if command -v cygpath > /dev/null; then
  program=$(cygpath -w "$program") out=$(cygpath -w "$out") icon=$(cygpath -w "$icon")
fi
kilobytes=$(($(wc -c < "$program") / 1024 + 1))
# What Windows takes for a version is four numbers.
numbers="${version%%-*}.0"
# The new one lies beside the old one for a moment, and a virus scanner wants a copy.
megabytes=$((kilobytes * 3 / 1024 + 50))
makensis -V2 -INPUTCHARSET UTF8 "-DPROGRAM=$program" "-DVERSION=$version" "-DNUMBERS=$numbers" "-DOUT=$out" \
  "-DKILOBYTES=$kilobytes" "-DMEGABYTES=$megabytes" "-DICON=$icon" ${kind:+-DPREVIEW} moru.nsi

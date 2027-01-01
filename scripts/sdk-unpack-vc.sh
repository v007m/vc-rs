#!/bin/sh
# Copies `vc` (`vc.exe` on Windows) out of the release archive dist built for a target into a
# folder, with mode 0755, and prints its path, for the SDK packages build-sdk-packages.yml makes (D1133).
#   sdk-unpack-vc.sh <dist-folder> <target> <out-folder>
# The archive is `vc-cli-<target>.tar.xz`, or `.zip` for Windows (unzip, else 7z). Exits 2 when it
# or `vc` is missing.
set -eu

if [ "$#" -ne 3 ]; then
  echo "usage: sdk-unpack-vc.sh <dist-folder> <target> <out-folder>" >&2
  exit 2
fi
dist=$1 target=$2 out=$3
case "$target" in
  *windows*) name=vc.exe archive="$dist/vc-cli-$target.zip" ;;
  *) name=vc archive="$dist/vc-cli-$target.tar.xz" ;;
esac
if [ ! -f "$archive" ]; then
  echo "error: no release archive $archive" >&2
  exit 2
fi
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
case "$archive" in
  # Git Bash on the Windows runners has no unzip; 7-Zip is on their images.
  *.zip)
    if command -v unzip >/dev/null 2>&1; then
      unzip -q "$archive" -d "$scratch"
    elif command -v 7z >/dev/null 2>&1; then
      # 7z is a Windows program: give it a Windows path, which MSYS would not convert after -o.
      dest=$scratch
      if command -v cygpath >/dev/null 2>&1; then dest=$(cygpath -w "$scratch"); fi
      7z x -y -o"$dest" "$archive" >/dev/null
    else
      echo "error: neither unzip nor 7z can open $archive" >&2
      exit 2
    fi
    ;;
  *) tar -xJf "$archive" -C "$scratch" ;;
esac
found=$(find "$scratch" -type f -name "$name" -print | sed -n 1p)
if [ -z "$found" ]; then
  echo "error: $archive has no $name" >&2
  exit 2
fi
mkdir -p "$out"
cp "$found" "$out/$name"
chmod 0755 "$out/$name"
printf '%s\n' "$out/$name"

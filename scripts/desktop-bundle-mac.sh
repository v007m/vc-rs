#!/usr/bin/env bash
# Builds the macOS desktop app and its disk image (#98, D1607, D1616; docs/design/desktop.md).
#
#   scripts/desktop-bundle-mac.sh [--target <triple>] [--profile <notary profile> [--identity <SHA-1>]]
#
# Builds the web UI, then Vibranium.app with `cargo tauri build --bundles app`, then
# Vibranium_<version>_<arch>.dmg (the app beside a link to /Applications) with hdiutil, both under
# target/release/bundle (CARGO_TARGET_DIR's, when it is set; target/<triple>/release/bundle with
# --target, e.g. x86_64-apple-darwin on an Apple silicon Mac). With --profile,
# scripts/desktop-sign-mac.sh signs, notarises and staples the app before the image is made from
# it, then the image. Without it both stay unsigned, for local use only.
set -euo pipefail
cd "$(dirname "$0")/.."

die() {
  printf 'desktop-bundle-mac: %s\n' "$1" >&2
  exit "${2:-1}"
}

sign=()
target=
while [[ $# -gt 0 ]]; do
  case $1 in
    --profile | --identity)
      [[ -n ${2:-} ]] || die "$1 needs a value" 2
      sign+=("$1" "$2")
      shift 2
      ;;
    --target)
      [[ -n ${2:-} ]] || die "$1 needs a value" 2
      target=$2
      shift 2
      ;;
    -h | --help) sed -n '2,11s/^# \{0,1\}//p' "$0"; exit 0 ;;
    *) die "unknown argument $1" 2 ;;
  esac
done

[[ $(uname -s) == Darwin ]] || die 'the macOS bundle builds on macOS only'
if [[ ${#sign[@]} -gt 0 && " ${sign[*]} " != *' --profile '* ]]; then
  die '--identity needs --profile' 2
fi
command -v cargo-tauri >/dev/null || die 'cargo tauri is missing; run mise install (tauri-cli is pinned in mise.toml)'

root=$(pwd)
bundle=${CARGO_TARGET_DIR:-$root/target}${target:+/$target}/release/bundle
app=$bundle/macos/Vibranium.app

pnpm --dir web build
(cd crates/apps/desktop && cargo tauri build --bundles app ${target:+--target "$target"})
[[ -d $app ]] || die "cargo tauri build made no $app"
if [[ ${#sign[@]} -gt 0 ]]; then
  scripts/desktop-sign-mac.sh "${sign[@]}" "$app"
fi

version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
arch=${target%%-*}
[[ -n $arch ]] || arch=$(uname -m)
[[ $arch == arm64 ]] && arch=aarch64
dmg=$bundle/dmg/Vibranium_${version}_${arch}.dmg

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Vibranium.app"
ln -s /Applications "$stage/Applications"
mkdir -p "$bundle/dmg"
hdiutil create -volname Vibranium -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg" >/dev/null
if [[ ${#sign[@]} -gt 0 ]]; then
  scripts/desktop-sign-mac.sh "${sign[@]}" "$dmg"
fi
printf 'desktop-bundle-mac: %s\ndesktop-bundle-mac: %s\n' "$app" "$dmg"

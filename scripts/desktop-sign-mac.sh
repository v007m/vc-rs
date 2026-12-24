#!/usr/bin/env bash
# Signs, notarises and staples the macOS desktop app (#98, D1612; docs/design/desktop.md).
#
#   scripts/desktop-sign-mac.sh --profile <notary profile> [--identity <SHA-1>] <Vibranium.app | Vibranium.dmg>
#
# A .app is signed with the hardened runtime and crates/apps/desktop/entitlements.plist, sent to
# Apple's notary service as a zip, stapled and checked with spctl. A .dmg (built from an app
# signed the same way, as `cargo tauri build` does with APPLE_SIGNING_IDENTITY set) is signed,
# notarised, stapled and checked.
#
# It reads no secret from a file. The certificate is the "Developer ID Application" identity in
# the login keychain, and the notary credentials are the keychain profile that
# `xcrun notarytool store-credentials <profile>` made. With no such identity it stops and says
# what to create.
set -euo pipefail
cd "$(dirname "$0")/.."

readonly ENTITLEMENTS=crates/apps/desktop/entitlements.plist
readonly KIND='Developer ID Application'

die() {
  printf 'desktop-sign-mac: %b\n' "$1" >&2
  exit "${2:-1}"
}

usage() {
  sed -n '2,15s/^# \{0,1\}//p' "$0"
}

profile='' identity='' target=''
while [[ $# -gt 0 ]]; do
  case $1 in
    --profile) profile=${2:-}; shift 2 ;;
    --identity) identity=${2:-}; shift 2 ;;
    -h | --help) usage; exit 0 ;;
    -*) die "unknown option $1" 2 ;;
    *) target=${1%/}; shift ;;
  esac
done

[[ $(uname -s) == Darwin ]] || die 'signing and notarising need macOS'
[[ -n $profile ]] || die 'pass --profile <name>, the notarytool keychain profile (docs/design/desktop.md)' 2
[[ $target == *.app || $target == *.dmg ]] || die 'pass a .app or a .dmg' 2
[[ -e $target ]] || die "nothing at $target" 2

# The Developer ID Application identities in the keychain, one "<SHA-1> \"<name>\"" per line.
identities=$(security find-identity -v -p codesigning | awk -v kind="\"$KIND: " 'index($0, kind) { print $2, substr($0, index($0, "\"")) }')
if [[ -z $identities ]]; then
  die "no \"$KIND\" identity in the keychain. The Apple Development and Apple Distribution certificates
  cannot sign an app shipped outside the Mac App Store. The team's Account Holder creates one in
  Xcode > Settings > Accounts > (team) > Manage Certificates > + > $KIND (docs/design/desktop.md)."
fi
if [[ -z $identity ]]; then
  [[ $(wc -l <<<"$identities") -eq 1 ]] || die "several $KIND identities; pick one with --identity <SHA-1>:\n$identities" 2
  identity=${identities%% *}
elif ! awk -v id="$identity" '$1 == id { found = 1 } END { exit !found }' <<<"$identities"; then
  die "$identity is not the SHA-1 of a $KIND identity in the keychain:\n$identities" 2
fi

if ! xcrun notarytool history --keychain-profile "$profile" >/dev/null 2>&1; then
  die "the keychain profile $profile holds no notary credentials that work; store them with
  xcrun notarytool store-credentials $profile --key <AuthKey_ID.p8> --key-id <ID> --issuer <issuer UUID>"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Sends $1 to the notary service and waits; stops unless Apple accepted it.
notarise() {
  local answer status
  answer=$(xcrun notarytool submit "$1" --keychain-profile "$profile" --wait --output-format json)
  status=$(plutil -extract status raw -o - - <<<"$answer") || die "the notary service gave no status:\n$answer"
  [[ $status == Accepted ]] || die "the notary service says $status; see xcrun notarytool log <id> --keychain-profile $profile:\n$answer"
}

if [[ $target == *.app ]]; then
  codesign --force --options runtime --timestamp --entitlements "$ENTITLEMENTS" --sign "$identity" "$target"
  codesign --verify --strict --verbose=2 "$target"
  ditto -c -k --keepParent "$target" "$work/upload.zip"
  notarise "$work/upload.zip"
  xcrun stapler staple "$target"
  spctl --assess --type execute -vv "$target"
else
  codesign --force --timestamp --sign "$identity" "$target"
  notarise "$target"
  xcrun stapler staple "$target"
  spctl --assess --type open --context context:primary-signature -vv "$target"
fi
xcrun stapler validate "$target"
printf 'desktop-sign-mac: %s is signed, notarised and stapled\n' "$target"

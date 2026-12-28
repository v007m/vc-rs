#!/usr/bin/env bash
# CI only (build-desktop.yml, #98, D1742): puts the Developer ID Application certificate and the
# notary credentials from the environment into a temporary keychain, made the default, so
# scripts/desktop-sign-mac.sh finds both as it does on a Mac set up by hand (D1612).
#
#   scripts/desktop-ci-keychain-mac.sh <notary profile>
#
# Reads APPLE_CERTIFICATE (the .p12, base64), APPLE_CERTIFICATE_PASSWORD, APPLE_API_ISSUER,
# APPLE_API_KEY (the key ID) and APPLE_API_KEY_P8 (the .p8's text). It prints none of them, and
# the decoded files are removed before it exits.
set -euo pipefail

die() {
  printf 'desktop-ci-keychain-mac: %s\n' "$1" >&2
  exit "${2:-1}"
}

profile=${1:-}
[[ -n $profile ]] || die 'pass the notary profile name' 2
[[ $(uname -s) == Darwin ]] || die 'the keychain is a macOS one'
work=${RUNNER_TEMP:-}
[[ -n $work ]] || die 'this runs in GitHub Actions only (RUNNER_TEMP is not set)' 2
for name in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8; do
  [[ -n ${!name:-} ]] || die "$name is not set" 2
done

umask 077
certificate=$work/developer-id.p12 key=$work/AuthKey.p8
trap 'rm -f "$certificate" "$key"' EXIT
printf '%s' "$APPLE_CERTIFICATE" | base64 --decode >"$certificate"
printf '%s\n' "$APPLE_API_KEY_P8" >"$key"

keychain=$work/vibranium-signing.keychain-db
password=$(openssl rand -hex 24)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$certificate" -k "$keychain" -f pkcs12 -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
existing=()
while IFS= read -r line; do
  line=${line#"${line%%[![:space:]]*}"}
  existing+=("${line//\"/}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "$keychain" "${existing[@]}"
security default-keychain -d user -s "$keychain"
xcrun notarytool store-credentials "$profile" --key "$key" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" >/dev/null
printf 'desktop-ci-keychain-mac: the signing identity and the notary profile %s are ready\n' "$profile"

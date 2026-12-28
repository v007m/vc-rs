#!/usr/bin/env bash
# The desktop app's size budgets (#98, D1609), checked in build-desktop.yml: the vc-desktop
# binary at most 12 MB over vc, and each bundle within its limit (dmg and NSIS 40 MB, MSI 45 MB,
# deb 35 MB, AppImage 120 MB). Prints one line per file and fails when any is over.
#
#   scripts/desktop-budgets.sh <vc binary> <vc-desktop binary> <bundle>...
set -euo pipefail

readonly MB=1048576
readonly BINARY_OVER_VC_MB=12

die() {
  printf 'desktop-budgets: %s\n' "$1" >&2
  exit "${2:-1}"
}

# The limit of a bundle in MB, by its extension.
limit() {
  case $1 in
    *.dmg | *.exe) echo 40 ;;
    *.msi) echo 45 ;;
    *.deb) echo 35 ;;
    *.AppImage) echo 120 ;;
    *) echo '' ;;
  esac
}

size() {
  wc -c <"$1" | tr -d '[:space:]'
}

over=0
# Prints `name size limit` and notes a breach: $1 the name, $2 its bytes, $3 the limit in bytes.
check() {
  awk -v name="$1" -v bytes="$2" -v max="$3" -v mb="$MB" \
    'BEGIN { printf "%-44s %7.1f MB  (at most %.1f MB)\n", name, bytes / mb, max / mb }'
  if (($2 > $3)); then
    printf 'desktop-budgets: %s is over its budget\n' "$1" >&2
    over=1
  fi
}

[[ $# -ge 3 ]] || die 'usage: desktop-budgets.sh <vc binary> <vc-desktop binary> <bundle>...' 2
vc=$1 desktop=$2
shift 2
[[ -f $vc && -f $desktop ]] || die "no binary at $vc or $desktop" 2

check "$(basename "$desktop")" "$(size "$desktop")" $(($(size "$vc") + BINARY_OVER_VC_MB * MB))
for bundle in "$@"; do
  [[ $bundle == *.sha256 ]] && continue
  max=$(limit "$bundle")
  [[ -n $max ]] || die "no budget for $bundle" 2
  [[ -f $bundle ]] || die "no bundle at $bundle" 2
  check "$(basename "$bundle")" "$(size "$bundle")" $((max * MB))
done
exit "$over"

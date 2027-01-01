#!/usr/bin/env bash
# Writes the licence notices the Linux AppImage carries (D1885; docs/design/desktop.md): the AppImage
# bundles WebKitGTK and the GTK stack it needs, which are LGPL-2.1, so it ships their licence, the
# WebKitGTK package's copyright file and where to get the exact source. Reads them from the Debian or
# Ubuntu system that builds it, into crates/apps/desktop/notices/ (generated, not committed), which
# tauri.linux.conf.json puts under /usr/share/doc/vibranium/ in the AppImage.
#   scripts/desktop-linux-notices.sh
set -euo pipefail
cd "$(dirname "$0")/.."

die() {
  printf 'desktop-linux-notices: %s\n' "$1" >&2
  exit "${2:-1}"
}

readonly PACKAGE=libwebkit2gtk-4.1-0
readonly LICENCE=/usr/share/common-licenses/LGPL-2.1
[[ -f $LICENCE ]] || die "no $LICENCE: build the AppImage on Debian or Ubuntu"
version=$(dpkg-query -W -f='${Version}' "$PACKAGE" 2>/dev/null) || die "$PACKAGE is not installed"
source=$(dpkg-query -W -f='${source:Package}' "$PACKAGE")
copyright=$(find -L /usr/share/doc -path "*/$PACKAGE/copyright" -print -quit)
[[ -n $copyright ]] || copyright=$(find -L /usr/share/doc -path '*webkit2gtk*/copyright' -print -quit)
[[ -n $copyright ]] || die "no copyright file for $PACKAGE"
# shellcheck source=/dev/null
distro=$(. /etc/os-release && printf '%s' "$PRETTY_NAME")

out=crates/apps/desktop/notices
mkdir -p "$out"
cp "$LICENCE" "$out/LGPL-2.1"
cp "$copyright" "$out/webkitgtk-copyright"
cat >"$out/SOURCE.txt" <<NOTICE
This AppImage of Vibranium bundles WebKitGTK and the libraries it needs, taken unmodified from
$distro: the package $PACKAGE $version, built from the source package $source $version.
They are licensed under the GNU Lesser General Public License 2.1 (LGPL-2.1, in this folder) and
the licences in webkitgtk-copyright.

Their exact source: on $distro, run \`apt-get source $source=$version\`, or download it from
https://launchpad.net/ubuntu/+source/$source/$version (Ubuntu) or https://sources.debian.org/src/$source/$version/ (Debian).
Vibranium itself is Apache-2.0: https://github.com/v007m/vc-rs
NOTICE
printf 'desktop-linux-notices: %s\n' "$out"

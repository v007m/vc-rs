#!/bin/sh
# Prints the version a release tag names (`v1.2.0` or `vc-cli-v1.2.0-rc.1` gives `1.2.0` or
# `1.2.0-rc.1`), for the SDK packages build-sdk-packages.yml makes (D1133). Exits 2 when the tag
# names none, so a package is never built as 0.0.0.
set -eu

version=$(printf '%s\n' "${1:-}" | sed -n 's/^.*[^0-9]\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\(-[0-9A-Za-z.-]*\)\{0,1\}\)$/\1/p')
if [ -z "$version" ]; then
  version=$(printf '%s\n' "${1:-}" | sed -n 's/^\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\(-[0-9A-Za-z.-]*\)\{0,1\}\)$/\1/p')
fi
if [ -z "$version" ]; then
  echo "usage: sdk-version.sh <release tag ending in a semver version>" >&2
  exit 2
fi
printf '%s\n' "$version"

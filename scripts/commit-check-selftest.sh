#!/usr/bin/env bash
# Self-test of scripts/commit-check.sh (#135): applies each mailbox fixture with `git am` to a
# scratch clone of HEAD and runs this checkout's commit-check.sh there on the commits it adds. A fixture's
# first line says what must happen: `# expect: pass`, or `# expect: <GATE-ID> [text...]` for a
# rejection by that gate whose output holds the text. It reads tests/commit-check-fixtures/ and
# the GATE-COMMIT and GATE-REFACTOR fixtures of tests/gate-fixtures/. No cargo, so it is quick.
set -euo pipefail
cd "$(dirname "$0")/.."

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

# Runs fixture body $1 in a fresh clone; the clone's commit-check output goes to $2.
run_fixture() {
  local clone="$scratch/clone" base
  rm -rf "$clone"
  git clone --quiet --shared --no-checkout . "$clone"
  # Only scripts/ is checked out: the fixtures add their own files, so a full checkout is waste.
  git -C "$clone" sparse-checkout set --no-cone /scripts/
  git -C "$clone" checkout --quiet --detach "$(git rev-parse HEAD)"
  base=$(git -C "$clone" rev-parse HEAD)
  git -C "$clone" -c user.name=commit-check-selftest -c user.email=selftest@example.invalid \
    am --quiet "$1" >"$2" 2>&1 || return 99
  cp scripts/commit-check.sh "$clone/scripts/commit-check.sh"
  "$clone/scripts/commit-check.sh" "$base" >>"$2" 2>&1
}

# Whether the run that ended with status $1 and wrote log $2 is what `expect` (the rest) asks.
as_expected() {
  local status=$1 log=$2 token
  shift 2
  if [[ $1 == pass ]]; then return "$status"; fi
  [[ $status -ne 0 && $status -ne 99 ]] || return 1
  grep -qF "FAILED $1" "$log" || return 1
  for token in "${@:2}"; do grep -qF -- "$token" "$log" || return 1; done
}

failures=0
total=0
for patch in tests/commit-check-fixtures/*.patch tests/gate-fixtures/commit-*.patch; do
  read -r -a expect <<<"$(head -n 1 "$patch" | sed -n 's/^# expect: //p')"
  case "${expect[0]:-}" in
    pass | GATE-COMMIT | GATE-REFACTOR) ;;
    *) continue ;;
  esac
  total=$((total + 1))
  tail -n +2 "$patch" >"$scratch/body.patch"
  status=0
  run_fixture "$scratch/body.patch" "$scratch/log" || status=$?
  if as_expected "$status" "$scratch/log" "${expect[@]}"; then
    echo "ok   $(basename "$patch"): ${expect[0]}"
  else
    echo "FAIL $(basename "$patch"): expected ${expect[*]}; got:"
    sed 's/^/    /' "$scratch/log" | tail -n 15
    failures=$((failures + 1))
  fi
done

echo "$((total - failures))/$total commit-check fixtures as expected"
[[ $failures -eq 0 && $total -gt 0 ]]

#!/usr/bin/env bash
# Self-test of the packages scripts/mutants.sh mutates on a diff (#134): in a scratch clone of HEAD
# it commits a file into each kind of crate and checks that `mutants.sh plan` names every one of
# them, the vc-demo test argument the CLI's tests need, and nothing for a change outside crates/.
# It runs this checkout's mutants.sh and no cargo, so it is quick.
set -euo pipefail
cd "$(dirname "$0")/.."

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
clone="$scratch/clone"
git clone --quiet --shared --no-checkout . "$clone"
# Only scripts/ and the adapters' manifests (which mutants.sh lists) are checked out.
git -C "$clone" sparse-checkout set --no-cone /scripts/ '/crates/adapters/*/Cargo.toml'
git -C "$clone" checkout --quiet --detach "$(git rev-parse HEAD)"
cp scripts/mutants.sh "$clone/scripts/mutants.sh"

# Commits a file at each path given and prints what `mutants.sh plan` says against the commit before.
plan_after() {
  local path
  for path in "$@"; do
    mkdir -p "$clone/$(dirname "$path")"
    echo "// mutants self-test" >"$clone/$path"
    git -C "$clone" add --sparse "$path"
  done
  git -C "$clone" -c user.name=mutants-selftest -c user.email=selftest@example.invalid \
    commit --quiet -m "test: mutants self-test"
  "$clone/scripts/mutants.sh" plan HEAD~1
}

failures=0
expect() {
  if grep -qxF -- "$1" <<<"$2"; then
    echo "ok   $3: $1"
  else
    printf 'FAIL %s: no %s in:\n%s\n' "$3" "$1" "$2"
    failures=$((failures + 1))
  fi
}

planned=$(plan_after crates/engine/src/st.rs crates/apps/cli/src/st.rs crates/apps/tui/src/st.rs \
  crates/planner/src/st.rs crates/adapters/http/src/st.rs)
for package in vc-engine vc-cli vc-tui vc-planner vc-adapter-http; do
  expect "$package" "$planned" "a change in each crate"
done
expect "--cargo-test-arg=--package=vc-demo" "$planned" "a change in vc-cli"
expect "no changes in the mutation-tested crates; skipping" "$(plan_after docs/st.md)" "a change outside crates/"

[[ $failures -eq 0 ]] && echo "mutants.sh plans every crate it should"

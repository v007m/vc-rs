#!/usr/bin/env bash
# Self-test of the packages scripts/mutants.sh mutates on a diff (#134): in a scratch clone of HEAD
# it commits a file into each kind of crate and checks that `mutants.sh plan` names every one of
# them, the vc-demo test argument the CLI's tests need, and nothing for a change outside crates/.
# It also checks that `mutants.sh score` adds the shards' counts up before checking the floor (#211).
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

# score: 80/100 and 100/100 pass together (90 %) though the first shard alone is under the floor.
printf '80 100\n' >"$scratch/shard0"
printf '100 100\n' >"$scratch/shard1"
printf '10 100\n' >"$scratch/shard2"
printf 'none\n' >"$scratch/bad"
if out=$(scripts/mutants.sh score "$scratch/shard0" "$scratch/shard1"); then
  expect "mutation score: 180/200 caught (90 %), floor 85 %" "$out" "score over two shards"
else
  printf 'FAIL score over two shards: exited non-zero:\n%s\n' "$out"
  failures=$((failures + 1))
fi
if scripts/mutants.sh score "$scratch/shard0" "$scratch/shard2" >/dev/null; then
  echo "FAIL score under the floor: passed"
  failures=$((failures + 1))
else
  echo "ok   score under the floor: fails"
fi
if scripts/mutants.sh score "$scratch/bad" >/dev/null 2>&1; then
  echo "FAIL score of a file with no counts: passed"
  failures=$((failures + 1))
else
  echo "ok   score of a file with no counts: fails"
fi
if MUTANTS_COUNTS="$scratch/c" scripts/mutants.sh full 4/4 >/dev/null 2>&1; then
  echo "FAIL shard 4/4: accepted"
  failures=$((failures + 1))
else
  echo "ok   shard 4/4: refused"
fi

[[ $failures -eq 0 ]] && echo "mutants.sh plans every crate it should and scores its shards"

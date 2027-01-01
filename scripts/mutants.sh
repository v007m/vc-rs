#!/usr/bin/env bash
# Mutation testing with a score floor (D119): fails when fewer than 85 % of the viable mutants are
# caught. The full run covers the floor crates; the diff run also covers the engine, the CLI, the
# TUI, the server, the contracts and every adapter (#134). `plan` prints the arguments a diff run
# would give cargo-mutants and runs nothing. `full <k>/<n>` runs shard k (from 0) of n, round-robin,
# and writes "<caught> <viable>" to $MUTANTS_COUNTS instead of checking the floor; `score <file>...`
# adds those files up and checks the floor over every shard (#211).
# Usage: mutants.sh diff|plan <base-ref> | mutants.sh full [<k>/<n>] | mutants.sh score <file>...
set -euo pipefail
cd "$(dirname "$0")/.."

readonly MIN_PERCENT=85
readonly CRATES="executor planner template compiler"
# <folder under crates/>:<package> pairs that only the diff run covers; adapters are added below.
readonly DIFF_ONLY="engine:vc-engine apps/cli:vc-cli apps/tui:vc-tui apps/server:vc-server contracts:vc-contracts"
# Generated code is never mutated.
readonly EXCLUDES=(--exclude 'crates/contracts/src/gen/**')
mode=${1:-}
base=${2:-origin/master}
shard=""

# Checks the floor for <caught> <viable>.
check_floor() {
  local caught=$1 viable=$2 percent
  if [[ $viable -eq 0 ]]; then
    echo "no viable mutants"
    return 0
  fi
  percent=$((caught * 100 / viable))
  echo "mutation score: $caught/$viable caught ($percent %), floor $MIN_PERCENT %"
  [[ $percent -ge $MIN_PERCENT ]]
}

if [[ "$mode" == score ]]; then
  shift
  [[ $# -gt 0 ]] || { echo "usage: $0 score <file>..." >&2; exit 64; }
  total_caught=0
  total_viable=0
  for file in "$@"; do
    read -r caught viable <"$file" || { echo "mutants: $file holds no counts" >&2; exit 65; }
    [[ $caught =~ ^[0-9]+$ && $viable =~ ^[0-9]+$ ]] || { echo "mutants: $file holds no counts" >&2; exit 65; }
    total_caught=$((total_caught + caught))
    total_viable=$((total_viable + viable))
  done
  check_floor "$total_caught" "$total_viable"
  exit
fi

packages=()
diff_file=""
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

diff_crates() {
  local crate dir
  for crate in $CRATES; do echo "$crate:vc-$crate"; done
  for crate in $DIFF_ONLY; do echo "$crate"; done
  # Only folders that are crates; a stray folder would name a package cargo cannot find.
  for dir in crates/adapters/*/Cargo.toml; do
    [[ -f "$dir" ]] || continue
    dir=${dir%/Cargo.toml}
    echo "${dir#crates/}:vc-adapter-${dir##*/}"
  done
}

case "$mode" in
  full)
    shard=${2:-}
    if [[ -n $shard ]]; then
      [[ $shard =~ ^[0-9]+/[1-9][0-9]*$ && ${shard%/*} -lt ${shard#*/} ]] || { echo "mutants: a shard is <k>/<n> with k < n, not $shard" >&2; exit 64; }
      [[ -n ${MUTANTS_COUNTS:-} ]] || { echo "mutants: a shard needs MUTANTS_COUNTS" >&2; exit 64; }
    fi
    for crate in $CRATES; do packages+=(-p "vc-$crate"); done
    ;;
  diff | plan)
    merge_base=$(git merge-base "$base" HEAD)
    for pair in $(diff_crates); do
      if ! git diff --quiet "$merge_base" -- "crates/${pair%%:*}"; then packages+=(-p "${pair#*:}"); fi
    done
    diff_file="$out/changes.diff"
    git diff "$merge_base" >"$diff_file"
    ;;
  *)
    echo "usage: $0 diff|plan <base-ref> | full [<k>/<n>] | score <file>..." >&2
    exit 64
    ;;
esac

if [[ ${#packages[@]} -eq 0 ]]; then
  echo "no changes in the mutation-tested crates; skipping"
  exit 0
fi

args=("${packages[@]}" "${EXCLUDES[@]}" --output "$out" --test-tool nextest)
if [[ -n "$diff_file" ]]; then args+=(--in-diff "$diff_file"); fi
if [[ -n "$shard" ]]; then args+=(--shard "$shard" --sharding round-robin); fi
# The CLI's tests start the `vc-demo` binary from next to `vc`; testing vc-demo too builds it there.
if [[ " ${packages[*]} " == *" vc-cli "* ]]; then args+=(--cargo-test-arg=--package=vc-demo); fi
if [[ "$mode" == plan ]]; then
  printf '%s\n' "${args[@]}"
  exit 0
fi

status=0
cargo mutants "${args[@]}" || status=$?
# 0: all caught, 2: some missed, 3: some timed out; anything else is a setup failure.
if [[ $status -ne 0 && $status -ne 2 && $status -ne 3 ]]; then exit "$status"; fi

count() {
  local file="$out/mutants.out/$1"
  if [[ -s "$file" ]]; then grep -c . "$file"; else echo 0; fi
}
# A timed-out mutant was detected (the tests did not finish), so it counts as caught.
caught=$(($(count caught.txt) + $(count timeout.txt)))
viable=$((caught + $(count missed.txt)))
if [[ -n "$shard" ]]; then
  echo "$caught $viable" >"$MUTANTS_COUNTS"
  echo "shard $shard: $caught/$viable caught"
  exit 0
fi
check_floor "$caught" "$viable"

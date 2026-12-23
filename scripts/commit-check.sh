#!/usr/bin/env bash
# Commit gates (D116) for every non-merge commit in <base-ref>..HEAD (default origin/master):
#   GATE-COMMIT    the subject is not a conventional commit
#   GATE-REFACTOR  a refactor: commit changes a test file or a diff hunk that holds an assertion,
#                  unless it only moves them: every assertion, test marker and other line it
#                  changes there it removes and adds back unchanged, white space aside (#135)
set -euo pipefail
cd "$(dirname "$0")/.."

base=${1:-origin/master}
if [[ $base == *..* ]]; then
  printf 'commit-check: pass a base ref such as origin/master, not a range (%s)\n' "$base" >&2
  exit 2
fi
readonly SUBJECT_RE='^(feat|fix|refactor|test|docs|chore|perf|build|ci|style)(\([^()]+\))?!?: [^ ]'
readonly REFACTOR_RE='^refactor(\([^()]+\))?!?:'
readonly TEST_FILE_RE='_tests?\.rs$|(^|/)tests\.rs$|\.(test|spec)\.[cm]?[jt]sx?$|(^|/)e2e/|(^|/)snapshots/[^/]+\.snap$'
readonly TEST_DIR_RE='(^|/)tests/'
# The web UI's tests/ folder under src/ is source, not tests: it holds the Tests page's components.
readonly SOURCE_DIR_RE='^web/src/'
failed=0

report() {
  printf 'FAILED %s: %s\n' "$1" "$2" >&2
  failed=1
}

touches_assertions() {
  local files
  files=$(git show --format= --name-only "$1")
  if grep -Eq "$TEST_FILE_RE" <<<"$files"; then return 0; fi
  # One awk reads every name, so no early exit in a pipe can SIGPIPE a reader under pipefail.
  if awk -v dir="$TEST_DIR_RE" -v src="$SOURCE_DIR_RE" '$0 ~ dir && $0 !~ src { found = 1 } END { exit !found }' \
    <<<"$files"; then return 0; fi
  # A hunk counts when it changes a line and holds an assertion macro (assert!, assert_eq!,
  # debug_assert_ne!, assert_snapshot!, ...) anywhere, context included, so editing the expected
  # value on its own line of a multi-line assert_eq! is caught as well; a word such as
  # clientAssertion is not an assertion (#162).
  git show --format= --unified=3 "$1" -- '*.rs' | awk '
    /^@@/ { if (changed && asserts) found = 1; changed = 0; asserts = 0; next }
    /^(\+\+\+|---) / { next }
    /^[-+]/ { changed = 1 }
    /assert(_[a-z_]+)?!/ { asserts = 1 }
    END { if (changed && asserts) found = 1; exit !found }'
}

# Each assertion (assert!, assert_eq!, ..., expect(...), Python's assert) and test marker (#[test],
# it(, test() on either side of the commit's diff, one per line: "-" or "+" and then its text with
# all white space taken out, a multi-line one joined up to its closing parenthesis, with the chained
# matchers on the lines after it (`.toBe(1)`) joined on, read with $2 lines of context. Context
# lines count on both sides, so what the commit leaves as it is cancels out; a wide context keeps a
# statement whole. Every other changed line of a test file, or of a Rust hunk that holds an
# assertion, follows as "L<hunk>", a tab, and its side and text the same way; "H<hunk>" marks such a
# hunk. A blank line, a line of braces, `mod name {`, `mod name;` and `#[path = "..."]` check
# nothing and are left out (#135).
assertion_statements() {
  # The patterns go through the environment: awk -v would read their backslashes as escapes.
  git show --format= --unified="$2" "$1" |
    test_file=$TEST_FILE_RE test_dir=$TEST_DIR_RE source_dir=$SOURCE_DIR_RE awk '
    function balance(s,   a, b) { a = s; b = s; return gsub(/[(]/, "", a) - gsub(/[)]/, "", b) }
    function squeeze(s) { gsub(/[ \t]/, "", s); return s }
    function emit(side) { if (held[side] != "") print side held[side]; held[side] = "" }
    function flush(side) { if (open[side]) held[side] = buf[side]; open[side] = 0; buf[side] = ""; depth[side] = 0 }
    function grow(side, t) { buf[side] = buf[side] t; depth[side] += balance(t); if (depth[side] <= 0) flush(side) }
    function other(side, t, changed) {
      if (changed && t !~ /^([{}]*|mod[A-Za-z0-9_]+[{;]|#\[path="[^"]*"\])$/) print "L" hunk "\t" side t
    }
    function feed(side, text, changed,   at, t) {
      t = squeeze(text)
      if (open[side]) { grow(side, t); return }
      if (held[side] != "" && t ~ /^[.][A-Za-z_$]/) {
        buf[side] = held[side]; held[side] = ""; open[side] = 1; grow(side, t); return
      }
      emit(side)
      at = match(text, re)
      if (at == 0) { other(side, t, changed); return }
      other(side, squeeze(substr(text, 1, at - 1)), changed)
      holds[hunk] = 1; open[side] = 1
      grow(side, squeeze(substr(text, at)))
    }
    function boundary() {
      flush("-"); flush("+"); emit("-"); emit("+")
      if (testfile || (rust && holds[hunk])) print "H" hunk
      hunk++
    }
    BEGIN {
      re = "assert(_[a-z_]+)?!|(^|[^A-Za-z_.[])expect[(]|#\\[([a-z_]+::)?test|^[ \t]*(it|test)(\\.[a-z]+)?[(]|^[ \t]*assert[ \t(]"
    }
    /^diff --git / {
      boundary(); path = $NF; sub(/^b\//, "", path); rust = path ~ /\.rs$/
      testfile = path ~ ENVIRON["test_file"] || (path ~ ENVIRON["test_dir"] && path !~ ENVIRON["source_dir"]); next
    }
    /^@@/ { boundary(); next }
    /^(\+\+\+|---) / { next }
    /^ / { t = substr($0, 2); feed("-", t, 0); feed("+", t, 0); next }
    /^-/ { feed("-", substr($0, 2), 1); next }
    /^\+/ { feed("+", substr($0, 2), 1); next }
    END { boundary() }'
}

# Whether the lines $1 holds on the "-" side are those on the "+" side, in any order.
same_sides() {
  local removed added
  removed=$(awk '/^-/ { print substr($0, 2) }' <<<"$1" | LC_ALL=C sort)
  added=$(awk '/^\+/ { print substr($0, 2) }' <<<"$1" | LC_ALL=C sort)
  [[ "$removed" == "$added" ]]
}

# Whether the commit only moves its assertions and tests: what it removes and what it adds are the
# same statements, in any order and place, and so is every other line it changes in a test file or
# in a Rust hunk that holds an assertion within 3 lines (as touches_assertions reads hunks), so no
# setup, input or unseen assertion changes either. awk, not grep, so no side left empty fails.
moves_assertions_only() {
  local statements others
  statements=$(assertion_statements "$1" 200 | awk '/^[-+]/')
  same_sides "$statements" || return 1
  others=$(assertion_statements "$1" 3 | awk -F '\t' '
    /^H/ { counted[substr($1, 2)] = 1; next }
    /^L/ { hunk[++n] = substr($1, 2); text[n] = $2 }
    END { for (i = 1; i <= n; i++) if (hunk[i] in counted) print text[i] }')
  same_sides "$others"
}

# A plain assignment, so a bad base fails under set -e instead of looping over nothing.
shas=$(git rev-list --no-merges --reverse "$base..HEAD")
for sha in $shas; do
  subject=$(git log -1 --format=%s "$sha")
  short=$(git rev-parse --short "$sha")
  if ! [[ $subject =~ $SUBJECT_RE ]]; then
    report GATE-COMMIT "$short \"$subject\" is not a conventional commit (type(scope)!: subject)"
  fi
  if [[ $subject =~ $REFACTOR_RE ]] && touches_assertions "$sha" && ! moves_assertions_only "$sha"; then
    report GATE-REFACTOR "$short \"$subject\" changes test assertions; move that change to a test: or feat: commit"
  fi
done

if [[ $failed -ne 0 ]]; then exit 1; fi
echo "commit checks passed for $base..HEAD"

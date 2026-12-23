#!/usr/bin/env bash
# Succeeds when a commit differs from a commit of main only in the version of seizurecheck's own
# packages and in CHANGELOG.md, and a run already passed the tree of that commit of main on every
# platform. A release then needs no part of its own. Fails in every other case, and then every part
# runs. See docs/adr/0471-a-release-that-changes-only-the-version-runs-no-part.md
#
# Usage: ci/version-only.sh <commit of main> <commit of the release>
# Needs both commits in the clone, GITHUB_REPOSITORY and a gh that is signed in.
set -euo pipefail
shopt -s inherit_errexit

base="$(git rev-parse --verify --quiet "$1^{commit}")" || {
  echo "Commit $1 is not here, so every part runs." >&2
  exit 1
}
head="$(git rev-parse --verify --quiet "$2^{commit}")" || {
  echo "Commit $2 is not here, so every part runs." >&2
  exit 1
}
manifest=.release-please-manifest.json

version_at() {
  git show "$1:$manifest" | jq -er '."." | select(test("\\A[0-9]+\\.[0-9]+\\.[0-9]+\\z"))'
}
old="$(version_at "$base")"
new="$(version_at "$head")"
if [ "$old" = "$new" ]; then
  echo "The version stays $old, so every part runs." >&2
  exit 1
fi

# Prints each line that differs from what a release makes of it: the versions of seizurecheck's own
# packages change, and every other line stays. release-please changes the lines of a Cargo.toml that
# hold its marker, and in a lockfile the packages without a `source`, which are the ones of this
# repository. A version that stayed behind is printed too, because such a workspace does not build.
other_changes() {
  awk -v file="$1" -v old="$old" -v new="$new" '
    # The line with the new version in place of the old one, or nothing when it holds no old one.
    function released(line,   at) {
      at = index(line, "\"" old "\"")
      if (at > 0) return substr(line, 1, at) new substr(line, at + 1 + length(old))
      at = index(line, "\"=" old "\"")
      if (at > 0) return substr(line, 1, at + 1) new substr(line, at + 2 + length(old))
      return ""
    }
    FNR == NR { before[FNR] = $0; lines = FNR; next }
    { after[FNR] = $0; count = FNR }
    END {
      if (lines != count) { print file ": " lines " lines before and " count " after"; exit }
      for (i = 1; i <= lines; i++) {
        own = file ~ /Cargo\.toml$/ && before[i] ~ /# x-release-please-version$/ \
          || file ~ /Cargo\.lock$/ && before[i] == "version = \"" old "\"" && after[i + 1] !~ /^source = / \
          || file ~ /manifest\.json$/ && index(before[i], "\"" old "\"")
        if (after[i] != (own ? released(before[i]) : before[i])) print file ":" i ": " after[i]
      }
    }' <(git show "$base:$1") <(git show "$head:$1")
}

changes="$(git diff --raw --no-renames --no-abbrev "$base" "$head")"
while IFS=$'\t' read -r kind file; do
  read -r mode_before mode_after _ _ status <<<"${kind#:}"
  if [ "$status" != M ] || [ "$mode_before" != "$mode_after" ]; then
    echo "$file is new, gone or has another mode, so every part runs." >&2
    exit 1
  fi
  case "$file" in
    CHANGELOG.md) continue ;;
    "$manifest" | Cargo.toml | */Cargo.toml | Cargo.lock | */Cargo.lock) ;;
    *)
      echo "$file changed, so every part runs." >&2
      exit 1
      ;;
  esac
done <<<"$changes"

# Every manifest and lockfile, also one that the release left as it was.
other="$(git ls-tree -r --name-only "$head" | grep -E '(^|/)Cargo\.(toml|lock)$' |
  while IFS= read -r file; do other_changes "$file"; done
other_changes "$manifest")"
if [ -n "$other" ]; then
  printf 'Every part runs, because of these lines:\n%s\n' "$other" >&2
  exit 1
fi

# The same commit twice: only the search for a run that passed its tree is wanted here.
if ! run="$("$(dirname "${BASH_SOURCE[0]}")/passed-run.sh" "$base" "$base")"; then
  echo "No run passed the tree of $base on every platform, so every part runs." >&2
  exit 1
fi
echo "Only the version changed, from $old to $new, on the tree that run $run passed."

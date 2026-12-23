#!/usr/bin/env bash
# Succeeds when every file changed between two commits is Markdown, so that the CI run needs its
# Linux parts only. Fails in every other case, and then every platform runs. See
# docs/adr/0462-a-change-of-markdown-alone-is-checked-on-linux-only.md
#
# Usage: ci/docs-only.sh <base commit> <head commit>
# Needs GITHUB_REPOSITORY and a gh that is signed in.

set -euo pipefail

base="$1"
head="$2"

# A renamed file counts under both names: a source file renamed to `.md` is a change of code.
files="$(gh api "repos/$GITHUB_REPOSITORY/compare/$base...$head" \
  --jq '.files[] | [.filename, .previous_filename // empty] | @json')"

# GitHub lists at most 300 files of a comparison and does not say when it left some out.
count="$(jq -s length <<<"$files")"
if [ "$count" -eq 0 ] || [ "$count" -ge 300 ]; then
  echo "GitHub lists $count changed files, so every platform runs." >&2
  exit 1
fi

other="$(jq -r '.[] | select(endswith(".md") | not)' <<<"$files")"
if [ -n "$other" ]; then
  printf 'Every platform runs, because these changed files are not Markdown:\n%s\n' "$other" >&2
  exit 1
fi

echo "All $count changed files are Markdown, so only the Linux parts run."

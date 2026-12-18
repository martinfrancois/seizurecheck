#!/usr/bin/env bash
# Finds a run of ci.yml that already passed the checks of every platform on the tree a push to
# main brings, so that the push needs no run of its own. Prints the number of that run and exits
# 0. Otherwise it says on standard error why there is none, or which call failed, and exits with
# another status; ci.yml then runs every check.
#
#   ci/passed-run.sh <pushed commit> <commit main pointed to before the push>
#
# Each `Check on <os>` job that passed records the tree it checked in an artifact named
# `passed-<os>-<tree>`. A run counts when it holds that artifact for all three platforms, its
# head commit has the tree of the push, and its three `Check on <os>` jobs passed in their latest
# attempt. A push that changes a file the key of the dependency cache reads gets a run of its own,
# so that main saves the cache the pull requests restore. See
# docs/adr/0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: ci/passed-run.sh <pushed commit> <commit before the push>" >&2
  exit 64
fi
pushed=$1
before=$2
repository=${GITHUB_REPOSITORY:?the repository, such as martinfrancois/seizurecheck}
platforms=(ubuntu-24.04 macos-15 windows-2025)

tree_of() {
  gh api "repos/$repository/git/commits/$1" --jq .tree.sha
}

# The files the key of the dependency cache depends on, with ci.yml, which sets the cache step,
# its environment and the toolchain step. See
# docs/adr/0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md
cache_key_inputs='^((.*/)?(Cargo\.lock|Cargo\.toml|rust-toolchain(\.toml)?|\.cargo/config(\.toml)?)|crates/seizurecheck-decode/ffmpeg-pin\.toml|xtask/src/ffmpeg\.rs|xtask/src/main\.rs|\.github/workflows/ci\.yml)$'

# In a variable first, so that a failing call fails the script instead of finding no file. A
# renamed file counts under its old name too.
compared="$(gh api "repos/$repository/compare/$before...$pushed" \
  --jq '"\(.files | length)", (.files[] | .filename, (.previous_filename // empty))')"
count="$(head -n 1 <<<"$compared")"
# The comparison lists at most 300 files; with more, some may be missing.
if [ "$count" -ge 300 ]; then
  echo "The push changes $count files or more, so it runs every check." >&2
  exit 1
fi
if changed="$(tail -n +2 <<<"$compared" | grep -E "$cache_key_inputs")"; then
  echo "The push changes what the dependency cache depends on, so it runs every check:" >&2
  echo "$changed" >&2
  exit 1
fi

tree="$(tree_of "$pushed")"
echo "The push brings tree $tree." >&2

# The runs that recorded the tree for each platform, one list per platform.
candidates=
for os in "${platforms[@]}"; do
  runs="$(gh api "repos/$repository/actions/artifacts?name=passed-$os-$tree&per_page=100" \
    --jq '.artifacts[] | select(.expired | not) | .workflow_run.id' | sort -u)"
  if [ -z "$candidates" ]; then
    candidates=$runs
  else
    candidates="$(comm -12 <(echo "$candidates") <(echo "$runs"))"
  fi
  if [ -z "$candidates" ]; then
    echo "No run recorded a pass of this tree on $os." >&2
    exit 1
  fi
done

mapfile -t ordered < <(sort -rn <<<"$candidates")
for run in "${ordered[@]}"; do
  info="$(gh api "repos/$repository/actions/runs/$run" --jq '"\(.path) \(.head_sha)"')"
  path=${info% *}
  head=${info##* }
  if [ "$path" != .github/workflows/ci.yml ]; then
    echo "Run $run is of $path, not of ci.yml." >&2
    continue
  fi
  # The artifact names the tree that the run's own workflow found. The head commit must have it
  # too, so that a run of another tree cannot vouch for this one.
  # In a variable first, so that a failing call fails the script instead of passing over the run.
  head_tree="$(tree_of "$head")"
  if [ "$head_tree" != "$tree" ]; then
    echo "Run $run has head $head, whose tree differs." >&2
    continue
  fi
  jobs="$(gh api --paginate "repos/$repository/actions/runs/$run/jobs?filter=latest&per_page=100" \
    --jq '.jobs[] | "\(.name)\t\(.conclusion)"')"
  passed=true
  for os in "${platforms[@]}"; do
    conclusion="$(awk -F '\t' -v name="Check on $os" '$1 == name { print $2 }' <<<"$jobs")"
    if [ "$conclusion" != success ]; then
      echo "Run $run: Check on $os is ${conclusion:-missing}." >&2
      passed=false
    fi
  done
  if [ "$passed" = true ]; then
    echo "Run $run passed every platform on this tree." >&2
    echo "$run"
    exit 0
  fi
done
echo "No run passed every platform on this tree." >&2
exit 1

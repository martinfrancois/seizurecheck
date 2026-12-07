#!/usr/bin/env bash
# Builds one reviewed state for the verify test in a new worktree, the way verify expects it:
# the pull request's OpenSpec change active under openspec/changes/<name>/ and the main specs it
# touched back at the base, folded into the tip commit so the history looks like a change about to
# be archived.
#
# usage: prepare_state.sh <repository> <worktree> <commit> <base> [<patch> <message-commit>]
#   <commit>  the reviewed commit; with a patch, the base the reviewed diff applies to
#   <patch>   a reviewed diff rebuilt from a review log, committed with the subject and author of
#             <message-commit>
set -euo pipefail
repo=$1 worktree=$(realpath -m "$2") commit=$3 base=$4 patch=${5:+$(realpath "$5")} message_commit=${6:-}
git -C "$repo" worktree add --quiet --detach "$worktree" "$commit"
cd "$worktree"
if [ -n "$patch" ]; then
  git apply --index "$patch"
  GIT_AUTHOR_NAME="$(git log -1 --format=%an "$message_commit")" \
    GIT_AUTHOR_EMAIL="$(git log -1 --format=%ae "$message_commit")" \
    git commit --quiet --message "$(git log -1 --format=%s "$message_commit")"
fi
archived=$(git diff --name-only --diff-filter=A "$base" HEAD -- openspec/changes/archive |
  sed -n 's|^openspec/changes/archive/\([^/]*\)/.*|\1|p' | sort -u)
[ -n "$archived" ] || { echo "no archived change between $base and HEAD" >&2; exit 1; }
for folder in $archived; do
  git mv "openspec/changes/archive/$folder" "openspec/changes/${folder#????-??-??-}"
done
for path in $(git diff --name-only "$base" HEAD -- openspec/specs); do
  if git cat-file -e "$base:$path" 2>/dev/null; then
    git show "$base:$path" > "$path"
  else
    git rm --quiet "$path"
  fi
done
git add --all
if [ "$(git write-tree)" = "$(git rev-parse 'HEAD~1^{tree}')" ]; then
  git reset --quiet --soft HEAD~1
else
  GIT_COMMITTER_NAME="$(git log -1 --format=%cn)" GIT_COMMITTER_EMAIL="$(git log -1 --format=%ce)" \
    GIT_COMMITTER_DATE="$(git log -1 --format=%cI)" git commit --quiet --amend --reuse-message=HEAD
fi
for folder in $archived; do
  echo "${folder#????-??-??-}"
done

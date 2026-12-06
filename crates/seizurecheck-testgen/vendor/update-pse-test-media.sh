#!/usr/bin/env bash
# Replaces vendor/pse-test-media with the files of Trace's test media repository that the
# definitions use, taken from one commit of a local clone:
#
#   crates/seizurecheck-testgen/vendor/update-pse-test-media.sh <clone> <commit>
#
# It copies the licence, the generator settings, every definition and list under video_creation,
# and the masks and patterns the definitions name. Afterwards update the commit in
# vendor/README.md and follow the steps there. Why the media are vendored:
# docs/adr/0040-vendor-the-trace-center-test-definitions.md
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <clone of traceRERC/pse-test-media> <commit>" >&2
  exit 64
fi
clone=$1
commit=$2

vendor="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
target="$vendor/pse-test-media"
repository="$(git -C "$vendor" rev-parse --show-toplevel)"

# Tracked files only, so nothing outside the vendored copy can be removed.
git -C "$repository" rm -r --quiet --ignore-unmatch -- "$target"
mkdir -p "$target"

definitions=$(git -C "$clone" ls-tree -r --name-only "$commit" -- video_creation |
  grep -E '^video_creation/[^/]+/[^/]+\.(json|csv)$')
# shellcheck disable=SC2086 # one path per word; Trace's paths hold no spaces
git -C "$clone" archive "$commit" LICENSE video_config.json $definitions |
  tar -x -C "$target"

# Definitions name their layers relative to video_creation/<set>/, as ../../<path>. sed -E,
# because only extended expressions have an alternation that GNU and BSD sed both read.
layers=$(sed -E -n 's#.*"(spatial|temporal_color)": *"\.\./\.\./([^"]*)".*#\2#p' \
  "$target"/video_creation/*/*.json | sort -u)
if [ -z "$layers" ]; then
  echo "no layer files found in the definitions; has the format changed?" >&2
  exit 1
fi
# shellcheck disable=SC2086 # as above
git -C "$clone" archive "$commit" $layers | tar -x -C "$target"

echo "vendored $(find "$target" -type f | wc -l) files from $commit into $target"

#!/usr/bin/env bash
# ci/check-parts.sh <platform> <run>
# Check the latest attempt of each part. Rerunning just the summary leaves the
# successful parts in earlier attempts of the same run.
set -euo pipefail

os=${1:?expected a platform}
run=${2:?expected a run number}
endpoint="repos/$GITHUB_REPOSITORY/actions/runs/$run/jobs?filter=latest"

# A failed or empty list must never pass. Part 0 runs the workspace checks.
parts="$(ci/check.sh parts "$os")"
if ! grep -qx 0 <<<"$parts"; then
  echo "ci/check.sh parts printed no part 0: $parts" >&2
  exit 1
fi

# GitHub can return a 504 or omit a completed part or its conclusion (#661).
# Read a fresh list each time. A failed call can already have printed a page.
reads=7
for ((i = 1; i <= reads; i++)); do
  if jobs="$(gh api --paginate "$endpoint" --jq '.jobs[] | "\(.name)\t\(.conclusion)"')"; then
    pending=false
    for part in $parts; do
      name="Part $part on $os"
      conclusion="$(awk -F '\t' -v name="$name" '$1 == name { print $2 }' <<<"$jobs")"
      echo "$name: ${conclusion:-no job}"
      case "$conclusion" in
        success) ;;
        '' | null) pending=true ;;
        *) exit 1 ;;
      esac
    done
    if [ "$pending" = false ]; then
      exit 0
    fi
  fi
  if [ "$i" -lt "$reads" ]; then
    echo "Run $run on $os has incomplete results. Reading again in 10 seconds." >&2
    sleep 10
  fi
done
echo "Could not verify all parts of run $run on $os after $reads reads." >&2
exit 1

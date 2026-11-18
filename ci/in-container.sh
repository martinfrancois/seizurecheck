#!/usr/bin/env bash
# Runs the command ci/run was given, inside the CI container. When a single
# command fails and the FFmpeg libraries were never fetched into this
# checkout's build volume, it says how to fetch them. The error a build gives
# then comes from the build script of the ffmpeg-sys-next crate, a missing
# libavutil header, and names no fix. The full check fetches them itself, so
# it gets no hint.
set -uo pipefail

# Match the CI flags so focused builds can reuse its artifacts.
# Why: docs/adr/0241-focused-container-checks-use-the-ci-warning-flags.md.
export RUSTFLAGS="${RUSTFLAGS--D warnings}"

status=0
"$@" || status=$?

header="${FFMPEG_DIR:-}/include/libavutil/avutil.h"
if [ "$status" -ne 0 ] && [ "$1" != ci/check.sh ] && [ -n "${FFMPEG_DIR:-}" ] &&
  [ ! -f "$header" ]; then
  {
    echo
    echo "ci/run: the FFmpeg libraries are not in this checkout's build volume yet."
    echo "A build that links them fails with a missing header, such as libavutil/avutil.h."
    echo "Fetch them once with: ci/run cargo xtask fetch-ffmpeg"
  } >&2
fi

exit "$status"

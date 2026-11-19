#!/usr/bin/env bash
# Runs the command ci/run was given, inside the CI container. When a single
# command fails and the FFmpeg header is absent, offer conditional fetch
# advice. The missing header alone does not explain the command's failure.
# The full check fetches the libraries itself, so it gets no hint.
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
    echo "ci/run: no FFmpeg header file was found at \"$header\"."
    echo "If the command failed because an FFmpeg header is missing, fetch the libraries with:"
    echo "  ci/run cargo xtask fetch-ffmpeg"
  } >&2
fi

exit "$status"

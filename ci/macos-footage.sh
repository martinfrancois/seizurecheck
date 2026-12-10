#!/usr/bin/env bash
# xtask real-footage passes the clip path last. These are the two pinned files that completed
# the macOS ARM64 comparison with this budget on the 0.1.0 candidate (ADR 0380).
set -eu
clip=${!#}
case ${clip##*/} in
  big-buck-bunny-forest-2160p60.mp4 | cosmos-laundromat-4k-10bit.mp4)
    set -- --memory-mb 9000 "$@"
    ;;
esac
exec "${CARGO_TARGET_DIR:-target}/release/seizurecheck" "$@"

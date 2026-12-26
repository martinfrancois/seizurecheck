#!/bin/bash
# Builds 0.7.0 and this branch with the pinned container into zz/.
set -euo pipefail
mkdir -p v070src
git archive 8a4dae20 | tar -x -C v070src
ci/run bash -c '
  set -e
  cargo xtask fetch-ffmpeg >/dev/null
  cargo build --release --locked -p seizurecheck-cli
  cp "$CARGO_TARGET_DIR/release/seizurecheck" zz/repaired
  cd v070src
  export CARGO_TARGET_DIR="$CARGO_TARGET_DIR/v070"
  cargo build --release --locked -p seizurecheck-cli
  cp "$CARGO_TARGET_DIR/release/seizurecheck" ../zz/v070'
cmp -s zz/repaired zz/v070 && { echo "both programs are the same"; exit 1; }
zz/v070 --version; zz/repaired --version

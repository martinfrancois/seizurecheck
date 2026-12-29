#!/usr/bin/env bash
# Builds the decoder's fuzz target for ClusterFuzzLite, which runs this script in the image of the
# Dockerfile beside it.
set -euo pipefail

cd "$SRC/seizurecheck"

# The image sets its own nightly here. Without the variable, rustup takes rust-toolchain.toml.
unset RUSTUP_TOOLCHAIN

# The flags are for the fuzz target, not for the tools that build it.
env -u RUSTFLAGS cargo xtask fetch-ffmpeg

# RUSTC_BOOTSTRAP lets the stable compiler take the unstable flag that turns the sanitizer on.
# Without it the target needs a nightly toolchain beside the pinned one. See
# docs/adr/0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md
RUSTC_BOOTSTRAP=1 cargo fuzz build --sanitizer "$SANITIZER" \
  --fuzz-dir crates/seizurecheck-decode/fuzz decode

cp crates/seizurecheck-decode/fuzz/target/x86_64-unknown-linux-gnu/release/decode "$OUT/"

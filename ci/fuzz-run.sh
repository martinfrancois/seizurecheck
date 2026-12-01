#!/usr/bin/env bash
# Run the public decoder target with either release or instrumented native libraries.
# Usage: ci/fuzz-run.sh rust|native FFMPEG_PREFIX NEW_RUN_DIRECTORY [SECONDS]
set -euo pipefail
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mode=${1:?cannot read fuzz mode: choose rust or native}
prefix=$(realpath "${2:?cannot read FFmpeg prefix: supply a library directory}")
run=$(realpath -m "${3:?cannot read run directory: supply a new output directory}")
seconds=${4:-7200}
[[ "$mode" == rust || "$mode" == native ]] || { printf 'cannot select fuzz mode "%s": choose rust or native\n' "$mode" >&2; exit 1; }
[[ "$seconds" =~ ^[1-9][0-9]*$ ]] || { printf 'cannot set duration "%s": use a positive number of seconds\n' "$seconds" >&2; exit 1; }
[[ ! -e "$run" ]] || { printf 'cannot create run directory "%s": choose a new directory\n' "$run" >&2; exit 1; }
[[ -f "$prefix/include/libavutil/avutil.h" ]] || { printf 'cannot read FFmpeg headers "%s": supply a built prefix\n' "$prefix" >&2; exit 1; }
if [[ "$mode" == native ]]; then
    [[ -f "$prefix/FUZZ-BUILD-INFO" ]] || { printf 'cannot read build identity "%s": build an instrumented prefix\n' "$prefix" >&2; exit 1; }
    "$repo/ci/fuzz-check-instrumentation.sh" "$prefix"
fi
[[ -z "${RUSTC_BOOTSTRAP:-}" ]] || { echo 'cannot select compiler: unset RUSTC_BOOTSTRAP and use the pinned nightly' >&2; exit 1; }
nightly=$(sed -n 's/^ARG FUZZ_NIGHTLY=//p' "$repo/ci/Containerfile")
triple=$(rustc +"$nightly" -vV | sed -n 's/^host: //p')
mkdir -p "$run/corpus" "$run/artifacts" "$run/tmp"
export FFMPEG_DIR="$prefix" CARGO_TARGET_DIR="$run/target" TMPDIR="$run/tmp"
export RUSTFLAGS='-D warnings' CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
# Use an external cgroup or fuzz-monitor.py to bound aggregate memory separately.
# ASan reserves virtual address space, so a small ulimit -v is unsuitable.
cd "$repo/crates/psecheck-decode/fuzz"
{
    git -C "$repo" rev-parse HEAD 2>/dev/null || printf 'git revision unavailable in container\n'
    # A worktree's Git directory need not be mounted. Record actual source inputs too.
    (cd "$repo" && {
        sha256sum Cargo.toml Cargo.lock rust-toolchain.toml ci/Containerfile \
            ci/fuzz-*.sh ci/fuzz-native.env ci/fuzz-monitor.py ci/fuzz-requirements.txt
        find crates -type d -name target -prune -o -type f \
            \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock -o -name ffmpeg-pin.toml \) \
            -print0 | sort -z | xargs -0 sha256sum
    })
    rustc +"$nightly" -Vv
    printf 'mode=%s seconds=%s prefix=%s\n' "$mode" "$seconds" "$prefix"
    sha256sum "$prefix"/lib/libav{codec,format,util}.a
    if [[ "$mode" == native ]]; then
        cat "$prefix/FUZZ-BUILD-INFO"
    fi
} > "$run/identity.txt"
cargo +"$nightly" fuzz build -s address --target "$triple" decode
set +e
cargo +"$nightly" fuzz run -s address --target "$triple" \
    decode "$run/corpus" ../tests/fixtures/media -- \
    -max_total_time="$seconds" -timeout=30 -rss_limit_mb=3072 \
    -fork=1 -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1 \
    -artifact_prefix="$run/artifacts/" -print_final_stats=1 2>&1 | tee "$run/run.log"
status=${PIPESTATUS[0]}
set -e
# Continue the bounded search after a finding, but never turn findings into a pass.
if [[ -n $(find "$run/artifacts" -type f -print -quit) ]]; then
    status=1
fi
printf '%s\n' "$status" > "$run/exit-status"
exit "$status"

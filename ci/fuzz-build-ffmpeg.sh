#!/usr/bin/env bash
# Build separate instrumented native libraries. See ADR 0322.
# Usage: ci/fuzz-build-ffmpeg.sh HELPER_CHECKOUT SOURCE_ARCHIVES EMPTY_OUTPUT
set -euo pipefail
fuzz_repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
FUZZ_HELPER_REVISION=$(sed -n 's/^FUZZ_HELPER_REVISION=//p' "$fuzz_repo/ci/fuzz-native.env")
helper=$(realpath "${1:?helper checkout required}")
sources=$(realpath "${2:?verified source archive directory required}")
output=$(realpath -m "${3:?new output directory required}")
[[ ! -e "$output" ]] || { echo 'output directory already exists' >&2; exit 1; }
[[ $(git -C "$helper" rev-parse HEAD) == "$FUZZ_HELPER_REVISION" ]] || {
    echo 'helper revision does not match ci/fuzz-native.env' >&2; exit 1;
}
git -C "$helper" diff --quiet HEAD --
# Reuse the helper's source and patch verification, without running its release build.
# shellcheck disable=SC1091
. "$helper/scripts/lib.sh"
verify_sources "$sources"
if [[ -n "${FFMPEG_PATCH_SHA256:-}" ]]; then
    verify_patch_directory "$helper/patches/ffmpeg-$FFMPEG_VERSION"
fi
jobs=${CARGO_BUILD_JOBS:-2}
[[ "$jobs" =~ ^[1-4]$ ]] || { echo 'use 1 through 4 compiler jobs' >&2; exit 1; }
mkdir -p "$output/src" "$output/prefix"
export PATH="/opt/psecheck/fuzz-tools/bin:$PATH"
export CC=clang AR=ar
flags='-O1 -g -fno-omit-frame-pointer -fsanitize=address -fsanitize-coverage=inline-8bit-counters,pc-table,trace-cmp'
export CFLAGS="$flags -fPIC" LDFLAGS='-fsanitize=address'
prefix=$output/prefix
for archive in "$ZLIB_ARCHIVE" "$DAV1D_ARCHIVE" "$FFMPEG_ARCHIVE"; do
    tar -xf "$sources/$archive" -C "$output/src"
done
if [[ -n "${FFMPEG_PATCH_SHA256:-}" ]]; then
    mkdir "$output/patches"
    tar -xf "$sources/$FFMPEG_PATCH_ARCHIVE" -C "$output/patches"
    "$helper/scripts/apply-patches.sh" "$output/src/ffmpeg-$FFMPEG_VERSION" "$output/patches"
fi
(
    cd "$output/src/zlib-$ZLIB_VERSION"
    ./configure --static --prefix="$prefix"
    make -j"$jobs"
    make install
)
meson setup "$output/dav1d-build" "$output/src/dav1d-$DAV1D_VERSION" \
    --prefix "$prefix" --libdir lib --default-library static --buildtype debugoptimized \
    -Db_staticpic=true -Denable_tools=false -Denable_tests=false -Denable_examples=false
ninja -C "$output/dav1d-build" -j"$jobs" install
(
    cd "$output/src/ffmpeg-$FFMPEG_VERSION"
    export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
    ./configure --prefix="$prefix" --cc=clang \
        --disable-autodetect --disable-iconv --disable-programs --disable-doc \
        --enable-debug --enable-static --disable-shared --enable-pic \
        --disable-avdevice --disable-swresample --disable-swscale --disable-network \
        --disable-devices --disable-encoders --disable-muxers --disable-hwaccels \
        --disable-protocols --enable-protocol=file,pipe \
        --disable-filters --enable-filter=bwdif,format,yadif \
        --enable-zlib --enable-libdav1d --pkg-config-flags=--static --enable-pthreads \
        --extra-cflags="$flags" --extra-ldflags=-fsanitize=address
    make -j"$jobs"
    make install
)
# Match the release library layout without linking a second copy of either dependency.
ar -M <<MERGE
open $prefix/lib/libavcodec.a
addlib $prefix/lib/libdav1d.a
addlib $prefix/lib/libz.a
save
end
MERGE
"$fuzz_repo/ci/fuzz-check-instrumentation.sh" "$prefix"
{
    printf 'helper revision: %s\n' "$FUZZ_HELPER_REVISION"
    printf 'CFLAGS: %s\n' "$flags"
    clang --version
    if [[ -n "${FFMPEG_PATCH_SHA256:-}" ]]; then
        cat "$output/patches/series"
    else
        printf 'source patches: none\n'
    fi
    sha256sum "$prefix"/lib/libav{codec,format,util,filter}.a
} > "$prefix/FUZZ-BUILD-INFO"
printf 'Instrumented libraries: %s\n' "$prefix"

#!/usr/bin/env bash
# Regenerates the clips of `seizurecheck --self-test` next to this script.
#
#   crates/seizurecheck-cli/self-test/generate.sh
#
# It needs podman or docker and nothing else. Step 1 runs examples/self_test_sources.rs in the CI
# container, which renders the clips as animated PNG files. Step 2 encodes them with a full FFmpeg
# in a second container, because the FFmpeg seizurecheck links has no encoder.
#
# The clips are listed here and in src/self_test/clips.rs. The tests in src/self_test/tests.rs
# compare the files beside this script with that list, and every frame of every clip with the
# rendered original, so a change of encoder that changes a picture is found without running this
# script.
set -euo pipefail

directory="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd "$directory/../../.." && pwd -P)"

# The same image and FFmpeg as crates/seizurecheck-decode/tests/fixtures/generate.sh.
alpine_image="docker.io/library/alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf"
packages=(bash=5.3.9-r1 ffmpeg=8.1.4-r0)

# Lossless RGB: the decoded frames are the rendered ones.
rgb=(
  30fps_alternating_01-f001c037 30fps_alternating_01-f001f037
  broadcast_30fps_01-a001f008 broadcast_30fps_01-f001l012 broadcast_30fps_01-f003y012
  broadcast_30fps_red01-a004f013m broadcast_30fps_red01-f001f004m
  broadcast_30fps_red01-f002s026m broadcast_30fps_red01-f005d002m
  wcagc_30fps_area01-a002f038 wcagc_30fps_area01-f002f038
  trace24_30fps_01-a001fr003 trace24_30fps_01-f001f034 trace24_30fps_01-f001l007
  trace24_30fps_red01-a003f001s trace24_30fps_red01-f001f014s trace24_30fps_red01-f010s012s
  pattern-pairs-5 pattern-pairs-6
  pattern-area-stationary-40.00 pattern-area-stationary-40.04
  pattern-contrast-19.998 pattern-contrast-20.002
)
# Narrow-range Y'CbCr with the BT.709 matrix, as most video is stored: the decoder has to convert
# the colours, and a sample differs from the rendered one by the rounding. 4:2:0 also mixes the
# colours along the edge of an area. The failing red clip covers barely more than the limit on the
# area, so it keeps the colour of every pixel, in 4:4:4.
yuv420p=(broadcast_30fps_01-f001f005 broadcast_30fps_red01-f003c025m)
yuv444p=(broadcast_30fps_red01-f001f017m)

if [ "${1:-}" != "--inside" ]; then
  engine="${SEIZURECHECK_CONTAINER_ENGINE:-}"
  if [ -z "$engine" ]; then
    if command -v podman >/dev/null 2>&1; then
      engine=podman
    elif command -v docker >/dev/null 2>&1; then
      engine=docker
    else
      echo "generate.sh needs podman or docker on PATH" >&2
      exit 1
    fi
  fi
  sources="$repo_root/target/self-test-sources"
  mkdir -p "$sources"
  SEIZURECHECK_CONTAINER_ENGINE="$engine" "$repo_root/ci/run" bash -euc '
    cargo xtask fetch-ffmpeg
    cargo run --locked --package seizurecheck-cli --example self_test_sources -- \
      /work/target/self-test-sources "$@"
  ' bash "${rgb[@]}" "${yuv420p[@]}" "${yuv444p[@]}"
  # shellcheck disable=SC2016 # The container shell receives the package pins as arguments.
  exec "$engine" run --rm \
    --volume "$directory:/self-test:z" \
    --volume "$sources:/sources:ro,z" \
    "$alpine_image" \
    sh -euc 'apk add --quiet --no-cache "$@" >&2
      exec bash /self-test/generate.sh --inside' \
    sh "${packages[@]}"
fi

# From here on the script runs inside the Alpine container.
rm -f /self-test/*.mp4

# One thread and no encoder name or creation time in the file, so that the same input gives the
# same bytes. Arguments: clip, then the options after the input.
encode() {
  local clip=$1
  shift
  ffmpeg -hide_banner -loglevel error -nostdin -y -i "/sources/$clip.apng" -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact -r 30 "$@" \
    -preset veryslow -qp 0 -g 300 "/self-test/$clip.mp4"
}

for clip in "${rgb[@]}"; do
  encode "$clip" -c:v libx264rgb -pix_fmt bgr24 \
    -vf "setparams=range=pc:color_primaries=bt709:color_trc=iec61966-2-1:colorspace=gbr"
done
# Arguments: clip, pixel format.
encode_converted() {
  local convert="scale=out_color_matrix=bt709:out_range=tv"
  convert+=":flags=bilinear+accurate_rnd+full_chroma_int+full_chroma_inp"
  local tags="range=tv:color_primaries=bt709:color_trc=iec61966-2-1:colorspace=bt709"
  encode "$1" -c:v libx264 -vf "$convert,format=$2,setparams=$tags"
}
for clip in "${yuv420p[@]}"; do
  encode_converted "$clip" yuv420p
done
for clip in "${yuv444p[@]}"; do
  encode_converted "$clip" yuv444p
done

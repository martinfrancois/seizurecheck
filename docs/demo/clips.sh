#!/usr/bin/env bash
# Writes intro.mp4 and teaser.mp4 next to this script. The README's Get started checks intro.mp4,
# which passes every rule set; teaser.mp4 changes between black and white 12.5 times a second and
# fails every one.
#
#   docs/demo/clips.sh
#
# It needs podman or docker and nothing else. Step 1 runs `cargo xtask demo-clips` in the CI
# container, which writes both clips as lossless animated PNG from the smoke test's picture.
# Step 2 encodes them as H.264 in MP4, the kind of file most people have, with a full FFmpeg in a
# second container, because the FFmpeg seizurecheck links has no encoder. Why the clips are
# stored and made this way: docs/adr/0358-the-demo-clips-are-stored-as-h264-mp4-encoded-once-in-a-pinned-container.md. tests/readme.rs in
# crates/seizurecheck-cli checks that each still gets its verdicts.
set -euo pipefail
demo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd "$demo/../.." && pwd -P)"
alpine_image="docker.io/library/alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf"
# Alpine keeps only the newest patch release of a package, so this pin breaks when the next one
# comes out, as the decoder fixtures' pin did (issue 493).
alpine_ffmpeg_version=8.1.4

if [ "${1:-}" != "--inside" ]; then
  engine="${SEIZURECHECK_CONTAINER_ENGINE:-}"
  if [ -z "$engine" ]; then
    if command -v podman >/dev/null 2>&1; then
      engine=podman
    elif command -v docker >/dev/null 2>&1; then
      engine=docker
    else
      echo "clips.sh needs podman or docker on PATH" >&2
      exit 1
    fi
  fi
  sources="$repo_root/target/demo-clips"
  mkdir -p "$sources"
  SEIZURECHECK_CONTAINER_ENGINE="$engine" "$repo_root/ci/run" \
    cargo xtask demo-clips /work/target/demo-clips
  # shellcheck disable=SC2016 # $1 is for the shell inside the container
  exec "$engine" run --rm \
    --volume "$demo:/demo:z" \
    --volume "$sources:/sources:ro,z" \
    "$alpine_image" \
    sh -euc 'apk add --quiet --no-cache bash "ffmpeg~$1" >&2
      exec bash /demo/clips.sh --inside' \
    sh "$alpine_ffmpeg_version"
fi

# From here on the script runs inside the Alpine container. One thread and the bitexact flags,
# which leave out the creation time, gave the same bytes on two runs with one libx264 build;
# another build can give other bytes. The picture is converted to limited-range BT.709 and
# tagged so, as a phone or an editor writes it. At CRF 18 the verdicts are those of the animated
# PNG, and the failures' kinds, start times and transition counts are those of its first play.
encode() {
  local source=$1 clip=$2
  printf '%s\n' "$clip" >&2
  ffmpeg -hide_banner -loglevel error -nostdin -y -i "/sources/$source" -an -threads 1 \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709" \
    -c:v libx264 -preset medium -profile:v high -crf 18 -movflags +faststart \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact "/demo/$clip"
}
encode slow.apng intro.mp4
encode fast.apng teaser.mp4

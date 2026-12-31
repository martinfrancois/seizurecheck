#!/usr/bin/env bash
# Regenerates the decoder fixtures in media/ next to this script.
#
#   crates/seizurecheck-decode/tests/fixtures/generate.sh
#
# It needs podman or docker and nothing else. Step 1 runs examples/fixture_sources.rs in the CI
# container, which renders the test definition to raw files. Step 2 encodes them with a full
# FFmpeg in a second container, because the FFmpeg seizurecheck links has no encoder, and with
# GStreamer for a file of its ASF writer. The VVC stream comes from an FFmpeg in a container of its
# own, because Alpine's has no VVC encoder. Step 3 damages copies of some fixtures for the tests of
# unreadable files.
#
# A change of encoder can change the file bytes even when the decoded frames stay the same.
# See docs/adr/0420-regenerate-the-decoder-fixtures-every-week.md and the README beside this script.
set -euo pipefail

fixtures="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo_root="$(cd "$fixtures/../../../.." && pwd -P)"
media="$fixtures/media"

alpine_image="docker.io/library/alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf"
vvc_image="docker.io/mwader/static-ffmpeg:9.1-1@sha256:52d9dd0ea1d6521e6205634f27bb187860b1c5a4bb8f7f1279aded27184ae138"
gstreamer=1.28.3-r0
packages=(
  bash=5.3.9-r1 ffmpeg=8.1.4-r0 libfaketime=0.9.14-r0
  "gstreamer=$gstreamer" "gstreamer-tools=$gstreamer" "gst-libav=$gstreamer"
  "gst-plugins-base=$gstreamer" "gst-plugins-good=$gstreamer" "gst-plugins-bad=$gstreamer"
)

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
  sources="$repo_root/target/fixture-sources"
  mkdir -p "$sources" "$media"
  SEIZURECHECK_CONTAINER_ENGINE="$engine" "$repo_root/ci/run" bash -euc '
    cargo xtask fetch-ffmpeg
    cargo run --locked --package seizurecheck-decode --example fixture_sources -- /work/target/fixture-sources
  '
  # Writes a VVC stream. Arguments: the number of pictures, the encoder's own settings and the file.
  vvc() {
    "$engine" run --rm --network none --volume "$sources:/sources:z" "$vvc_image" \
      -hide_banner -loglevel error -nostdin -y -f lavfi -i testsrc2=size=128x96:rate=25 -frames:v "$1" \
      -vf setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709 \
      -pix_fmt yuv420p10le -c:v libvvenc -preset faster -qp 37 -qpa 0 -period 1 -vvenc-params "$2" \
      -threads 1 -flags +bitexact -fflags +bitexact -map_metadata -1 "/sources/$3"
  }
  vvc 24 threads=1 vvc.ts
  # Its 17th picture in the order of the file is a clean random access picture.
  vvc 33 intraperiod=16:refreshtype=cra vvc-random-access.vvc
  # shellcheck disable=SC2016 # The container shell receives the package pins as arguments.
  exec "$engine" run --rm \
    --volume "$fixtures:/fixtures:z" \
    --volume "$repo_root/crates/seizurecheck-cli/tests/support/icc:/icc:ro,z" \
    --volume "$sources:/sources:ro,z" \
    "$alpine_image" \
    sh -euc 'apk add --quiet --no-cache "$@" >&2
      exec bash /fixtures/generate.sh --inside' \
    sh "${packages[@]}"
fi

# From here on the script runs inside the Alpine container.
sources=/sources
media=/fixtures/media
scratch="$(mktemp -d)"
find "$media" -type f -delete

log() {
  printf '%s\n' "$*" >&2
}

# Runs FFmpeg so that the same input gives the same bytes: one thread, no encoder name or
# creation time in the file. x264 can write other bytes when it uses other instructions, so every
# encode names the ones it may use:
# docs/adr/0627-x264-encodes-the-fixtures-with-the-same-instructions-everywhere.md.
ff() {
  local arguments=() argument
  for argument in "$@"; do
    arguments+=("$argument")
    if [ "$argument" = libx264 ]; then arguments+=(-x264opts asm=AVX2); fi
  done
  ffmpeg -hide_banner -loglevel error -nostdin -y "${arguments[@]}"
}

# The input options for one raw source. Arguments: pixel format, size, frames per second.
raw() {
  printf '%s\n' -f rawvideo -pixel_format "$1" -video_size "$2" -framerate "${3:-25}" \
    -i "$sources/$1-$2.raw"
}

# Encodes a raw source. Arguments: output file, pixel format, size, frame count, then the
# options that go after the input.
encode() {
  local file=$1 format=$2 size=$3 frames=$4
  shift 4
  log "${file##*/}"
  # A name alone goes to the fixtures, a path to where it says.
  local output="$media/$file"
  if [ "${file#/}" != "$file" ]; then
    output=$file
  fi
  local input
  mapfile -t input < <(raw "$format" "$size" "${RATE:-25}")
  ff "${input[@]}" -frames:v "$frames" -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact "$@" "$output"
}

# Writes bytes over a fixture. Arguments: the fixture, the offset and the bytes, with escapes
# for printf's %b.
written_over() {
  printf '%b' "$3" | dd of="$media/$1" bs=1 seek="$2" conv=notrunc status=none
}

# Prints a number as escapes of its bytes for printf's %b, the least significant byte first.
# Arguments: the number and how many bytes it takes.
little_endian() {
  local escapes='' byte
  for ((byte = 0; byte < $2; byte++)); do
    escapes+=$(printf '\\0%03o' $(($1 >> 8 * byte & 255)))
  done
  printf '%s' "$escapes"
}

# Colour tags are set on the frames with the setparams filter, which the ffmpeg program reads
# them from. It changes no sample.
tags() {
  printf 'setparams=range=%s:color_primaries=%s:color_trc=%s:colorspace=%s' "$1" "$2" "$3" "$4"
}
bt709="$(tags tv bt709 bt709 bt709)"

# The x265 settings every HEVC file starts from. x265 plans B pictures differently with a worker
# pool than without one, and `-threads 1` does not switch the pool off. Without `pools=none` the
# bytes depend on the container engine: Docker refuses the calls x265 counts the processors with,
# so it starts no pool there, and Podman allows them. The ASF files ask for a pool of one.
# See docs/adr/0480-x265-encodes-the-fixtures-without-a-worker-pool.md.
x265_run=log-level=error:info=0:pools=none:frame-threads=1:lookahead-slices=0

# --- Every pixel format, uncompressed -------------------------------------------------------
# NUT holds raw video in any of these formats, so one fixture per format checks that the
# decoder reads its planes, byte order, padding bits and chroma size.
for format in \
  yuv420p yuv422p yuv444p yuv420p10le yuv422p10le yuv444p10le yuv420p12le yuv422p12le \
  yuv444p12le yuv420p16le yuv422p16le yuv444p16le yuv420p10be yuva420p yuva444p10le \
  nv12 nv21 yuyv422 uyvy422 vuya gray gray10le gray12le gray16le ya8 \
  rgb24 bgr24 rgb48le rgb48be bgr48le rgba bgra argb abgr rgb0 0bgr rgba64le \
  gbrp gbrp10le gbrp12le gbrp16le gbrap pal8; do
  encode "raw-$format.nut" "$format" 16x8 3 -c:v rawvideo -f nut
done
# Odd sizes: the chroma planes round up.
for format in yuv420p nv12 yuv422p10le yuva420p; do
  encode "raw-$format-odd.nut" "$format" 15x7 3 -c:v rawvideo -f nut
done

# --- Lossless video codecs --------------------------------------------------------------------
x264=(-c:v libx264 -preset medium -qp 0)
# B-frames make the decode order differ from the display order. faststart puts the index
# before the frames, which the truncated copies below rely on.
encode h264-420-8-bt709.mp4 yuv420p 16x8 9 -vf "$bt709" "${x264[@]}" -bf 2 -movflags +faststart
encode h264-420-8-full-range.mp4 yuv420p 16x8 3 -vf "$(tags pc bt709 bt709 bt709)" "${x264[@]}"
encode h264-444-8.mkv yuv444p 16x8 3 -vf "$bt709" "${x264[@]}"
encode h264-420-10.mkv yuv420p10le 16x8 3 -vf "$bt709" "${x264[@]}"
encode hevc-420-10-bt2020-pq.mkv yuv420p10le 64x32 3 \
  -vf "$(tags tv bt2020 smpte2084 bt2020nc)" \
  -c:v libx265 -preset medium -x265-params "$x265_run:lossless=1"
encode vp9-420-8.webm yuv420p 16x8 3 -vf "$bt709" -c:v libvpx-vp9 -lossless 1
encode vp9-444-10.webm yuv444p10le 16x8 3 -vf "$bt709" -c:v libvpx-vp9 -lossless 1
av1=(-c:v libaom-av1 -cpu-used 8 -aom-params lossless=1)
# A bare AV1 stream states its frame rate only in the timing information of its sequence header,
# which libaom leaves out. The av1_metadata filter writes one of the rate RATE gives the input.
av1_timing() {
  printf '%s\n' -bsf:v "av1_metadata=tick_rate=${RATE:-25}:num_ticks_per_picture=1"
}
mapfile -t av1_at_25 < <(av1_timing)
encode av1-420-8.mp4 yuv420p 64x32 3 -vf "$bt709" "${av1[@]}"
encode av1-420-10.mp4 yuv420p10le 64x32 3 -vf "$bt709" "${av1[@]}"

# FFV1 keeps every sample, and Matroska carries the colour tags, so these check how each tag is
# read. The first group holds tags the analysis core has a colour description for.
ffv1=(-c:v ffv1 -level 3)
# Genuine CL planes come from the independent forward vectors in fixture_sources.rs.
# Tag changes below select a reconstruction curve without transforming the stored planes.
for tuple in '10 tv 1' '10 tv 14' '12 pc 6' '12 pc 15' \
  '10 tv 2' '10 tv 4' '10 tv 5' '10 tv 7' '10 tv 16' '10 tv 18' '10 tv 13'; do
  read -r bits range transfer <<< "$tuple"
  ff -f rawvideo -pixel_format "yuv444p${bits}le" -video_size 16x8 -framerate 25 \
    -i "$sources/bt2020-cl-$bits-16x8.raw" -frames:v 3 -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "$(tags "$range" 9 "$transfer" 10)" -color_range "$range" \
    -c:v ffv1 -level 3 "$media/ffv1-bt2020-cl-${bits}-${range}-trc${transfer}.mkv"
done

# FCC changes only the matrix; primaries, transfer and range stay independent.
encode ffv1-fcc-narrow.mkv yuv420p 16x8 1 -vf "$(tags tv bt470bg bt470bg fcc)" "${ffv1[@]}"
# FFV1 needs the encoder range too, otherwise FFmpeg rescales full-range input to narrow.
encode ffv1-fcc-full.mkv yuv444p 16x8 1 -vf "$(tags pc smpte432 iec61966-2-1 fcc)" \
  -color_range pc "${ffv1[@]}"
encode ffv1-fcc-no-primaries.mkv yuv420p 16x8 1 -vf "$(tags tv unknown bt709 fcc)" "${ffv1[@]}"
# YCgCo uses equal-depth components; matrix tags do not change the source samples.
encode ffv1-ycgco-video.mkv yuv420p 16x8 3 -vf "$(tags tv bt709 bt709 ycgco)" "${ffv1[@]}"
encode ffv1-ycgco-full.mkv yuv444p 16x8 1 -vf "$(tags pc smpte432 iec61966-2-1 ycgco)" \
  -color_range pc "${ffv1[@]}"
encode ffv1-ycgco-no-primaries.mkv yuv420p 16x8 1 -vf "$(tags tv unknown bt709 ycgco)" "${ffv1[@]}"
encode ffv1-unsupported-ictcp.mkv yuv420p 16x8 1 -vf "$(tags tv bt709 bt709 ictcp)" "${ffv1[@]}"
# A static woven comb becomes a 40%-area field flash under spatial-bob-repeat.
# AVI states an exact 25 Hz chunk clock; FFV1 v3 retains each picture's field flags.
for order in tff bff; do
  log "ffv1-field-patch-$order.avi"
  ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 25 \
    -i "$sources/field-patch-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "format=bgr0,setfield=$order" "${ffv1[@]}" \
    "$media/ffv1-field-patch-$order.avi"
done
# Equal fields preserve a stationary vertical pattern, independently of field flashes.
log ffv1-field-stripes-tff.avi
ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 25 \
  -i "$sources/field-stripes-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf "format=bgr0,setfield=tff" "${ffv1[@]}" "$media/ffv1-field-stripes-tff.avi"
# The same field discriminator in common frame-coded MPEG-2 transport streams.
for order in tff bff; do
  log "mpeg2-field-patch-$order.ts"
  ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 25 \
    -i "$sources/field-patch-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "format=yuv420p,setfield=$order,$bt709" -c:v mpeg2video \
    -flags:v +ilme+ildct+bitexact -q:v 2 -g 25 -bf 0 \
    "$media/mpeg2-field-patch-$order.ts"
done
# The same stream with a sequence header that states a picture of 16:9, so its pixels are
# 256:225, wider than square: the fields are stretched to 114 columns (ADR 0436).
log mpeg2-field-patch-tff-with-wide-pixels.ts
ff -i "$media/mpeg2-field-patch-tff.ts" -c copy -bsf:v mpeg2_metadata=display_aspect_ratio=16/9 \
  -map_metadata -1 -fflags +bitexact "$media/mpeg2-field-patch-tff-with-wide-pixels.ts"
# Fields more than 60 times a second, for an analysis of the fields that needs more memory than
# the frames.
log mpeg2-field-patch-at-50-frames.ts
ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 50 \
  -i "$sources/field-patch-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf "format=yuv420p,setfield=tff,$bt709" -c:v mpeg2video \
  -flags:v +ilme+ildct+bitexact -q:v 2 -g 25 -bf 0 \
  "$media/mpeg2-field-patch-at-50-frames.ts"
log mpeg2-field-patch-b-pictures.ts
ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 25 \
  -i "$sources/field-patch-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf "format=yuv420p,setfield=tff,$bt709" -c:v mpeg2video \
  -flags:v +ilme+ildct+bitexact -q:v 2 -g 25 -bf 2 \
  "$media/mpeg2-field-patch-b-pictures.ts"
# The 24 Hz strobe in a DVD-sized program stream. One PES packet can hold
# several pictures, and only the first picture that starts there gets its time.
log mpeg2-strobe-576i25.mpg
ff -f lavfi -i "color=s=720x576:r=50:d=1.1,format=yuv444p,geq=lum='if(between(T,0.05,1.05)*lt(mod(T*24,1),0.5),235,16)':cb=128:cr=128" \
  -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf "tinterlace=mode=interleave_top,setfield=tff,scale=interl=1,format=yuv420p" \
  -c:v mpeg2video -q:v 2 -bf 0 -flags:v +ilme+ildct+bitexact -f vob \
  "$media/mpeg2-strobe-576i25.mpg"
log mpeg2-field-patch-b-pictures.mpg
ff -threads 1 -i "$media/mpeg2-field-patch-b-pictures.ts" -an -c:v copy \
  -map_metadata -1 -fflags +bitexact -f vob "$media/mpeg2-field-patch-b-pictures.mpg"
# Four PES packets give times for pictures 0, 2, 15 and 22 in display order.
log mpeg2-field-patch-four-packets.mpg
ff -threads 1 -i "$media/mpeg2-field-patch-b-pictures.ts" -an -c:v copy \
  -map_metadata -1 -fflags +bitexact -packetsize 512 -f vob "$media/mpeg2-field-patch-four-packets.mpg"
# The second PES packet gives the time of P6 before P3 reaches the display.
log mpeg2-field-patch-timed-reference.mpg
ff -threads 1 -i "$media/mpeg2-field-patch-b-pictures.ts" -an -c:v copy \
  -map_metadata -1 -fflags +bitexact -packetsize 550 -f vob "$media/mpeg2-field-patch-timed-reference.mpg"
# The same pattern in the files of broadcast deliveries: MPEG-2 4:2:2 in MXF, whose edit rate
# times each picture, and ProRes in MOV and H.264 in MP4, whose sample tables do. FFmpeg's MOV
# writer states the opposite field order in the ProRes files' `fiel` atom; the order the
# decoder gives each picture holds.
field_patch() {
  local name=$1 format=$2 order=$3
  shift 3
  log "$name"
  ff -f rawvideo -pixel_format rgb24 -video_size 100x64 -framerate 25 \
    -i "$sources/field-patch-rgb24-100x64.raw" -frames:v 25 -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "format=$format,setfield=$order,$bt709" "$@" "$media/$name"
}
field_patch mpeg2-field-patch-tff.mxf yuv422p tff -c:v mpeg2video \
  -flags:v +ilme+ildct+bitexact -q:v 2 -g 25 -bf 2
# The same pictures in edit units of 1/30 s, while their sequence header states 25 frames a
# second.
log mpeg2-field-patch-edit-rate-30.mxf
ff -r 30 -i "$media/mpeg2-field-patch-tff.mxf" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/mpeg2-field-patch-edit-rate-30.mxf"
for order in tff bff; do
  field_patch "prores-field-patch-$order.mov" yuv422p10le "$order" -c:v prores_ks \
    -profile:v proxy -flags:v +ildct+bitexact
done
# FFmpeg opens an MXF file with ProRes after one packet, so it gives no average frame rate for it.
field_patch prores-field-patch-tff.mxf yuv422p10le tff -c:v prores_ks -profile:v proxy \
  -flags:v +ildct+bitexact
field_patch h264-field-patch-tff.mp4 yuv420p tff -c:v libx264 -preset medium -qp 10 \
  -flags:v +ilme+ildct+bitexact -x264-params tff=1
# Each woven frame is identical. The two fields alternate between the two greys at 5 Hz.
for code in 4 5; do
  dark=232
  if [ "$code" = 5 ]; then dark=235; fi
  log "h264-field-gamma-$code.mp4"
  greys="geq=lum='if(mod(Y,2),255,$dark)':cb=128:cr=128:i=nearest"
  tags="setparams=range=full:color_primaries=bt709:colorspace=bt709:color_trc=$code"
  ff -f lavfi -i "nullsrc=s=32x8:r=5:d=3,$greys,$tags" \
    -c:v libx264 -threads 1 -preset medium -qp 0 -flags:v +ilme+ildct+bitexact -x264-params tff=1 \
    -color_range pc -color_primaries bt709 -colorspace bt709 -color_trc "$code" \
    -map_metadata -1 -fflags +bitexact "$media/h264-field-gamma-$code.mp4"
done
# The same stream with a turn by 90 degrees in a display orientation message, which moves row 0,
# so the field model does not read it (ADR 0432).
log h264-field-patch-tff-with-a-display-orientation.mp4
ff -i "$media/h264-field-patch-tff.mp4" -c copy \
  -bsf:v h264_metadata=display_orientation=insert:rotate=90 -map_metadata -1 -fflags +bitexact \
  "$media/h264-field-patch-tff-with-a-display-orientation.mp4"
# Files the field model refuses: a codec whose fields it does not read, a sample table that
# shows one picture twice as long as the others, and a fragmented file, whose fragments state
# the durations.
field_patch mpeg4-field-patch-tff.mov yuv420p tff -c:v mpeg4 -flags:v +ilme+ildct+bitexact -q:v 2
field_patch prores-field-patch-two-durations.mov yuv422p10le tff -c:v prores_ks \
  -profile:v proxy -flags:v +ildct+bitexact \
  -bsf:v "setts=pts=PTS+gt(N\\,12):dts=DTS+gt(N\\,12)"
field_patch h264-field-patch-fragmented.mp4 yuv420p tff -c:v libx264 -preset medium -qp 10 \
  -flags:v +ilme+ildct+bitexact -x264-params tff=1 -movflags frag_keyframe+empty_moov
# Each field of its own colour, red on top and blue below, coded without loss: the chroma rows
# of interlaced 4:2:0 H.264 belong to the fields in turn.
log h264-field-colours-tff.mp4
ff -f lavfi -i "color=s=64x32:r=50:d=0.08,format=yuv444p,geq=lum='if(mod(N,2),41,81)':cb='if(mod(N,2),240,90)':cr='if(mod(N,2),110,240)'" \
  -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf "tinterlace=mode=interleave_top,setfield=tff,scale=interl=1,format=yuv420p" \
  -c:v libx264 -preset medium -qp 0 -flags:v +ilme+ildct+bitexact -x264-params tff=1 \
  "$media/h264-field-colours-tff.mp4"
# A strobe of 24 flashes a second sampled as a 1080i25 camera takes its fields, 50 times a
# second: most frames weave a lit field with a dark one. H.264 without B pictures, in MXF and in
# MOV.
for container in mxf mov; do
  log "h264-strobe-1080i25.$container"
  ff -f lavfi -i "color=s=1920x1080:r=50:d=1.1,format=yuv444p,geq=lum='if(between(T,0.05,1.05)*lt(mod(T*24,1),0.5),235,16)':cb=128:cr=128" \
    -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "tinterlace=mode=interleave_top,setfield=tff,scale=interl=1,format=yuv420p" \
    -c:v libx264 -preset medium -crf 30 -bf 0 -flags:v +ilme+ildct+bitexact -x264-params tff=1 \
    "$media/h264-strobe-1080i25.$container"
done

# A full-frame flash 4 times a second from 1 s to 3 s, in MPEG-2 with a start timecode, for the
# timecodes of the reports: in MXF and in MOV at 25 frames a second from 10:00:00:00, in MOV at
# 29.97 frames a second from 00:00:59;00 in drop frame, and in an MPEG transport stream, which
# states its timecode only in the group of pictures headers. MPEG-2 keeps the bytes the same
# across FFmpeg's patch releases.
timecode_flash=(-an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact
  -c:v mpeg2video -q:v 4)
flash_from_1s="format=yuv420p,geq=lum='if(between(T\,1\,3)*lt(mod(T*4\,1)\,0.5)\,235\,16)':cb=128:cr=128"
log timecode-10h-flash.mxf
ff -f lavfi -i "color=s=64x36:r=25:d=4,$flash_from_1s" "${timecode_flash[@]}" \
  -timecode 10:00:00:00 -f mxf "$media/timecode-10h-flash.mxf"
log timecode-10h-flash.mov
ff -f lavfi -i "color=s=64x36:r=25:d=4,$flash_from_1s" "${timecode_flash[@]}" \
  -timecode 10:00:00:00 "$media/timecode-10h-flash.mov"
log timecode-drop-frame-flash.mov
ff -f lavfi -i "color=s=64x36:r=30000/1001:d=4,$flash_from_1s" "${timecode_flash[@]}" \
  -timecode '00:00:59;00' "$media/timecode-drop-frame-flash.mov"
log timecode-gop-flash.ts
ff -f lavfi -i "color=s=64x36:r=25:d=4,$flash_from_1s" "${timecode_flash[@]}" \
  -timecode 10:00:00:00 -f mpegts "$media/timecode-gop-flash.ts"

# PES timestamps are optional on an individual picture. Copy $1 to $2 and leave its video PES
# number $3 without PTS/DTS, using its existing optional-header space as stuffing. No picture
# bytes move.
without_pts() {
  local copy=$2 wanted=$3 pes_count=0 offset adaptation payload timestamp_flags timestamp_bytes flags i
  local -a transport
  cp "$1" "$copy"
  for ((offset = 0; offset < $(stat -c %s "$copy"); offset += 188)); do
    read -r -a transport < <(od -An -v -tu1 -j "$offset" -N 188 "$copy" | xargs)
    [ "${transport[0]}" = 71 ] || exit 1
    if (( (transport[1] & 64) == 0 )); then continue; fi
    adaptation=$(((transport[3] >> 4) & 3))
    if (( adaptation == 1 )); then payload=4
    elif (( adaptation == 3 )); then payload=$((5 + transport[4]))
    else continue
    fi
    if (( payload + 19 > 188 )); then continue; fi
    if (( transport[payload] != 0 || transport[payload+1] != 0 || \
          transport[payload+2] != 1 || transport[payload+3] != 224 )); then continue; fi
    pes_count=$((pes_count + 1))
    if (( pes_count != wanted )); then continue; fi
    timestamp_flags=$((transport[payload+7] & 192))
    if (( timestamp_flags == 192 )); then timestamp_bytes=10
    elif (( timestamp_flags == 128 )); then timestamp_bytes=5
    else exit 1
    fi
    flags=$((transport[payload+7] & 63))
    printf '%b' "\\$(printf '%03o' "$flags")" | \
      dd of="$copy" bs=1 seek=$((offset + payload + 7)) conv=notrunc status=none
    for ((i = 0; i < timestamp_bytes; i++)); do
      printf '\377'
    done | dd of="$copy" bs=1 seek=$((offset + payload + 9)) conv=notrunc status=none
    break
  done
  [ "$pes_count" = "$wanted" ] || exit 1
}
log mpeg2-field-patch-missing-pts.ts
without_pts "$media/mpeg2-field-patch-tff.ts" "$media/mpeg2-field-patch-missing-pts.ts" 2
# The 20th packet holds picture 19; the model measures pictures 0 to 17, past the flash's start.
log mpeg2-field-patch-missing-a-late-pts.ts
without_pts "$media/mpeg2-field-patch-tff.ts" "$media/mpeg2-field-patch-missing-a-late-pts.ts" 20

# Keep the H.264 pictures of the MOV strobe and the MP4 patch. The patch has B pictures,
# so the PES times arrive out of display order.
log h264-strobe-1080i25.ts
ff -i "$media/h264-strobe-1080i25.mov" -an -threads 1 -c:v copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-strobe-1080i25.ts"
log h264-field-patch-tff.ts
ff -i "$media/h264-field-patch-tff.mp4" -an -threads 1 -c:v copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-field-patch-tff.ts"
# A 60 Hz tick clock gives 30 frames a second. The PES times still state 25.
log h264-strobe-vui-30.ts
ff -i "$media/h264-strobe-1080i25.ts" -an -threads 1 -c:v copy -map_metadata -1 -fflags +bitexact \
  -bsf:v h264_metadata=tick_rate=60 "$media/h264-strobe-vui-30.ts"
log h264-strobe-missing-pts.ts
without_pts "$media/h264-strobe-1080i25.ts" "$media/h264-strobe-missing-pts.ts" 2
log h264-strobe-missing-a-late-pts.ts
without_pts "$media/h264-strobe-1080i25.ts" "$media/h264-strobe-missing-a-late-pts.ts" 20
# Start 19 pictures before the 33-bit PES clock wraps to zero.
log h264-strobe-pts-wrap.ts
ff -i "$media/h264-strobe-1080i25.ts" -an -threads 1 -c:v copy -map_metadata -1 -fflags +bitexact \
  -bsf:v "setts=pts=8589866192+N*3600:dts=8589866192+N*3600" -mpegts_copyts 1 \
  "$media/h264-strobe-pts-wrap.ts"
log h264-field-patch-missing-pts.ts
without_pts "$media/h264-field-patch-tff.ts" "$media/h264-field-patch-missing-pts.ts" 21
# The H.264 parser recovers the sixth time from HRD picture timing even after the PES
# loses its time. The field model needs the original PES time.
log h264-hrd.ts
ff -f lavfi -i "color=s=100x64:r=25:d=0.4,format=yuv420p,setfield=tff" \
  -an -threads 1 -map_metadata -1 -fflags +bitexact -c:v libx264 -preset medium \
  -b:v 64k -maxrate 64k -bufsize 128k -bf 0 -flags:v +ilme+ildct+bitexact \
  -x264-params tff=1:nal-hrd=cbr "$media/h264-hrd.ts"
log h264-hrd-missing-pts.ts
without_pts "$media/h264-hrd.ts" "$media/h264-hrd-missing-pts.ts" 6

encode ffv1-420-8-bt601-625.mkv yuv420p 16x8 3 -vf "$(tags tv bt470bg bt470bg bt470bg)" "${ffv1[@]}"
encode ffv1-420-8-bt601-525.mkv yuv420p 16x8 3 -vf "$(tags tv smpte170m smpte170m smpte170m)" "${ffv1[@]}"
encode ffv1-422-10-bt2020-sdr.mkv yuv422p10le 16x8 3 -vf "$(tags tv bt2020 bt2020-10 bt2020nc)" "${ffv1[@]}"
encode ffv1-444-12-bt2020-hlg.mkv yuv444p12le 16x8 3 -vf "$(tags tv bt2020 arib-std-b67 bt2020nc)" "${ffv1[@]}"
encode ffv1-420-8-srgb-transfer.mkv yuv420p 16x8 3 -vf "$(tags tv bt709 iec61966-2-1 bt709)" "${ffv1[@]}"
encode ffv1-420-16.mkv yuv420p16le 16x8 3 -vf "$bt709" "${ffv1[@]}"
encode ffv1-gbrp-10.mkv gbrp10le 16x8 3 "${ffv1[@]}"
encode ffv1-gray-8.mkv gray 16x8 3 "${ffv1[@]}"
# No tag at all, on both sides of the 576 lines that decide the assumed matrix.
encode ffv1-untagged-576-lines.mkv yuv420p 16x576 3 "${ffv1[@]}"
encode ffv1-untagged-577-lines.mkv yuv420p 16x577 3 "${ffv1[@]}"
# Colour-tag fixtures retain their historical names as support expands.
# Cinema-white P3 remains independent of the stated transfer, matrix and range.
encode ffv1-dci-p3-sdr.mkv yuv420p 16x8 3 -vf "$(tags tv smpte431 bt709 bt709)" "${ffv1[@]}"
encode ffv1-dci-p3-pq.mkv yuv444p 16x8 3 -vf "$(tags pc smpte431 smpte2084 bt709)" -color_range pc "${ffv1[@]}"
encode ffv1-dci-p3-hlg.mkv yuv420p 16x8 3 -vf "$(tags tv smpte431 arib-std-b67 bt709)" "${ffv1[@]}"
encode ffv1-unsupported-primaries.mkv yuv420p 16x8 1 -vf "$(tags tv smpte432 bt709 bt709)" "${ffv1[@]}"
encode ffv1-unsupported-transfer.mkv yuv420p 16x8 1 -vf "$(tags tv bt709 linear bt709)" "${ffv1[@]}"
encode ffv1-unsupported-matrix.mkv yuv420p 16x8 1 -vf "$(tags tv bt709 bt709 ycgco)" "${ffv1[@]}"

# --- Lossy video codecs: pinned by digest only ------------------------------------------------
encode prores-422-10.mov yuv422p10le 64x32 3 -vf "$bt709" -c:v prores_ks -profile:v proxy
encode prores-4444-alpha.mov yuva444p10le 16x8 3 -vf "$bt709" \
  -c:v prores_ks -profile:v 4444 -pix_fmt yuva444p10le
# Nine frames each: FFmpeg does not recognise a shorter transport stream.
encode mpeg2-interlaced-tff.ts yuv420p 64x32 9 -vf "setfield=tff,$bt709" \
  -c:v mpeg2video -flags:v +ilme+ildct+bitexact -q:v 2
encode mpeg2-interlaced-bff.ts yuv420p 64x32 9 -vf "setfield=bff,$bt709" \
  -c:v mpeg2video -flags:v +ilme+ildct+bitexact -q:v 2
# Motion JPEG is full-range Y'CbCr. Neither AVI file carries a colour tag.
encode mjpeg-420-full-range.avi yuv420p 64x32 3 -vf format=yuvj420p -c:v mjpeg -q:v 4
# B-frames in AVI: the container gives no presentation time for some frames.
encode mpeg4-bframes.avi yuv420p 64x32 9 -c:v mpeg4 -q:v 4 -bf 2
encode vp8.webm yuv420p 64x32 3 -c:v libvpx -crf 10 -b:v 400k
# DNxHD takes only the frame sizes of its profiles, so the picture is scaled up to one of them.
# DNxHR takes any size from 256 by 120. A DNxHD frame at 1280 by 720 is 300 kB, so it is one frame.
encode dnxhd-720.mov yuv420p 64x32 1 -vf scale=1280:720:flags=bitexact -pix_fmt yuv422p \
  -c:v dnxhd -b:v 60M
encode dnxhr-lb.mov yuv420p 64x32 3 -vf scale=256:120:flags=bitexact -pix_fmt yuv422p \
  -c:v dnxhd -profile:v dnxhr_lb

# --- DNxHD and DNxHR in MOV and MXF ------------------------------------------------------------
# The bit rate picks the DNxHD profile. Each has a fixed frame size in bytes: 188 kB for the
# smallest one of 8 bits at 1920 by 1080, and 918 kB for 10 bits, so those files hold one frame.
# FFmpeg's encoder writes no DNxHR of 12 bits. `mxf_opatom` writes one track in one file, as Avid's
# editing systems store their media.
hd="scale=1920:1080:flags=bitexact,$bt709"
hr="scale=256:120:flags=bitexact,$bt709"
for container in mov mxf; do
  encode "dnxhd-1080-8.$container" yuv420p 64x32 2 -vf "$hd" -pix_fmt yuv422p \
    -c:v dnxhd -b:v 36M
  encode "dnxhd-1080-10.$container" yuv420p10le 64x32 1 -vf "$hd" -pix_fmt yuv422p10le \
    -c:v dnxhd -b:v 175M
  encode "dnxhr-sq.$container" yuv420p 64x32 3 -vf "$hr" -pix_fmt yuv422p \
    -c:v dnxhd -profile:v dnxhr_sq
  encode "dnxhr-hqx.$container" yuv420p10le 64x32 3 -vf "$hr" -pix_fmt yuv422p10le \
    -c:v dnxhd -profile:v dnxhr_hqx
  encode "dnxhr-444.$container" yuv444p10le 64x32 3 -vf "$hr" -pix_fmt yuv444p10le \
    -c:v dnxhd -profile:v dnxhr_444
done
encode dnxhd-1080-8-op-atom.mxf yuv420p 64x32 2 -vf "$hd" -pix_fmt yuv422p \
  -c:v dnxhd -b:v 36M -f mxf_opatom
# The whole picture changes between two levels seven times within 24 frames, 0.96 s at 25 frames a
# second. The levels of the PQ file are 414 and 502 of 10 bits, 32 and 92 cd/m2. Read with the
# curve of BT.709 they would lie too close together to count as a flash. Arguments: the file, its
# pixel format, its level of neutral chroma, the two levels of luma, the tags, then the options of
# the encoder.
dnxhr_flash() {
  local file=$1 format=$2 neutral=$3 dark=$4 light=$5 colours=$6 change state=""
  shift 6
  for change in 2 6 10 14 18 22 26; do
    state+="${state:++}gte(N\\,$change)"
  done
  log "$file"
  ff -f lavfi -i color=s=256x120:r=25 -frames:v 30 -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact \
    -vf "format=$format,geq=lum='if(mod($state\\,2)\\,$light\\,$dark)':cb=$neutral:cr=$neutral,$colours" \
    -c:v dnxhd "$@" "$media/$file"
}
bt2020_pq="$(tags tv bt2020 smpte2084 bt2020nc)"
dnxhr_flash dnxhr-lb-flash.mxf yuv422p 128 16 235 "$bt709" -profile:v dnxhr_lb
dnxhr_flash dnxhr-hqx-flash-bt2020-pq.mov yuv422p10le 512 414 502 "$bt2020_pq" -profile:v dnxhr_hqx
# Writes byte 44 of every DNxHR frame of a file. It holds the bits for a progressive frame (0x80),
# for 4:4:4 chroma (0x40), for the colour matrix (0x06) and for R'G'B' (0x01). Arguments: the file,
# the byte.
dnxhr_colours() {
  local offset
  while read -r offset; do
    written_over "$1" "$((offset + 44))" "$2"
  done < <(ffprobe -v error -select_streams v:0 -show_entries packet=pos -of csv=p=0 "$media/$1")
}
# Up to version 9.1 FFmpeg's encoder leaves the bits for the matrix 0, BT.709, whatever the tags
# are, so the first file here contradicts its container. In the file that flashes the bits say
# BT.2020, as an encoder that fills them in writes.
encode dnxhr-hqx-bt2020-pq-with-a-bt709-header.mov yuv420p10le 64x32 1 \
  -vf "scale=256:120:flags=bitexact,$bt2020_pq" -pix_fmt yuv422p10le \
  -c:v dnxhd -profile:v dnxhr_hqx
dnxhr_colours dnxhr-hqx-flash-bt2020-pq.mov '\0202'
# FFmpeg's encoder also mixes up the bits of R'G'B'. Here they are as SMPTE ST 2019-1 has them.
encode dnxhr-444-rgb.mov gbrp10le 16x8 3 \
  -vf "scale=256:120:flags=bitexact,$(tags pc bt709 bt709 gbr)" -pix_fmt gbrp10le \
  -c:v dnxhd -profile:v dnxhr_444
dnxhr_colours dnxhr-444-rgb.mov '\0301'

# --- JPEG 2000 in MXF, as an IMF package holds its video ------------------------------------------
# An IMF track file is an MXF file with JPEG 2000 code streams, so `-format j2k` leaves out the
# header of a JP2 file, and `-pred 1` codes without loss.
jpeg2000=(-c:v jpeg2000 -format j2k -pred 1)
encode jpeg2000-422-10.mxf yuv422p10le 16x8 3 -vf "$bt709" "${jpeg2000[@]}"
encode jpeg2000-444-12.mxf yuv444p12le 16x8 3 -vf "$(tags tv bt2020 smpte2084 bt2020nc)" \
  "${jpeg2000[@]}"
# The whole picture changes between two levels in each of 8 frames at 24 frames a second, seven
# times within 0.3 s. The levels of the PQ file are 1656 and 2008 of 12 bits, 32 and 92 cd/m2. Read
# with the curve of BT.709 they would lie too close together to count as a flash. Arguments: the
# file, its pixel format, size, level of neutral chroma, the two levels of luma, and the tags.
jpeg2000_flash() {
  log "$1"
  ff -f lavfi -i color=s=16x8:r=24 -frames:v 8 -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact \
    -vf "format=$2,geq=lum='if(mod(N\\,2)\\,$6\\,$5)':cb=$4:cr=$4,scale=$3:flags=neighbor+bitexact,$7" \
    "${jpeg2000[@]}" "$media/$1"
}
jpeg2000_flash jpeg2000-1080-422-10-flash.mxf yuv422p10le 1920x1080 512 64 940 "$bt709"
jpeg2000_flash jpeg2000-2160-444-12-flash-bt2020-pq.mxf yuv444p12le 3840x2160 2048 1656 2008 \
  "$(tags tv bt2020 smpte2084 bt2020nc)"
# Most IMF packages of films hold R'G'B', and the MXF track describes it by an RGBA picture
# essence descriptor, which states black and white as two reference levels. FFmpeg's writer has
# only the CDCI descriptor of Y'CbCr, so these bytes turn one into the other: byte 14 of the key
# from 0x28 to 0x29, and the 35 bytes from the component depth to the padding bits, which only
# Y'CbCr has, into items of the same length together: the pixel layout of 12 bits a component, then
# the scanning direction, the transparency and the signal standard, each with its value 0. The black
# and white levels after them become the lowest and highest reference level. Arguments: the file,
# those two levels and the three component names, as escapes for printf.
rgba_descriptor() {
  local file=$1 low=$2 high=$3 names=$4 key depth
  key=$(offset_of "$media/$file" '060e2b34025301010d01010101012800')
  depth=$(offset_of "$media/$file" '330100040000000c')
  written_over "$file" "$((key + 14))" '\x29'
  # shellcheck disable=SC2086 # The names are three words.
  written_over "$file" "$depth" "$(printf '\\x34\\x01\\x00\\x10%s\\x0c%s\\x0c%s\\x0c' $names
    printf '\\0%.0s' 1 2 3 4 5 6 7 8 9 10)"
  written_over "$file" "$((depth + 20))" \
    '\x34\x05\x00\x01\0\x32\x0f\x00\x01\0\x32\x15\x00\x01\0'
  written_over "$file" "$((depth + 35))" "\\x34\\x07\\x00\\x04$low\\x34\\x06\\x00\\x04$high"
}
# Where the bytes given in hexadecimal first stand in a file.
offset_of() {
  local before
  before=$(od -An -v -tx1 "$1" | tr -d ' \n')
  before=${before%%"$2"*}
  printf '%s\n' "$((${#before} / 2))"
}
for range in full narrow; do
  encode "jpeg2000-rgb-12-$range.mxf" gbrp12le 16x8 3 \
    -vf "$(tags pc bt2020 smpte2084 gbr)" "${jpeg2000[@]}"
done
log jpeg2000-xyz-12.mxf
cp "$media/jpeg2000-rgb-12-full.mxf" "$media/jpeg2000-xyz-12.mxf"
log jpeg2000-bgr-12.mxf
cp "$media/jpeg2000-rgb-12-full.mxf" "$media/jpeg2000-bgr-12.mxf"
rgba_descriptor jpeg2000-rgb-12-full.mxf '\x00\x00\x00\x00' '\x00\x00\x0f\xff' 'R G B'
rgba_descriptor jpeg2000-rgb-12-narrow.mxf '\x00\x00\x01\x00' '\x00\x00\x0e\xb0' 'R G B'
# The same track with the names of X', Y' and Z', as a digital cinema package has them, but without
# the mark of such a package in the code stream, so FFmpeg decodes it as R'G'B'.
rgba_descriptor jpeg2000-xyz-12.mxf '\x00\x00\x00\x00' '\x00\x00\x0f\xff' '\xd8 \xd9 \xda'
# The same with blue as the first component. FFmpeg takes the first one for red.
rgba_descriptor jpeg2000-bgr-12.mxf '\x00\x00\x00\x00' '\x00\x00\x0f\xff' 'B G R'
# The narrow file with 4 bits of filler after the components, as bmx pads a pixel to whole bytes, and
# with an empty layout, as asdcplib wrote it up to version 2.13.0.
layout=$(offset_of "$media/jpeg2000-rgb-12-narrow.mxf" '34010010520c470c420c')
for change in 'filler 10 F\x04' 'unnamed 4 \0\0\0\0\0\0'; do
  read -r name at bytes <<<"$change"
  log "jpeg2000-rgb-12-$name.mxf"
  cp "$media/jpeg2000-rgb-12-narrow.mxf" "$media/jpeg2000-rgb-12-$name.mxf"
  written_over "jpeg2000-rgb-12-$name.mxf" "$((layout + at))" "$bytes"
done
# A fourth component, which FFmpeg takes for transparency.
encode jpeg2000-rgba-8.mxf rgba 16x8 3 -vf "$(tags pc bt709 bt709 gbr)" "${jpeg2000[@]}"
# FFmpeg's writer gives the descriptor of Y'CbCr to R'G'B' too, and states the matrix only where the
# frames have one. A copy of code streams states none.
encode jpeg2000-rgb-8-tagged.mxf gbrp 16x8 3 -vf "$(tags pc bt709 bt709 gbr)" \
  "${jpeg2000[@]}"
log jpeg2000-rgb-8-copied.mxf
ff -i "$media/jpeg2000-rgb-8-tagged.mxf" -c copy "$scratch/rgb-%d.j2k"
ff -framerate 25 -f image2 -c:v jpeg2000 -i "$scratch/rgb-%d.j2k" -c copy -map_metadata -1 \
  -fflags +bitexact "$media/jpeg2000-rgb-8-copied.mxf"
# A copy to MXF states 16 bits, and one to MOV the matrix alone.
for container in mxf mov; do
  log "jpeg2000-444-12-copied.$container"
  ff -i "$media/jpeg2000-444-12.mxf" -c copy -map_metadata -1 -fflags +bitexact \
    "$media/jpeg2000-444-12-copied.$container"
done
# Bytes 6 and 7 of a code stream are its profile, and 3 is that of a digital cinema package of 2K.
# FFmpeg then decodes X'Y'Z'. Bytes 42, 45 and 48 are the bits of the three components, less one.
encode jpeg2000-cinema-12.mxf yuv444p12le 16x8 1 \
  -vf "$(tags tv bt2020 smpte2084 bt2020nc)" "${jpeg2000[@]}"
written_over jpeg2000-cinema-12.mxf \
  "$(($(offset_of "$media/jpeg2000-cinema-12.mxf" ff4fff51) + 6))" '\0\x03'
encode jpeg2000-422-11.mxf yuv422p12le 16x8 1 -vf "$bt709" "${jpeg2000[@]}"
for byte in 42 45 48; do
  written_over jpeg2000-422-11.mxf \
    "$(($(offset_of "$media/jpeg2000-422-11.mxf" ff4fff51) + byte))" '\x0a'
done
# Byte 14 of the label of the wrapping, in item 0x3004 of the descriptor, is 1 for a frame in each
# packet and 3 for a field.
log jpeg2000-one-field-in-a-packet.mxf
cp "$media/jpeg2000-422-10.mxf" "$media/jpeg2000-one-field-in-a-packet.mxf"
written_over jpeg2000-one-field-in-a-packet.mxf \
  "$(($(offset_of "$media/jpeg2000-422-10.mxf" 30040010060e2b34040101070d010301020c01) + 18))" '\x03'
# An interlaced track can hold the two fields of a frame as two code streams in one packet. The first
# field of each of the 8 frames is grey, and the second is black and white in turn.
log jpeg2000-two-fields-in-a-packet.mxf
for field in grey strobe; do
  level=512
  if [ "$field" = strobe ]; then level='if(mod(N\,2)\,940\,64)'; fi
  ff -f lavfi -i color=s=64x16:r=25 -frames:v 8 -an -threads 1 -flags:v +bitexact \
    -vf "format=yuv422p10le,geq=lum='$level':cb=512:cr=512" "${jpeg2000[@]}" "$scratch/$field-%d.j2k"
done
for frame in 1 2 3 4 5 6 7 8; do
  cat "$scratch/grey-$frame.j2k" "$scratch/strobe-$frame.j2k" >"$scratch/fields-$frame.j2k"
done
ff -framerate 25 -f image2 -c:v jpeg2000 -i "$scratch/fields-%d.j2k" -c copy -map_metadata -1 \
  -fflags +bitexact "$media/jpeg2000-two-fields-in-a-packet.mxf"
# --- JPEG 2000 with whole chroma outside MXF ------------------------------------------------------
# Three components of one size are Y'CbCr 4:4:4 or R'G'B', and only a JP2 header says which: FFmpeg
# writes one into each packet, and a bare code stream has none. The whole picture changes between two
# levels every two frames, 12 frames at 24 a second. Arguments: the file, its pixel format, the two
# levels of its first component, that of the other two, and the options of the encoder.
whole_chroma_flash() {
  local file=$1 format=$2 first=$3 second=$4 rest=$5
  shift 5
  log "${file##*/}"
  local level="if(gte(mod(N\\,4)\\,2)\\,$second\\,$first)" planes
  case "$format" in
    gbrp) planes="r='$level':g=$rest:b=$rest" ;;
    *) planes="lum='$level':cb=$rest:cr=$rest" ;;
  esac
  ff -f lavfi -i color=s=64x32:r=24 -frames:v 12 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -vf "format=$format,geq=$planes" "$@" "$file"
}
jp2=(-c:v jpeg2000 -pred 1)
whole_chroma_flash "$media/jpeg2000-444-8-flash.mov" yuv444p 60 150 128 "${jp2[@]}"
whole_chroma_flash "$media/jpeg2000-rgb-8-flash.mov" gbrp 60 150 30 "${jp2[@]}"
for container in mov mkv avi; do
  whole_chroma_flash "$media/jpeg2000-444-8-flash-without-a-header.$container" yuv444p 60 150 128 \
    "${jpeg2000[@]}"
done
# Matroska states the matrix of R'G'B', and MOV states none.
for container in mov mkv; do
  whole_chroma_flash "$media/jpeg2000-rgb-8-flash-without-a-header.$container" gbrp 60 150 30 \
    "${jpeg2000[@]}"
done
# The same flash as places in a palette, which the JP2 header of each packet holds.
log jpeg2000-palette-flash.mov
ff -i "$media/jpeg2000-rgb-8-flash.mov" -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact "${jp2[@]}" -vf "split[pictures][colours];\
[colours]palettegen=reserve_transparent=0[palette];[pictures][palette]paletteuse=dither=none" \
  "$media/jpeg2000-palette-flash.mov"
# The first three packets have the header of R'G'B' and the others that of Y'CbCr.
for format in gbrp yuv444p; do
  whole_chroma_flash "$scratch/$format-%02d.jp2" "$format" 60 150 128 "${jp2[@]}"
done
log jpeg2000-444-8-after-rgb-8.mov
for frame in 01 02 03; do
  cp "$scratch/gbrp-$frame.jp2" "$scratch/yuv444p-$frame.jp2"
done
ff -framerate 24 -f image2 -c:v jpeg2000 -i "$scratch/yuv444p-%02d.jp2" -c copy -map_metadata -1 \
  -fflags +bitexact "$media/jpeg2000-444-8-after-rgb-8.mov"
# GStreamer writes Motion JPEG 2000 with one JP2 header for the track, in the sample description,
# where FFmpeg does not look. The muxer writes the time of day into the file, so the clock is held.
gstreamer_jpeg2000() {
  log "$1"
  whole_chroma_flash "$scratch/flash.nut" "$2" 60 150 "$4" -c:v rawvideo -pix_fmt "$3"
  ff -i "$scratch/flash.nut" -f rawvideo "$scratch/flash.raw"
  FAKETIME='2026-11-18 12:00:00' FAKETIME_DONT_FAKE_MONOTONIC=1 \
    LD_PRELOAD=/usr/lib/faketime/libfaketime.so.1 \
    gst-launch-1.0 -q filesrc location="$scratch/flash.raw" blocksize="$5" \
    ! rawvideoparse width=64 height=32 format="$6" framerate=24/1 \
    ! openjpegenc ! image/x-j2c ! mj2mux ! filesink location="$media/$1" >&2
}
gstreamer_jpeg2000 jpeg2000-444-8-flash-gstreamer.mj2 yuv444p yuv444p 128 $((64 * 32 * 3)) y444
gstreamer_jpeg2000 jpeg2000-rgb-8-flash-gstreamer.mj2 gbrp 0rgb 30 $((64 * 32 * 4)) xrgb

# The composition playlist of an IMF package and of a digital cinema package, which name their
# track files and hold no video.
composition_playlist() {
  log "$1"
  printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>' '<!-- Written by generate.sh -->' \
    "<CompositionPlaylist xmlns=\"$2\">" \
    '  <Id>urn:uuid:00000000-0000-4000-8000-000000000001</Id>' '</CompositionPlaylist>' \
    >"$media/$1"
}
composition_playlist composition-playlist-of-an-imf-package.xml \
  http://www.smpte-ra.org/schemas/2067-3/2016
composition_playlist composition-playlist-of-a-cinema-package.xml \
  http://www.smpte-ra.org/schemas/429-7/2006/CPL

# --- Transparency as a second coded picture -----------------------------------------------------
# libvpx codes the opacity of a yuva420p frame as a second picture. The Matroska writer puts it
# beside the frame as block addition 1, and the track says AlphaMode 1.
encode vp9-alpha.webm yuva420p 16x8 3 -vf "$bt709" -c:v libvpx-vp9 -lossless 1 -auto-alt-ref 0
encode vp8-alpha.webm yuva420p 16x8 3 -c:v libvpx -crf 10 -b:v 400k -auto-alt-ref 0
# The same block additions under a track that does not say AlphaMode. The tag with the value 0
# keeps the writer from stating it.
log vp9-alpha-not-stated.webm
ff -i "$media/vp9-alpha.webm" -map_metadata -1 -fflags +bitexact -c copy \
  -metadata:s:v alpha_mode=0 "$media/vp9-alpha-not-stated.webm"
# A track that says AlphaMode 1 over opaque pictures, with no block addition. FFmpeg writes that
# when it encodes a transparent WebM again and its own decoder has dropped the opacity.
encode vp9-alpha-stated-without-alpha.webm yuv420p 16x8 3 -vf "$bt709" \
  -c:v libvpx-vp9 -lossless 1 -metadata:s:v alpha_mode=1

# --- The other containers the decoder opens ---------------------------------------------------
# Every container on the list of docs/adr/0079-only-listed-containers-are-opened.md has a
# fixture, here or above. The comment at the end of a line is FFmpeg's name for the reader of
# that file.
encode mpeg2-program-stream.mpg yuv420p 64x32 9 -c:v mpeg2video -q:v 2 -f vob  # mpeg
encode mpeg4-bare.m4v yuv420p 64x32 3 -c:v mpeg4 -q:v 4 -f m4v                 # m4v
encode hevc-bare.hevc yuv420p 64x32 3 \
  -c:v libx265 -preset medium -x265-params "$x265_run:lossless=1" -f hevc  # hevc
encode av1-bare.obu yuv420p 64x32 3 "${av1[@]}" "${av1_at_25[@]}" -f obu       # obu
encode av1.ivf yuv420p 64x32 3 "${av1[@]}" -f ivf                              # ivf
encode h264.flv yuv420p 16x8 3 "${x264[@]}" -f flv                             # flv
encode wmv2.asf yuv420p 64x32 3 -c:v wmv2 -q:v 4 -f asf                        # asf
encode mpeg2.mxf yuv420p 64x32 3 -c:v mpeg2video -q:v 2 -f mxf                 # mxf
encode mpeg4.3gp yuv420p 64x32 3 -c:v mpeg4 -q:v 4 -f 3gp                      # mov
encode h264.m2ts yuv420p 64x32 9 -c:v libx264 -preset medium -crf 20 -f mpegts \
  -mpegts_m2ts_mode 1                                                           # mpegts
# DV holds only the picture sizes of its formats, so the test picture is scaled up to them: DV25
# PAL is 720 by 576 in 4:2:0, DVCPRO50 the same size in 4:2:2, and DVCPRO HD 1080 is 1280 by 1080
# in 4:2:2. A PAL DV25 frame is 144,000 bytes and the others are larger, so each file holds one
# frame.
for dv in dv25-pal:720x576:yuv420p dvcpro50-pal:720x576:yuv422p dvcprohd-1080:1280x1080:yuv422p; do
  IFS=: read -r name dv_size dv_format <<<"$dv"
  for container in mov avi; do
    encode "$name.$container" yuv420p 64x32 1 -vf "scale=${dv_size/x/:}:flags=bitexact" \
      -pix_fmt "$dv_format" -c:v dvvideo -f "$container"                        # mov, avi
  done
done
encode dv25-pal.dv yuv420p 64x32 1 -vf scale=720:576:flags=bitexact -pix_fmt yuv420p \
  -c:v dvvideo -f dv                                                            # dv
# DV25 NTSC is 720 by 480 in 4:1:1 at 30,000/1,001 frames per second: a frame is 120,000 bytes.
RATE=30000/1001 encode dv25-ntsc.dv yuv420p 64x32 1 -vf scale=720:480:flags=bitexact \
  -pix_fmt yuv411p -c:v dvvideo -f dv                                           # dv
encode theora.ogv yuv420p 64x32 3 -c:v libtheora -q:v 6 -f ogg                 # ogg
# The first picture three times. The Theora encoder writes the second and third as packets
# without data: each repeats the frame before.
encode theora-repeated-frames.ogv yuv420p 64x32 3 -vf loop=loop=2:size=1:start=0 \
  -c:v libtheora -q:v 6 -f ogg
# The second of three pictures twice: a packet without data lies between the second and the third.
encode theora-repeat-between-pictures.ogv yuv420p 64x32 4 -vf loop=loop=1:size=1:start=2 \
  -c:v libtheora -q:v 6 -f ogg
# Two Theora streams chained in one Ogg file: FFmpeg hands the headers of the second to the
# decoder as packets.
encode "$scratch/theora-bt601-625.ogv" yuv420p 64x32 3 -vf "$(tags tv bt470bg bt470bg bt470bg)" \
  -c:v libtheora -q:v 6 -f ogg
chained="$media/unproven-theora-header-in-the-packets.ogv"
log "${chained##*/}"
cat "$media/theora.ogv" "$scratch/theora-bt601-625.ogv" >"$chained"
# Single pictures. seizurecheck analyses no still images, and the decoder hands each out as one
# frame, so that its caller can tell.
encode still.png rgb24 16x8 1 -c:v png -f image2 -update 1                     # png_pipe
encode still.jpg yuv420p 64x32 1 -vf format=yuvj420p -c:v mjpeg -q:v 4 \
  -f image2 -update 1                                                          # jpeg_pipe
encode still.webp rgba 16x8 1 -c:v libwebp -lossless 1 -f image2 -update 1     # webp_pipe

# The same still PNG written twice. FFmpeg's png_pipe reader takes the second as a second
# frame; seizurecheck refuses it with the byte where the second PNG starts.
log still-written-twice.png
cat "$media/still.png" "$media/still.png" >"$media/still-written-twice.png"

# --- Timing -----------------------------------------------------------------------------------
# 30,000/1,001 frames per second in Matroska's millisecond time base: the stored times are
# rounded, and the decoder must give the exact ones.
RATE=30000/1001 encode h264-ntsc-1ms.mkv yuv420p 16x8 9 -vf "$bt709" "${x264[@]}" -bf 2
# The same rate in MP4, whose time base holds it exactly.
RATE=30000/1001 encode h264-ntsc.mp4 yuv420p 16x8 9 -vf "$bt709" "${x264[@]}" -bf 2
# Variable frame rate: frames at 0, 40, 120, 160 and 400 milliseconds.
encode h264-vfr.mkv yuv420p 16x8 5 \
  -vf "settb=1/1000,setpts='if(eq(N,0),0,if(eq(N,1),40,if(eq(N,2),120,if(eq(N,3),160,400))))',$bt709" \
  -fps_mode vfr "${x264[@]}" -bf 0
# A constant 25 frames per second with frame 5 missing: frames 0 to 8 of the source at 0, 40 ...
# 320 ms, and no frame at 200 ms. The stream states 25 frames per second, and the decoder reports
# nothing.
encode h264-missing-frame.mkv yuv420p 16x8 9 -vf "select='not(eq(n\,5))',$bt709" \
  -fps_mode passthrough "${x264[@]}" -bf 0
# Variable frame rate at the flash count: the whole picture turns black or white by frame
# number. Frames 2 to 7 at 100, 133, 183, 200, 250 and 300 ms, and frame 9 as many ms after
# frame 2 as the file name says, are seven transitions, each a change from the frame before at
# most 50 ms earlier. Frames 1 and 8 keep the black 33 ms before frames 2 and 9, and frame 10
# keeps the white until 2,100 ms. The source runs twice for the eleven frames. The encoder counts time in
# milliseconds, as the filter does; by default it counts frames of the source's 25 a second.
mapfile -t looped < <(printf '%s\n' -stream_loop 1; raw yuv420p 16x8)
first=100
for apart in 1000 999; do
  last=$((first + apart))
  file="vfr-seventh-transition-$apart-ms-after-the-first.mkv"
  log "$file"
  ff "${looped[@]}" -frames:v 11 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact \
    -vf "geq=lum='if(eq(N\\,0)+eq(N\\,1)+eq(N\\,3)+eq(N\\,5)+eq(N\\,7)+eq(N\\,8)\\,16\\,235)':cb=128:cr=128,settb=1/1000,setpts='if(eq(N,0),0,if(eq(N,1),$((first - 33)),if(eq(N,2),$first,if(eq(N,3),133,if(eq(N,4),183,if(eq(N,5),200,if(eq(N,6),250,if(eq(N,7),300,if(eq(N,8),$((last - 33)),if(eq(N,9),$last,2100))))))))))',$bt709" \
    -fps_mode passthrough -enc_time_base:v 1/1000 "${x264[@]}" -bf 0 "$media/$file"
done
# Two frames with the same time, which Matroska can store: 0, 33 and 33 milliseconds. The
# ffmpeg program counts the times of this stream in frames of 1001/30000 s, so the 34 ms the
# filter sets become frame 1 both times, which is 33 ms in the file.
RATE=30000/1001 encode time-repeats.mkv yuv420p 16x8 3 \
  -vf "settb=1/1000,setpts='if(eq(N,0),0,34)',$bt709" -fps_mode passthrough "${ffv1[@]}"
# A bare H.264 stream has no timestamp at all.
encode h264-no-timestamps.h264 yuv420p 16x8 9 -vf "$bt709" "${x264[@]}" -bf 2 -f h264
# An elementary stream states its frame rate in its headers or not at all, and FFmpeg's readers
# of elementary streams state 25 frames per second for every stream. These state other rates,
# or none.
RATE=30 encode h264-at-30.h264 yuv420p 16x8 3 -vf "$bt709" "${x264[@]}" -f h264
# The crop hides the flashing right half. Restore it with and without repeating the picture set.
log h264-crop-full.h264
ff -f lavfi -i "nullsrc=s=128x96:r=10:d=2,geq=lum='if(lt(X,64),16,if(mod(N,2),235,16))':cb=128:cr=128:i=nearest" \
   -c:v libx264 -threads 1 -preset medium -profile:v baseline -qp 10 -g 50 -bf 0 \
   -x264-params scenecut=0:ref=1:repeat-headers=1 -flags:v +bitexact -fflags +bitexact \
   -f h264 "$media/h264-crop-full.h264"
ff -f h264 -i "$media/h264-crop-full.h264" -c copy -bsf:v h264_metadata=crop_right=64 -f h264 "$scratch/flash-head.h264"
ff -f h264 -i "$media/h264-crop-full.h264" -c copy -bsf:v filter_units=remove_types=8 -f h264 "$scratch/flash-tail.h264"
log h264-crop-old.h264
cat "$scratch/flash-head.h264" "$scratch/flash-tail.h264" > "$media/h264-crop-old.h264"
log h264-crop-resent.h264
cat "$scratch/flash-head.h264" "$media/h264-crop-full.h264" > "$media/h264-crop-resent.h264"
elementary_x265=(-c:v libx265 -preset medium -f hevc)
RATE=50 encode hevc-at-50.hevc yuv420p 64x32 3 "${elementary_x265[@]}" \
  -x265-params "$x265_run:lossless=1"
RATE=50 encode hevc-without-a-frame-rate.hevc yuv420p 64x32 3 "${elementary_x265[@]}" \
  -x265-params "$x265_run:lossless=1:vui-timing-info=0"
# The parameter sets of one part state no rate, and those of the other part do.
for parts in \
  "hevc-without-a-frame-rate hevc-at-50 unproven-frame-rate-after-none" \
  "hevc-at-50 hevc-without-a-frame-rate unproven-no-frame-rate-after-one"; do
  read -r first_part last_part name <<<"$parts"
  log "$name.hevc"
  cat "$media/$first_part.hevc" "$media/$last_part.hevc" >"$media/$name.hevc"
done
mapfile -t av1_at_30 < <(RATE=30 av1_timing)
RATE=30 encode av1-at-30.obu yuv420p 64x32 3 "${av1[@]}" "${av1_at_30[@]}" -f obu
encode av1-without-a-frame-rate.obu yuv420p 64x32 3 "${av1[@]}" -f obu
# Xvid writes a fixed rate into the video object layer, FFmpeg's encoder a time resolution only.
RATE=30000/1001 encode mpeg4-at-30000-over-1001.m4v yuv420p 64x32 3 -c:v libxvid -f m4v
# Rates above 60 frames a second, from the file to the verdict. The whole picture turns black or
# white at two bursts of seven transitions. In the first, the seventh comes as many frames after
# the first as span one second at that rate, so the burst passes; in the second it comes one
# frame earlier, so it fails. At 100 frames a second the first six transitions are 16 frames
# apart and the seventh 100 frames after the first; at 120,000/1,001 and 120 they are 20 frames
# apart and the seventh 120 frames after the first. More than a second of still picture lies
# between the bursts. A frame time rounded to the millisecond of Matroska moves a transition, and
# with it the verdict or the times of the finding. The arguments are the rate, the rate as the
# file names give it, the frames between the first six transitions, the frames that span one
# second, and the files to write.
high_rate() {
  local rate=$1 name=$2 apart=$3 second=$4
  shift 4
  local first=10 changes=() burst start step
  for burst in 0 1; do
    start=$((first + burst * (2 * second + 10)))
    for step in 0 1 2 3 4 5; do
      changes+=("$((start + step * apart))")
    done
    changes+=("$((start + second - burst))")
  done
  local frames=$((changes[13] + 30)) state="" change file encoder
  for change in "${changes[@]}"; do
    state+="${state:++}gte(N\\,$change)"
  done
  for file in "$@"; do
    case "$file" in
      # FFmpeg's MXF writer indexes a picture by its distance to the key frame before it, and
      # refuses one more than 128 frames away, which x264's groups of 250 pictures come to.
      *.mxf) encoder=("${x264[@]}" -g 120) ;;
      h264-*) encoder=("${x264[@]}") ;;
      hevc-*) encoder=(-c:v libx265 -preset medium -x265-params "$x265_run:lossless=1") ;;
      prores-*) encoder=(-c:v prores_ks -profile:v proxy -pix_fmt yuv422p10le) ;;
    esac
    log "$file"
    ff -f lavfi -i "color=s=64x36:r=$rate" -frames:v "$frames" -an -threads 1 \
      -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
      -vf "format=yuv420p,geq=lum='if(mod($state\\,2)\\,235\\,16)':cb=128:cr=128,$bt709" \
      "${encoder[@]}" "$media/$file"
  done
}
high_rate_files() {
  printf '%s\n' "h264-bursts-at-$1.mp4" "h264-bursts-at-$1.mkv" "hevc-bursts-at-$1.mp4" \
    "hevc-bursts-at-$1.mkv" "prores-bursts-at-$1.mov"
}
mapfile -t files < <(high_rate_files 100)
high_rate 100 100 16 100 "${files[@]}"
mapfile -t files < <(high_rate_files 120000-over-1001)
high_rate 120000/1001 120000-over-1001 20 120 "${files[@]}"
mapfile -t files < <(high_rate_files 120)
high_rate 120 120 20 120 "${files[@]}"
# One in MXF, whose edit rate states the rate exactly. Each frame takes about 1 KB there.
high_rate 120000/1001 120000-over-1001 20 120 h264-bursts-at-120000-over-1001.mxf


# --- Animated images --------------------------------------------------------------------------
# The palette source has transparent pixels, which GIF keeps.
RATE=10 encode gif-transparent.gif pal8 16x8 3 -c:v gif -loop 0
# One picture: nothing changes when it loops.
RATE=10 encode gif-one-frame.gif pal8 16x8 1 -c:v gif -loop 0
# Without a NETSCAPE2.0 extension a GIF plays once; one that stores 2 plays three times.
RATE=10 encode gif-plays-once.gif pal8 16x8 3 -c:v gif -loop -1
RATE=10 encode gif-plays-three-times.gif pal8 16x8 3 -c:v gif -loop 2
RATE=10 encode apng-rgb-8.apng rgb24 16x8 3 -f apng -plays 0
RATE=10 encode apng-rgb-16.apng rgb48be 16x8 3 -f apng -plays 0
RATE=10 encode apng-rgba-8.apng rgba 16x8 3 -f apng -plays 0
RATE=10 encode apng-gray-8.apng gray 16x8 3 -f apng -plays 0
# No container holds 16-bit grey with opacity as raw video. PNG stores it high byte first.
RATE=10 encode apng-graya-16.apng ya16be 16x8 3 -f apng -plays 0
# 31 frames with a delay of 1/30 s each, which FFmpeg reads as 3,333 ticks of 1/100,000 s:
# frame 30 starts at exactly 1 s, where FFmpeg puts it at 0.9999 s.
mapfile -t four_times < <(printf '%s\n' -stream_loop 3; raw rgb24 16x8 30)
log apng-delays-of-a-thirtieth.apng
ff "${four_times[@]}" -frames:v 31 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -f apng -plays 0 "$media/apng-delays-of-a-thirtieth.apng"
RATE=10 encode webp-rgba.webp rgba 16x8 3 -c:v libwebp_anim -lossless 1 -loop 0
# An AVIF image sequence. The file also holds its first picture as a still image, in a
# stream of its own.
RATE=10 encode avif-444-8.avif yuv444p 64x32 3 -vf "$bt709" \
  -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif
# Images without colour information that change between black and a grey at 0.361 of the range, 10
# times a second. The change is 21.4 cd/m2 on the sRGB curve and 17.3 cd/m2 on a BT.1886 display, on
# both sides of the limit of 20 cd/m2. A lossy WebP and an AVIF store Y'CbCr, a lossless WebP R'G'B'.
# The grey of the darker AVIF, at 0.345, changes by 19.5 cd/m2 on the sRGB curve and by 21.4 cd/m2 in the
# table that Ofcom gives for television.
untagged_flash() {
  local file=$1 format=$2 level=$3
  shift 3
  log "$file"
  ff -f lavfi -i color=s=64x64:r=10 -frames:v 20 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -vf "format=$format,geq=$level,setparams=color_primaries=unknown:color_trc=unknown" \
    "$@" "$media/$file"
}
untagged_flash untagged-flash-lossy.webp yuv420p "lum='if(mod(N\\,2)\\,95\\,16)':cb=128:cr=128" \
  -c:v libwebp_anim -quality 90 -loop 0
grey='if(mod(N\,2)\,92\,0)'
untagged_flash untagged-flash-lossless.webp rgba "r='$grey':g='$grey':b='$grey':a=255" \
  -c:v libwebp_anim -lossless 1 -loop 0
untagged_flash untagged-flash.avif yuv444p "lum='if(mod(N\\,2)\\,92\\,0)':cb=128:cr=128,setparams=range=pc:colorspace=unknown" \
  -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif
untagged_flash untagged-darker-flash.avif yuv444p "lum='if(mod(N\\,2)\\,88\\,0)':cb=128:cr=128,setparams=range=pc:colorspace=unknown" \
  -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif
# Delays of 10 ms, which browsers show for 100 ms, and of 20 ms, which they keep. Why:
# docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md.
for rate in 100 50; do
  delay=$((1000 / rate))
  RATE=$rate encode "gif-delays-of-$delay-ms.gif" pal8 16x8 3 -c:v gif -loop 0
  RATE=$rate encode "apng-delays-of-$delay-ms.apng" rgb24 16x8 3 -f apng -plays 0
  RATE=$rate encode "webp-delays-of-$delay-ms.webp" rgba 16x8 3 -c:v libwebp_anim -lossless 1 \
    -loop 0
  RATE=$rate encode "avif-delays-of-$delay-ms.avif" yuv444p 64x32 3 -vf "$bt709" \
    -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif
done
# An AVIF sequence whose frames last 1/10,000 s each, as the fuzzer found one: repeated as they
# are, the 5 s after the first pass would take 16,666 passes.
RATE=10000 encode avif-delays-of-a-ten-thousandth.avif yuv444p 64x32 3 -vf "$bt709" \
  -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif
# Delays on the limits: browsers show 10.5 ms in an APNG and 10 ms in an AVIF sequence for
# 100 ms, and keep 11 ms in an APNG or a WebP and 10.01 ms in an AVIF sequence.
RATE=2000/21 encode apng-delays-of-10.5-ms.apng rgb24 16x8 3 -f apng -plays 0
RATE=1000/11 encode apng-delays-of-11-ms.apng rgb24 16x8 3 -f apng -plays 0
RATE=1000/11 encode webp-delays-of-11-ms.webp rgba 16x8 3 -c:v libwebp_anim -lossless 1 -loop 0
RATE=100000/1001 encode avif-delays-of-10.01-ms.avif yuv444p 64x32 3 -vf "$bt709" \
  -c:v libaom-av1 -cpu-used 8 -aom-params lossless=1 -f avif

# --- What a file says about its geometry and its streams --------------------------------------
# Pixels one and a third as wide as high, and a display matrix that turns the picture.
encode "$scratch/sar.mp4" yuv420p 16x8 3 -vf "setsar=4/3,$bt709" "${x264[@]}"
log h264-rotated-90-sar-4-3.mp4
ff -display_rotation 90 -i "$scratch/sar.mp4" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-rotated-90-sar-4-3.mp4"
# Stripes for the pattern rules in pixels that are not square, each next to the same stripes in
# square pixels: fine stripes of HDV, 1440 by 1080 pixels of 4:3 with two columns light and one
# dark, and coarse stripes of 720 by 480 pixels of 10:11, 44 columns light and 44 dark. FFV1 in
# NUT, which states the pixel shape exactly. Then grey pixels of 5:1, which stretch the picture
# more than seizurecheck does, and an animated PNG whose pHYs chunk states pixels that are not
# square (ADR 0436).
shaped() {
  local name=$1 size=$2 shape=$3 luma=$4
  shift 4
  log "$name"
  ff -f lavfi -i "color=s=$size:r=4:d=1.25,format=yuv420p,geq=lum='$luma':cb=128:cr=128" \
    -frames:v 5 -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
    -vf "setsar=$shape" "$@" "$media/$name"
}
for shape in 4:3 1:1; do
  shaped "fine-stripes-of-pixels-${shape/:/-}.nut" 1440x1080 "${shape/:/\/}" \
    'if(eq(mod(X\,3)\,2)\,16\,235)' "${ffv1[@]}" -f nut
done
# The same stripes of HDV with the first or the second column of each three dark, which FFV1 stores in 1 MB.
shaped fine-stripes-of-pixels-4-3-first-column-dark.mp4 1440x1080 4/3 \
  'if(eq(mod(X\,3)\,0)\,16\,235)' "${x264[@]}"
shaped fine-stripes-of-pixels-4-3-second-column-dark.mp4 1440x1080 4/3 \
  'if(eq(mod(X\,3)\,1)\,16\,235)' "${x264[@]}"
# Fine stripes that slant: three light and three dark ones in every ten pixels of a row.
shaped fine-slanted-stripes-of-pixels-4-3.mp4 360x270 4/3 \
  'if(lt(mod(3*X+Y\,10)\,5)\,235\,16)' "${x264[@]}"
for shape in 10:11 1:1; do
  shaped "coarse-stripes-of-pixels-${shape/:/-}.nut" 720x480 "${shape/:/\/}" \
    'if(lt(mod(X\,88)\,44)\,235\,16)' "${ffv1[@]}" -f nut
done
shaped grey-pixels-5-1.nut 16x16 5/1 128 "${ffv1[@]}" -f nut
shaped apng-pixels-not-square.apng 16x16 2/1 128 -pix_fmt rgb24 -f apng -plays 0
# A display matrix for each of the seven ways to turn or mirror a picture, on the test picture in
# 4:4:4, and next to each the picture as the ffmpeg program shows it: it turns and mirrors a
# picture as the matrix asks. A turn by 45 degrees, which no player shows without resampling,
# and one by 89.6 degrees, which the ffmpeg program shows turned by 90.
encode "$scratch/to-turn.mp4" yuv444p 16x8 3 -vf "$bt709" "${x264[@]}"
for rotation in 0 90 180 270; do
  for mirror in "" hflip; do
    if [ "$rotation$mirror" = 0 ]; then
      continue
    fi
    turned="display-rotation-$rotation${mirror:+-$mirror}"
    display_flags=(-display_rotation "$rotation")
    if [ -n "$mirror" ]; then
      display_flags+=(-display_hflip)
    fi
    log "$turned.mp4"
    ff "${display_flags[@]}" -i "$scratch/to-turn.mp4" -c copy -map_metadata -1 -fflags +bitexact \
      "$media/$turned.mp4"
    log "$turned-autorotated.mkv"
    ff -i "$media/$turned.mp4" -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
      "${ffv1[@]}" "$media/$turned-autorotated.mkv"
  done
done
log display-rotation-45.mp4
ff -display_rotation 45 -i "$scratch/to-turn.mp4" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/display-rotation-45.mp4"
log display-rotation-89.6.mp4
ff -display_rotation 89.6 -i "$scratch/to-turn.mp4" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/display-rotation-89.6.mp4"
# Phone video: grey pictures 540 by 960 as shown, 1.2 s at 25 a second, stored upright and stored
# on their side, 960 by 540 with a display matrix that turns them back by 90 degrees
# counter-clockwise, in MP4 and MOV. A block of 120 by 120 pixels that turns black and white
# every two frames, horizontal stripes of 1 white and 1 black row, and vertical stripes of 35
# white and 35 black columns.
portrait() {
  # The name, then the luma of a sample of the picture as shown from X, Y and N.
  local shown="format=yuv420p,geq=lum='$2':cb=128:cr=128,$bt709"
  log "portrait-$1-stored-upright.mp4"
  ff -f lavfi -i color=black:size=540x960:rate=25 -frames:v 30 -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact -vf "$shown" "${x264[@]}" \
    "$media/portrait-$1-stored-upright.mp4"
  ff -f lavfi -i color=black:size=540x960:rate=25 -frames:v 30 -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact -vf "$shown,transpose=clock" "${x264[@]}" \
    "$scratch/portrait-$1-on-its-side.mp4"
  local container
  for container in mp4 mov; do
    log "portrait-$1-stored-on-its-side.$container"
    ff -display_rotation 90 -i "$scratch/portrait-$1-on-its-side.mp4" -c copy -map_metadata -1 \
      -fflags +bitexact "$media/portrait-$1-stored-on-its-side.$container"
  done
  # The same turn stated in the first picture of the H.264 stream, in a display orientation
  # message, and in no display matrix.
  log "portrait-$1-stored-on-its-side-with-a-display-orientation.mp4"
  ff -i "$scratch/portrait-$1-on-its-side.mp4" -c copy -map_metadata -1 -fflags +bitexact \
    -bsf:v h264_metadata=display_orientation=insert:rotate=90 \
    "$media/portrait-$1-stored-on-its-side-with-a-display-orientation.mp4"
}
portrait flash 'if(between(X\,60\,179)*between(Y\,100\,219)*not(mod(floor(N/2)\,2))\,235\,16)'
portrait fine-stripes 'if(mod(Y\,2)\,16\,235)'
portrait coarse-stripes 'if(lt(mod(X\,70)\,35)\,235\,16)'
# Two video streams: the first is 16 by 8, the second 64 by 32 and marked as the default.
log two-video-streams.mkv
mapfile -t first < <(raw yuv420p 16x8)
mapfile -t second < <(raw yuv420p 64x32)
ff "${first[@]}" "${second[@]}" -map 0:v -map 1:v -frames:v 3 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact "${ffv1[@]}" \
  -disposition:v:0 0 -disposition:v:1 default "$media/two-video-streams.mkv"
# Two video streams of the default disposition: the first has larger pictures that flash, the second is
# gray.
log two-video-streams-the-larger-one-flashes.mov
ff -f lavfi -i "color=c=black:s=128x64:r=10:d=3,drawbox=c=white:t=fill:enable='mod(n\\,2)'" \
  -f lavfi -i "color=c=gray:s=64x32:r=5:d=3" -map 0:v -map 1:v -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact -vf setsar=1 -c:v:0 mjpeg -pix_fmt:v:0 yuvj420p \
  -c:v:1 mjpeg -pix_fmt:v:1 yuvj420p -disposition:v default \
  "$media/two-video-streams-the-larger-one-flashes.mov"
# A video of 64 by 32 pixels with cover art of 256 by 128.
log cover-art-larger-than-the-video.mp4
ff -f lavfi -i "testsrc2=s=64x32:r=25:d=0.12" -f lavfi -i "color=c=gray:s=256x128:r=25:d=0.04" -map 0:v -map 1:v \
  -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -vf setsar=1 -c:v:0 mjpeg -pix_fmt:v:0 yuvj420p -c:v:1 png -pix_fmt:v:1 rgb24 \
  -disposition:v:1 attached_pic "$media/cover-art-larger-than-the-video.mp4"
# VC-2, which FFmpeg reads with its Dirac decoder.
log vc2.mkv
ff -f lavfi -i "testsrc2=s=128x64:r=25" -frames:v 3 -an -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact -vf setsar=1 -c:v vc2 -strict -1 -b:v 5M -pix_fmt yuv420p \
  "$media/vc2.mkv"
log vc2.ts
ff -i "$media/vc2.mkv" -c copy -map_metadata -1 -fflags +bitexact "$media/vc2.ts"

# Small pictures, then ones of 4096 by 2176 pixels, more than fit in the memory of a small run. B-frames keep
# the last small pictures in the decoder until it reads the first large one.
log h264-grows-to-4096-by-2176.h264
for size in 128x68 4096x2176; do
  ff -f lavfi -i "color=c=gray:s=$size:r=25:d=0.6,format=yuv420p" -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -c:v libx264 -preset ultrafast -bf 3 -threads 1 "$media/part-$size.h264"
done
cat "$media/part-128x68.h264" "$media/part-4096x2176.h264" > "$media/h264-grows-to-4096-by-2176.h264"
rm "$media/part-128x68.h264" "$media/part-4096x2176.h264"
# A picture attached to an audio file, as cover art is, and no video.
log attached-picture-only.m4a
mapfile -t picture < <(raw rgb24 16x8)
ff -f lavfi -i anullsrc=sample_rate=8000:channel_layout=mono:duration=0.2 "${picture[@]}" \
  -map 0:a -map 1:v -frames:v 1 -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:a +bitexact -flags:v +bitexact -c:a aac -b:a 8k -c:v png \
  -disposition:v attached_pic "$media/attached-picture-only.m4a"
# The picture size changes after three frames: two bare MPEG-2 streams, one after the other.
encode "$scratch/large.m2v" yuv420p 64x32 3 -c:v mpeg2video -b:v 600k -f mpeg2video
encode "$scratch/small.m2v" yuv420p 16x8 3 -c:v mpeg2video -b:v 600k -f mpeg2video
log size-changes.m2v
cat "$scratch/large.m2v" "$scratch/small.m2v" >"$media/size-changes.m2v"
# The same with the pixel format, with the colour tags and with the field order. The joins that
# change the size, the pixel format or the colour tags repeat the sequence header with other
# values, which the decoder refuses before FFmpeg reads them, and frames in another field order
# are counted.
encode "$scratch/422.m2v" yuv422p 16x8 3 -c:v mpeg2video -b:v 600k -f mpeg2video
log pixel-format-changes.m2v
cat "$scratch/small.m2v" "$scratch/422.m2v" >"$media/pixel-format-changes.m2v"
# Rewrites the colour tags of a bare MPEG-2 stream. Arguments: source, output, then the
# numbers of the primaries, the transfer function and the matrix.
retagged() {
  ff -i "$1" -c copy -fflags +bitexact -f mpeg2video \
    -bsf:v "mpeg2_metadata=colour_primaries=$3:transfer_characteristics=$4:matrix_coefficients=$5" \
    "$2"
}
retagged "$scratch/small.m2v" "$scratch/bt709.m2v" 1 1 1
log colour-changes.m2v
cat "$scratch/small.m2v" "$scratch/bt709.m2v" >"$media/colour-changes.m2v"
encode "$scratch/tff.m2v" yuv420p 64x32 3 -vf setfield=tff \
  -c:v mpeg2video -flags:v +ilme+ildct+bitexact -q:v 2 -f mpeg2video
encode "$scratch/bff.m2v" yuv420p 64x32 3 -vf setfield=bff \
  -c:v mpeg2video -flags:v +ilme+ildct+bitexact -q:v 2 -f mpeg2video
log field-order-changes.m2v
cat "$scratch/tff.m2v" "$scratch/bff.m2v" >"$media/field-order-changes.m2v"
# The size and the pixel format change the same way in H.264, which FFmpeg decodes to frames
# that show the change, for the check of each frame against the first. The colour tags go from
# one stated set to another, which the decoder reads.
encode "$scratch/large.h264" yuv420p 64x32 3 "${x264[@]}" -f h264
encode "$scratch/small.h264" yuv420p 16x8 3 "${x264[@]}" -f h264
encode "$scratch/422.h264" yuv422p 16x8 3 "${x264[@]}" -f h264
encode "$scratch/bt709.h264" yuv420p 16x8 3 -vf "$bt709" "${x264[@]}" -f h264
encode "$scratch/bt601.h264" yuv420p 16x8 3 -vf "$(tags tv smpte170m smpte170m smpte170m)" \
  "${x264[@]}" -f h264
for parts in "large small size-changes" "small 422 pixel-format-changes" \
  "bt709 bt601 colour-changes"; do
  read -r first_part last_part name <<<"$parts"
  log "$name.h264"
  cat "$scratch/$first_part.h264" "$scratch/$last_part.h264" >"$media/$name.h264"
done
# Matroska states the colours of the first part for the whole video. FFmpeg looks at so few bytes that it
# finds those of the first part alone.
log colour-changes-under-container-colours.mkv
ff -probesize 1000 -fflags +genpts -i "$media/colour-changes.h264" -map_metadata -1 -c copy -fflags +bitexact \
  "$media/colour-changes-under-container-colours.mkv"
# The picture size changes partway, as in the recording of a live stream whose quality is switched. The
# whole picture changes between black and grey in each frame, at 10 frames a second, so four frames of
# one size have three transitions, which every rule set passes, and eight frames have seven, which
# every rule set fails.
flashes="if(mod(N\\,2)\\,180\\,16)"
# Encodes four frames. Arguments: output file, size, luma, more filters, then the options.
part_of_a_size() {
  ff -f lavfi -i "color=s=$2:r=10" -frames:v 4 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -vf "format=yuv420p,geq=lum='$3':cb=128:cr=128$4" "${@:5}" "$1"
}
vp8=(-c:v libvpx -crf 10 -b:v 400k)
part_of_a_size "$scratch/small.webm" 64x48 "$flashes" "" "${vp8[@]}"
part_of_a_size "$scratch/large.webm" 96x72 "$flashes" "" "${vp8[@]}"
part_of_a_size "$scratch/largest.webm" 128x96 "$flashes" "" "${vp8[@]}"
part_of_a_size "$scratch/wide.webm" 96x64 "$flashes" "" "${vp8[@]}"
for width in 200 202 204; do
  part_of_a_size "$scratch/$width.webm" "${width}x100" "$flashes" "" "${vp8[@]}"
done
for parts in "vp8-picture-grows-partway small large" "vp8-picture-shrinks-partway large small" \
  "vp8-picture-grows-twice small large largest" "vp8-picture-changes-shape-partway small wide" \
  "vp8-picture-widens-twice 200 202 204"; do
  read -r name parts <<<"$parts"
  log "$name.webm"
  for part in $parts; do
    printf "file '%s'\n" "$scratch/$part.webm"
  done >"$scratch/parts.txt"
  ff -f concat -safe 0 -i "$scratch/parts.txt" -c copy -map_metadata -1 -fflags +bitexact \
    "$media/$name.webm"
done
# A track that says it is interlaced, although its pictures do not.
log vp8-interlaced-track-picture-grows-partway.mkv
ff -i "$media/vp8-picture-grows-partway.webm" -c copy -field_order tt -map_metadata -1 \
  -fflags +bitexact "$media/vp8-interlaced-track-picture-grows-partway.mkv"
# The same in interlaced H.264, and in H.264 without colour tags from 480 to 720 lines, where the height
# decides the colours. Then columns that are black and white in turn, one pixel wide, without loss.
interlaced=(-c:v libx264 -preset medium -qp 0 -flags:v +ilme+ildct+bitexact -x264-params tff=1 -f h264)
part_of_a_size "$scratch/interlaced-small" 64x64 "$flashes" ",setfield=tff" "${interlaced[@]}"
part_of_a_size "$scratch/interlaced-large" 96x96 "$flashes" ",setfield=tff" "${interlaced[@]}"
part_of_a_size "$scratch/sd" 32x480 "$flashes" "" "${x264[@]}" -f h264
part_of_a_size "$scratch/hd" 48x720 "$flashes" "" "${x264[@]}" -f h264
columns="if(mod(X\\,2)\\,235\\,16)"
part_of_a_size "$scratch/columns-small" 64x48 "$columns" "" "${x264[@]}" -f h264
part_of_a_size "$scratch/columns-large" 96x72 "$columns" "" "${x264[@]}" -f h264
for parts in "h264-interlaced-picture-grows-partway.h264 interlaced-small interlaced-large" \
  "h264-untagged-picture-grows-to-hd.h264 sd hd" \
  "h264-untagged-picture-changes-shape-from-hd.h264 hd columns-small" \
  "h264-columns-shrink-partway.h264 columns-large columns-small"; do
  read -r name first_part last_part <<<"$parts"
  log "$name"
  cat "$scratch/$first_part" "$scratch/$last_part" >"$media/$name"
done
# Motion JPEG whose larger pictures state in their headers that their pixels are not square. Nothing
# before them states a shape, and neither does the container.
jpeg=(-pix_fmt yuvj420p -c:v mjpeg -q:v 2 -f mjpeg)
part_of_a_size "$scratch/no-shape" 64x48 "$flashes" ",setsar=0" "${jpeg[@]}"
part_of_a_size "$scratch/not-square" 96x72 "$flashes" ",setsar=2/1" "${jpeg[@]}"
cat "$scratch/no-shape" "$scratch/not-square" >"$scratch/pictures.mjpeg"
log mjpeg-larger-pictures-with-a-pixel-shape.mkv
ff -r 10 -i "$scratch/pictures.mjpeg" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/mjpeg-larger-pictures-with-a-pixel-shape.mkv"
# The same with the larger pictures first. In the first three files the fifth to the eighth picture are as
# large as those before them, and state another pixel shape (the first two) or are interlaced (the third).
# The last four pictures of the second file keep that pixel shape.
part_of_a_size "$scratch/square" 96x72 "$flashes" ",setsar=1/1" "${x264[@]}" -f h264
part_of_a_size "$scratch/wider" 96x72 "$flashes" ",setsar=4/3" "${x264[@]}" -f h264
part_of_a_size "$scratch/square-small" 64x48 "$flashes" ",setsar=1/1" "${x264[@]}" -f h264
part_of_a_size "$scratch/wider-small" 64x48 "$flashes" ",setsar=4/3" "${x264[@]}" -f h264
part_of_a_size "$scratch/progressive" 96x96 "$flashes" "" "${x264[@]}" -f h264
part_of_a_size "$scratch/progressive-small" 64x64 "$flashes" "" "${x264[@]}" -f h264
part_of_a_size "$scratch/no-shape-large" 96x72 "$flashes" ",setsar=0" "${jpeg[@]}"
log h264-pixel-shape-changes-before-smaller-pictures.h264
cat "$scratch/square" "$scratch/wider" "$scratch/square-small" \
  >"$media/h264-pixel-shape-changes-before-smaller-pictures.h264"
log h264-pixel-shape-changes-and-stays-in-smaller-pictures.h264
cat "$scratch/square" "$scratch/wider" "$scratch/wider-small" \
  >"$media/h264-pixel-shape-changes-and-stays-in-smaller-pictures.h264"
# The key frame of the last four pictures does not repeat the header, so a seek to it passes over the header.
log h264-pixel-shape-in-a-header-that-is-not-repeated.flv
ff -f h264 -i "$scratch/square" -c copy -bsf:v 'filter_units=remove_types=7|8' -f h264 "$scratch/no-header"
cat "$scratch/wider" "$scratch/square" "$scratch/no-header" >"$scratch/pictures.h264"
ff -r 10 -f h264 -i "$scratch/pictures.h264" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-pixel-shape-in-a-header-that-is-not-repeated.flv"
# The same with a header that crops the pictures to a quarter, which flashes from the 32nd of the last ones on.
flash_in_a_quarter="if(lt(X\\,64)*lt(Y\\,48)\\,if(gte(N\\,30)*mod(N\\,2)\\,200\\,16)\\,100)"
part_of_a_size "$scratch/whole" 128x96 "$flash_in_a_quarter" ",setsar=1/1,$bt709" "${x264[@]}" -frames:v 54 -f h264
part_of_a_size "$scratch/first-four" 128x96 "$flash_in_a_quarter" ",setsar=1/1,$bt709" "${x264[@]}" -f h264
log h264-crop-in-a-header-that-is-not-repeated.flv
ff -f h264 -i "$scratch/first-four" -c copy -bsf:v h264_metadata=crop_right=64:crop_bottom=48 -f h264 "$scratch/cropped"
ff -f h264 -i "$scratch/whole" -c copy -bsf:v 'filter_units=remove_types=7|8' -f h264 "$scratch/no-header"
cat "$scratch/first-four" "$scratch/cropped" "$scratch/no-header" >"$scratch/pictures.h264"
ff -r 10 -f h264 -i "$scratch/pictures.h264" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-crop-in-a-header-that-is-not-repeated.flv"
# The same with a crop that moves from the right half of the picture, which never changes, to the left half.
log h264-moved-crop-in-a-header-that-is-not-repeated.flv
ff -f h264 -i "$scratch/first-four" -c copy -bsf:v h264_metadata=crop_left=64 -f h264 "$scratch/right-half"
ff -f h264 -i "$scratch/first-four" -c copy -bsf:v h264_metadata=crop_right=64 -f h264 "$scratch/left-half"
cat "$scratch/right-half" "$scratch/left-half" "$scratch/no-header" >"$scratch/pictures.h264"
ff -r 10 -f h264 -i "$scratch/pictures.h264" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-moved-crop-in-a-header-that-is-not-repeated.flv"
log h264-interlaced-pictures-before-smaller-ones.h264
cat "$scratch/progressive" "$scratch/interlaced-large" "$scratch/progressive-small" \
  >"$media/h264-interlaced-pictures-before-smaller-ones.h264"
log mjpeg-pixel-shape-before-smaller-pictures.mkv
cat "$scratch/no-shape-large" "$scratch/not-square" "$scratch/no-shape" >"$scratch/pictures.mjpeg"
ff -r 10 -i "$scratch/pictures.mjpeg" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/mjpeg-pixel-shape-before-smaller-pictures.mkv"
part_of_a_size "$scratch/no-shape-square" 48x48 "$flashes" ",setsar=0" "${jpeg[@]}"
log mjpeg-pixel-shape-before-another-shape.mkv
cat "$scratch/no-shape-large" "$scratch/not-square" "$scratch/no-shape-square" >"$scratch/pictures.mjpeg"
ff -r 10 -i "$scratch/pictures.mjpeg" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/mjpeg-pixel-shape-before-another-shape.mkv"
# A second of columns that are black and white in turn, one pixel wide, and then a second of larger grey
# pictures whose pixels are not square, without loss.
second=("${x264[@]}" -frames:v 10 -f h264)
part_of_a_size "$scratch/480x270" 480x270 "$columns" ",setsar=1/1,$bt709" "${second[@]}"
part_of_a_size "$scratch/640x540" 640x540 128 ",setsar=3/2,$bt709" "${second[@]}"
part_of_a_size "$scratch/360x270" 360x270 "$columns" ",setsar=4/3,$bt709" "${second[@]}"
part_of_a_size "$scratch/480x360" 480x360 128 ",setsar=4/3,$bt709" "${second[@]}"
for parts in "480x270 640x540" "360x270 480x360"; do
  read -r first_part last_part <<<"$parts"
  log "h264-columns-of-$first_part-before-$last_part.h264"
  cat "$scratch/$first_part" "$scratch/$last_part" \
    >"$media/h264-columns-of-$first_part-before-$last_part.h264"
done
# A flash in every second line of the top 60 % of the picture, 30 % of it: in the rows of 1280 by 720 pixels
# before larger black pictures, and in columns of pixels of 3:2.
two_seconds=("${x264[@]}" -frames:v 20 -f h264)
every_second="*gt(H*0.6\\,Y)*mod(N\\,2)\\,200\\,16)"
part_of_a_size "$scratch/rows" 1280x720 "if(not(mod(Y\\,2))$every_second" ",setsar=1/1,$bt709" \
  "${two_seconds[@]}"
part_of_a_size "$scratch/black" 1920x1080 16 ",setsar=1/1,$bt709" "${x264[@]}" -frames:v 5 -f h264
log h264-flash-in-every-second-row-before-larger-pictures.h264
cat "$scratch/rows" "$scratch/black" \
  >"$media/h264-flash-in-every-second-row-before-larger-pictures.h264"
log h264-flash-in-every-second-column-of-pixels-3-2.h264
part_of_a_size "$media/h264-flash-in-every-second-column-of-pixels-3-2.h264" 1280x1080 \
  "if(not(mod(X\\,2))$every_second" ",setsar=3/2,$bt709" "${two_seconds[@]}"
# Still stripes that slant by one pixel from row to row, one pixel light and eleven dark, before larger
# black pictures.
part_of_a_size "$scratch/slanted" 320x180 "if(mod(X+Y\\,12)\\,16\\,235)" ",setsar=1/1,$bt709" "${second[@]}"
part_of_a_size "$scratch/black" 480x270 16 ",setsar=1/1,$bt709" "${second[@]}"
log h264-slanted-stripes-before-larger-pictures.h264
cat "$scratch/slanted" "$scratch/black" >"$media/h264-slanted-stripes-before-larger-pictures.h264"
# Parts of videos whose picture changes shape, which the tests join: flashes in a portrait picture, in a
# block of 13 % and of 3 % of the width of the screen, in the top 30 %, and in 97 by 79 and 105 by 73
# pixels, just under and just over a quarter of the window of WCAG, and a black landscape picture.
flashing="*mod(N\\,2)\\,200\\,16)"
for part in "block lt(abs(X-180)\\,65)*lt(abs(Y-320)\\,65)" \
  "small-block lt(abs(X-180)\\,30)*lt(abs(Y-320)\\,30)" "top-part lt(Y\\,H*0.3)" \
  "block-of-7663-pixels between(X\\,100\\,196)*between(Y\\,200\\,278)" \
  "block-of-7665-pixels between(X\\,100\\,204)*between(Y\\,200\\,272)"; do
  read -r name where <<<"$part"
  log "h264-portrait-with-a-flash-in-its-$name.h264"
  part_of_a_size "$media/h264-portrait-with-a-flash-in-its-$name.h264" 360x640 "if($where$flashing" \
    ",setsar=1/1,$bt709" "${two_seconds[@]}"
done
log h264-landscape-black.h264
part_of_a_size "$media/h264-landscape-black.h264" 640x360 16 ",setsar=1/1,$bt709" "${two_seconds[@]}"
# Parts of videos whose colours change, which the tests join: flashes between black and grey, a flash of a red
# that is saturated in the primaries of 525 lines and not in those of BT.709, one of a red for which it is the
# other way round, with 1.5 seconds without a change on either side, and still pictures. Each red has the luminance of
# the blue or green next to it.
# Arguments: output file, tags, luma, Cb, Cr, how many frames.
part_in_colours() {
  log "$1"
  ff -f lavfi -i "color=s=64x48:r=10" -frames:v "$6" -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -vf "format=yuv444p,geq=lum='$3':cb='$4':cr='$5',setsar=1/1,$2" "${x264[@]}" \
    -f h264 "$media/$1"
}
bt601="$(tags tv smpte170m smpte170m smpte170m)"
odd="if(mod(N\\,2)"
between="if(between(N\\,15\\,34)*mod(N\\,2)"
log h264-bt601-landscape-black.h264
part_of_a_size "$media/h264-bt601-landscape-black.h264" 640x360 16 ",setsar=1/1,$bt601" "${two_seconds[@]}"
part_in_colours h264-bt601-flash-of-grey.h264 "$bt601" "$flashes" 128 128 4
part_in_colours h264-bt709-flash-of-grey.h264 "$bt709" "$flashes" 128 128 4
part_in_colours h264-bt601-flash-of-red.h264 "$bt601" "$odd\\,108\\,98)" "$odd\\,128\\,120)" "$odd\\,194\\,82)" 20
part_in_colours h264-bt709-flash-of-red-between-stills.h264 "$bt709" "$between\\,111\\,121)" \
  "$between\\,128\\,168)" "$between\\,191\\,88)" 50
part_in_colours h264-bt601-still.h264 "$bt601" 98 120 82 20
part_in_colours h264-bt709-still.h264 "$bt709" 121 168 88 20
part_in_colours h264-bt2020-pq-still.h264 "$(tags tv bt2020 smpte2084 bt2020nc)" 98 128 128 4
# MPEG-2 stores each colour tag in a whole byte, and 200 is a number no standard gives a
# meaning. The decoder must refuse it by that number.
log mpeg2-primaries-number-200.m2v
retagged "$scratch/small.m2v" "$media/mpeg2-primaries-number-200.m2v" 200 1 1

# --- Formats used by the original pixel-format refusal tests -----------------------------------------
# The three chroma layouts are now readable. Keep their historical names and bytes.
for format in yuv411p yuv410p yuv440p rgb565le gbrpf32le monob; do
  log "unsupported-$format.nut"
  ff -f lavfi -i testsrc=size=16x8:rate=25 -frames:v 1 -pix_fmt "$format" -an -threads 1 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v rawvideo -f nut \
    "$media/unsupported-$format.nut"
done

# --- Additional chroma layouts at odd dimensions ----------------------------------------------
# Literal 5-by-5 planes put a red/grey boundary inside the last partial chroma block.
# These bytes are independent of the core's chroma-size and sample-position functions.
for chroma_format in yuv411p yuv410p yuv440p; do
  chroma_source="$scratch/$chroma_format-odd.raw"
  printf '\077%.0s' {1..25} >"$chroma_source"
  case "$chroma_format" in
    yuv411p)
      printf '\146\200\200\146\146\200\200\146\146\200' >>"$chroma_source"
      printf '\360\200\200\360\360\200\200\360\360\200' >>"$chroma_source" ;;
    yuv410p)
      printf '\146\200\200\146' >>"$chroma_source"
      printf '\360\200\200\360' >>"$chroma_source" ;;
    yuv440p)
      printf '\146\200\146\200\146\200\146\200\146\200\146\200\146\200\146' >>"$chroma_source"
      printf '\360\200\360\200\360\200\360\200\360\200\360\200\360\200\360' >>"$chroma_source" ;;
  esac
  log "chroma-$chroma_format-odd.nut"
  ff -f rawvideo -pixel_format "$chroma_format" -video_size 5x5 -framerate 25 \
    -i "$chroma_source" -frames:v 1 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -vf "$bt709" -c:v rawvideo -f nut "$media/chroma-$chroma_format-odd.nut"
done

# UYYVYY411 alternates luma byte steps inside each six-byte group. Keep its refusal until
# a reader can follow those positions instead of FFmpeg's constant-step descriptor.
printf '\146\077\100\360\101\102\200\120\121\200\122\123' >"$scratch/packed411.raw"
ff -f rawvideo -pixel_format uyyvyy411 -video_size 4x2 -framerate 25 \
  -i "$scratch/packed411.raw" -c copy -map_metadata -1 -fflags +bitexact -f nut \
  "$media/unsupported-packed-uyyvyy411.nut"

# --- Damaged files ------------------------------------------------------------------------------
# Sets `offset` and `size` to where a packet of a file's video starts and how long it is.
# Arguments: file, packet number from 0.
packet() {
  read -r offset size < <(
    ffprobe -v error -select_streams v:0 -show_entries packet=pos,size -of compact=p=0:nk=0 "$1" |
      sed -n "$(($2 + 1))s/size=\\([0-9]*\\)|pos=\\([0-9]*\\)/\\2 \\1/p"
  )
}

# Prints bytes of a file. Arguments: the file, the offset of the first byte and how many bytes.
# `head` ends by itself and `tail` reads all it writes. In `tail -c +N | head -c M`, `head`
# leaves first, and under load BusyBox's `tail` is then killed in about 1 of 200 runs for
# writing to a closed pipe, which stops the script.
bytes_of() {
  if [ "$3" -gt 0 ]; then
    head -c "$(($2 + $3))" "$1" | tail -c "$3"
  fi
}

# Copies a file up to a byte offset. Arguments: source, offset, name of the copy.
truncated() {
  log "$3"
  head -c "$2" "$1" >"$media/$3"
}

# The last marker bit of the 21st PTS is the only set bit of byte 7672.
log h264-field-patch-bad-marker.ts
cp "$media/h264-field-patch-tff.ts" "$media/h264-field-patch-bad-marker.ts"
written_over h264-field-patch-bad-marker.ts 7672 '\x00'

# Clear the first PES time flags, move its three extension bytes up and stuff the space
# the PTS and DTS occupied. The remaining three PES packets keep their times.
log mpeg2-field-patch-missing-first-pts.mpg
cp "$media/mpeg2-field-patch-four-packets.mpg" "$media/mpeg2-field-patch-missing-first-pts.mpg"
written_over mpeg2-field-patch-missing-first-pts.mpg 36 \
  '\x01\x0e\x10\x60\x0c\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff'

# Copies a file with every bit of the byte at an offset turned over. Arguments: the file, the
# offset and the name of the copy in the media directory.
flipped() {
  log "$3"
  cp "$1" "$media/$3"
  local byte
  byte=$(od -An -tu1 -j"$2" -N1 "$1")
  # shellcheck disable=SC2059 # the format string is the octal escape of the new byte
  printf "\\$(printf '%o' $((byte ^ 255)))" |
    dd of="$media/$3" bs=1 seek="$2" conv=notrunc status=none
}

# Prints the offset of every place where a file holds the given bytes, written as hexadecimal
# pairs with spaces between them, and fails when there is none. Arguments: file, bytes. Assign
# the output to a variable, so that the failure stops the script.
offsets_of() {
  od -An -tx1 -v "$1" | tr -s ' ' '\n' | grep -v '^$' | awk -v bytes="$2" -v file="$1" '
    { held[NR - 1] = $1 }
    END {
      count = split(bytes, wanted, " ")
      for (start = 0; start + count <= NR; start++) {
        found = 1
        for (i = 1; i <= count; i++) if (held[start + i - 1] != wanted[i]) found = 0
        if (found) { print start; any = 1 }
      }
      if (!any) {
        print file " does not hold the bytes " bytes > "/dev/stderr"
        exit 1
      }
    }'
}

# A copy of vp9-alpha.webm whose block additions have a number that means nothing for VP9. No
# tool here writes one, so the copy gets the number 2 in the three places where BlockAddID 1
# (ee 81 01) stands before the BlockAdditional element (a5).
log vp9-block-addition-2.webm
cp "$media/vp9-alpha.webm" "$media/vp9-block-addition-2.webm"
block_additions=$(offsets_of "$media/vp9-alpha.webm" "ee 81 01 a5")
if [ "$(wc -w <<<"$block_additions")" -ne 3 ]; then
  log "vp9-alpha.webm does not hold three block additions with the number 1"
  exit 1
fi
for block_addition in $block_additions; do
  written_over vp9-block-addition-2.webm "$((block_addition + 2))" '\002'
done
# Three opaque frames and then the three frames of vp9-alpha.webm, joined by FFmpeg in a Matroska
# file that is no WebM, so the first alpha picture comes with the fourth frame.
log vp9-alpha-after-opaque-frames.mkv
printf 'ffconcat version 1.0\nfile %s\nfile %s\n' "$media/vp9-420-8.webm" "$media/vp9-alpha.webm" \
  >"$scratch/alpha-parts.ffconcat"
ff -safe 0 -f concat -i "$scratch/alpha-parts.ffconcat" -map_metadata -1 -fflags +bitexact \
  -c copy -metadata:s:v alpha_mode=1 "$media/vp9-alpha-after-opaque-frames.mkv"

mp4="$media/h264-420-8-bt709.mp4"
mkv="$media/h264-ntsc-1ms.mkv"
# The index of the MP4 file promises nine frames. The first copy ends inside the ninth, the
# second right before it, and the third inside the first.
packet "$mp4" 8
truncated "$mp4" $((offset + size / 2)) damaged-truncated-in-last-frame.mp4
truncated "$mp4" "$offset" damaged-truncated-before-last-frame.mp4
packet "$mp4" 0
truncated "$mp4" $((offset + size / 2)) damaged-truncated-in-first-frame.mp4
truncated "$mkv" $(($(stat -c %s "$mkv") - 10)) damaged-truncated.mkv
# The header of a WebP states the length of the file, which FFmpeg passes over. The cut file ends after
# the second of its 20 frames. The next one states that length and holds all frames. The RIFF size
# excludes the first eight bytes of the file. Why:
# docs/adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md.
webp="$media/untagged-flash-lossless.webp"
third_frame=$(offsets_of "$webp" "41 4e 4d 46" | sed -n 3p)
truncated "$webp" "$third_frame" damaged-webp-cut-between-two-frames.webp
log damaged-webp-frames-after-its-stated-end.webp
cp "$webp" "$media/damaged-webp-frames-after-its-stated-end.webp"
written_over damaged-webp-frames-after-its-stated-end.webp 4 "$(little_endian $((third_frame - 8)) 4)"
log webp-text-after-its-stated-end.webp
{ cat "$webp" && printf 'text after the end'; } >"$media/webp-text-after-its-stated-end.webp"
log damaged-webp-bytes-after-its-stated-end.webp
{ cat "$webp" && printf '\xff%.0s' {1..16}; } >"$media/damaged-webp-bytes-after-its-stated-end.webp"
# A GIF ends with its trailer and an animated PNG with its IEND chunk, and FFmpeg reads every
# frame without them. Why the files are refused:
# docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md.
apng="$media/apng-delays-of-a-thirtieth.apng"
truncated "$apng" $(($(stat -c %s "$apng") - 12)) damaged-apng-without-its-end.apng
gif="$media/gif-transparent.gif"
truncated "$gif" $(($(stat -c %s "$gif") - 1)) damaged-gif-without-its-trailer.gif
# The last image starts at the graphic control extension before it.
last_image=$(offsets_of "$gif" "21 f9 04" | tail -n 1)
truncated "$gif" "$last_image" damaged-gif-cut-before-its-last-frame.gif
truncated "$gif" $(((last_image + $(stat -c %s "$gif")) / 2)) damaged-gif-cut-inside-its-last-frame.gif
# The whole GIF behind an empty ID3v2.4 tag of 10 bytes. FFmpeg's GIF reader starts at the first
# GIF signature in the file and reads the same frames, and Chromium does not show the file.
log damaged-gif-behind-an-id3-tag.gif
{ printf 'ID3\004\000\000\000\000\000\000' && cat "$gif"; } >"$media/damaged-gif-behind-an-id3-tag.gif"
# Frames of 256 by 128 from testsrc2 take two data chunks each, as FFmpeg's encoder writes at
# most 4096 bytes into one. Each length counts back the 4 bytes of a chunk's length.
apng="$media/apng-frames-of-two-chunks.apng"
log "${apng##*/}"
ff -f lavfi -i testsrc2=size=256x128:rate=10 -frames:v 3 -an -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact -f apng -plays 0 "$apng"
last_frame=$(($(offsets_of "$apng" "66 63 54 4c" | tail -n 1) - 4))
last_chunk=$(($(offsets_of "$apng" "66 64 41 54" | tail -n 1) - 4))
truncated "$apng" "$last_frame" damaged-apng-cut-before-its-last-frame.apng
truncated "$apng" "$last_chunk" damaged-apng-cut-between-the-chunks-of-its-last-frame.apng
truncated "$apng" $((last_chunk + 100)) damaged-apng-cut-inside-its-last-frame.apng
truncated "$apng" $(($(stat -c %s "$apng") - 1)) damaged-apng-cut-inside-its-iend-chunk.apng
# The type of the last data chunk damaged into IEND: FFmpeg stops before that chunk's data.
named_iend=damaged-apng-with-a-data-chunk-named-iend.apng
log "$named_iend"
cp "$apng" "$media/$named_iend"
written_over "$named_iend" $((last_chunk + 4)) 'IEND'
# An empty chunk named IEND, with a CRC of zeros, before the last frame: FFmpeg stops there.
log damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng
{
  head -c "$last_frame" "$apng"
  printf '\000\000\000\000IEND\000\000\000\000'
  tail -c "+$((last_frame + 1))" "$apng"
} >"$media/damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng"
# Three fragments of three frames, with each fragment's audio after its video. The movie has
# no `mehd`; a complete fragment can be the last one with or without a random access index.
fragmented="$media/fragmented.mp4"
mapfile -t fragment_input < <(raw yuv420p 64x32)
ff "${fragment_input[@]}" -f lavfi -i sine=r=48000 -frames:v 9 -shortest -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -flags:a +bitexact \
  -c:v libx264 -g 3 -sc_threshold 0 -bf 2 -c:a aac \
  -movflags +frag_keyframe+empty_moov+default_base_moof "$fragmented"
truncated "$fragmented" 3085 fragmented-stops-after-first-fragment.mp4
truncated "$fragmented" 4771 fragmented-stops-after-second-fragment.mp4
# The second fragment's audio starts at byte 3601.
truncated "$fragmented" 4700 damaged-fragmented-cut-in-audio.mp4
# The second `mdat` begins at byte 3313. Give it a size past EOF or only the size of its header.
for variant in large small; do
  name="damaged-fragmented-$variant-mdat.mp4"
  size='\020\000\000\000'
  if [ "$variant" = small ]; then size='\000\000\000\010'; fi
  cp "$fragmented" "$media/$name"
  printf '%b' "$size" | dd of="$media/$name" bs=1 seek=3313 conv=notrunc status=none
done
# The movie box starts at byte 28 and ends at byte 1203. The movie extends box starts at
# byte 1070 inside it. Make the first box exceed the file and the second exceed its parent.
cp "$fragmented" "$media/damaged-fragmented-large-moov.mp4"
printf '\000\000\033\202' |
  dd of="$media/damaged-fragmented-large-moov.mp4" bs=1 seek=28 conv=notrunc status=none
cp "$fragmented" "$media/damaged-fragmented-large-mvex.mp4"
printf '\000\000\033\036' |
  dd of="$media/damaged-fragmented-large-mvex.mp4" bs=1 seek=1070 conv=notrunc status=none
# Leave off the random access index and let the last media data box extend to EOF.
truncated "$fragmented" 6756 fragmented-mdat-to-eof.mp4
printf '\000\000\000\000' |
  dd of="$media/fragmented-mdat-to-eof.mp4" bs=1 seek=5007 conv=notrunc status=none

# Insert a version 1 `mehd` for 440 ms, in the movie's timescale of 1000. The fragment offsets
# are relative to each `moof`, so only the sizes of `moov` and `mvex` grow by 20. Leave out the
# random access index, which stores absolute offsets, and append an extended-size box.
{
  bytes_of "$fragmented" 0 28
  printf '\000\000\004\253'
  bytes_of "$fragmented" 32 1038
  printf '\000\000\000\134'
  bytes_of "$fragmented" 1074 68
  printf '\000\000\000\024mehd\001\000\000\000\000\000\000\000\000\000\001\270'
  bytes_of "$fragmented" 1142 5614
  printf '\000\000\000\001free\000\000\000\000\000\000\000\020'
} >"$media/fragmented-with-total-duration.mp4"
# Cut before the third fragment, leaving the same 440 ms in `mehd`.
truncated "$media/fragmented-with-total-duration.mp4" 4791 \
  fragmented-with-total-duration-stops-after-second-fragment.mp4

# In MP4 a frame starts with the length of its first unit, and the changed byte makes that
# length larger than the frame.
packet "$mp4" 4
flipped "$mp4" "$offset" damaged-frame-length.mp4
# In Matroska the same place holds the header of the block the frame is in, so the frame and
# all after it are lost to the reader.
packet "$mkv" 2
flipped "$mkv" "$offset" damaged-block-header.mkv
# FFV1 keeps a checksum per slice and PNG one per chunk. GIF and WebP have none, and their
# decoders notice that the compressed data stops making sense.
for name in ffv1-420-8-bt601-625.mkv apng-rgb-8.apng gif-transparent.gif; do
  packet "$media/$name" 2
  flipped "$media/$name" $((offset + size / 2)) "damaged-data-${name%%-*}.${name##*.}"
done
# Prints the check value of a PNG chunk. Argument: a file with the type and the data of the chunk.
png_check_value_of() {
  local crc0 crc1 crc2 crc3
  # gzip ends with the CRC-32 of what it read, low byte first; PNG stores it high byte first.
  read -r crc0 crc1 crc2 crc3 < <(gzip -c "$1" | tail -c 8 | head -c 4 | od -An -tx1)
  printf '%b' "\\x$crc3\\x$crc2\\x$crc1\\x$crc0"
}
# An animated PNG whose chunks before its first frame do not fit the 2,048 bytes FFmpeg's probe
# reads first: `apng-rgba-8.apng` with a text chunk of 4,096 bytes after `IHDR`, and that file
# written twice. Why seizurecheck reads them as animations:
# docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md.
long_text="apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng"
log "$long_text"
{
  printf 'tEXtComment\000'
  head -c 4088 /dev/zero | tr '\000' x
} >"$scratch/text-chunk"
{
  # The signature and `IHDR`.
  head -c 33 "$media/apng-rgba-8.apng"
  printf '\000\000\020\000'
  cat "$scratch/text-chunk"
  png_check_value_of "$scratch/text-chunk"
  tail -c +34 "$media/apng-rgba-8.apng"
} >"$media/$long_text"
log "${long_text%.apng}-written-twice.apng"
cat "$media/$long_text" "$media/$long_text" >"$media/${long_text%.apng}-written-twice.apng"
# Fifty FFV1 frames, the nine of the source over and over, with the 21st damaged, 0.8 s in: a
# range that ends before it reads none of it.
encode "$scratch/ffv1-50-frames.mkv" yuv420p 16x8 50 -vf loop=loop=-1:size=9 "${ffv1[@]}"
packet "$scratch/ffv1-50-frames.mkv" 20
flipped "$scratch/ffv1-50-frames.mkv" $((offset + size / 2)) damaged-data-ffv1-at-frame-21.mkv
# The ffprobe of this FFmpeg version cannot list the packets of an animated WebP file. The
# offset is inside the second of its three frames.
flipped "$media/webp-rgba.webp" 200 damaged-data-webp.webp
# AV1 has no checksum either. With this byte of its second frame changed, dav1d reads the tile to
# its end and returns another picture, and only the bits after the tile's last symbol show the
# damage.
packet "$media/av1.ivf" 1
flipped "$media/av1.ivf" $((offset + size * 3 / 4)) damaged-data-av1.ivf
# Copies cut before the third frame, at a packet boundary. AVI, IVF, FLV and ASF state the
# length of the whole file, and the last page of an Ogg stream ends it, so each copy shows the
# cut. NUT keeps an index at its end. Why:
# docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md.
# ASF fills a packet of 3,200 bytes with all three frames of wmv2.asf. In packets of 200 bytes
# the file has three, and the third frame starts in the last.
encode wmv2-small-packets.asf yuv420p 64x32 3 -c:v wmv2 -q:v 4 -packet_size 200 -f asf
for name in mjpeg-420-full-range.avi av1.ivf h264.flv wmv2-small-packets.asf theora.ogv \
  raw-yuv420p.nut; do
  packet "$media/$name" 2
  truncated "$media/$name" "$offset" "damaged-cut-at-a-frame-boundary.${name##*.}"
done
# A longer MXF puts its footer beyond FFmpeg's buffered input. A cut in fill after the ninth
# item then reaches EOF without an error, unlike a cut of the three-frame fixture.
mapfile -t mxf_input < <(raw yuv420p 64x32)
ff -stream_loop 5 "${mxf_input[@]}" -frames:v 48 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -c:v mpeg2video -g 12 -bf 2 -q:v 4 -f mxf "$media/mpeg2-long.mxf"
# The ninth item ends at 14572 and its fill ends at 14848. The footer starts at 54784.
truncated "$media/mpeg2-long.mxf" 14602 damaged-mxf-cut-in-fill.mxf
cp "$media/mpeg2.mxf" "$media/mxf-unstated-footer.mxf"
head -c 8 /dev/zero | dd of="$media/mxf-unstated-footer.mxf" bs=1 seek=44 conv=notrunc 2>/dev/null
# A NUT writer may leave the index out, and the file is then the same as one cut at a packet
# boundary. Why:
# docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md.
encode written-without-an-index.nut yuv420p 16x8 3 -c:v rawvideo -write_index 0 -f nut
# Written to a pipe, the writer cannot go back to fill in the length, and the file states none.
# Arguments: name of the file, pixel format, size, then the options after the input.
piped() {
  local file=$1
  shift
  piped_to "$media/$file" "$@"
}
# As piped, to a path. Arguments: the path, then as piped.
piped_to() {
  local path=$1 format=$2 size=$3
  shift 3
  log "${path##*/}"
  local input
  mapfile -t input < <(raw "$format" "$size")
  ff "${input[@]}" -frames:v 3 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact "$@" pipe:1 | cat >"$path"
}
piped unstated-length-written-to-a-pipe.avi yuv420p 64x32 -vf format=yuvj420p -c:v mjpeg \
  -q:v 4 -f avi
piped unstated-length-written-to-a-pipe.ivf yuv420p 64x32 "${av1[@]}" -f ivf
piped unstated-length-written-to-a-pipe.flv yuv420p 16x8 "${x264[@]}" -f flv
piped unstated-length-written-to-a-pipe.asf yuv420p 64x32 -c:v wmv2 -q:v 4 -f asf
piped unstated-length-written-to-a-pipe.webp rgba 16x8 -c:v libwebp -lossless 1 -loop 0 -f webp
# The same in packets of 200 bytes, cut before its last packet, in the second of its three
# frames. FFmpeg hands on no frame whose end it has not read, and the count of the frames that end
# in a whole packet leaves that frame out too. Why:
# docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md.
asf_packet_size=200
# The bytes of the Data Object before its first packet.
asf_data_header=50
piped_to "$scratch/piped.asf" yuv420p 64x32 -c:v wmv2 -q:v 4 -packet_size "$asf_packet_size" \
  -f asf
piped_header=$(od -An -tu8 -j 16 -N 8 "$scratch/piped.asf" | xargs)
piped_first=$((piped_header + asf_data_header))
piped_packets=$((($(stat -c %s "$scratch/piped.asf") - piped_first) / asf_packet_size))
truncated "$scratch/piped.asf" $((piped_first + (piped_packets - 1) * asf_packet_size)) \
  written-to-a-pipe-and-cut-in-the-second-frame.asf
# A transport stream with one of its 188-byte packets lost from the middle: the decoder gets
# a picture with a hole and fills it from its neighbours.
encode "$scratch/long.ts" yuv420p 64x32 9 -c:v mpeg2video -flags:v +bitexact -q:v 2 -g 9
log damaged-lost-packet.ts
ts_packets=$(($(stat -c %s "$scratch/long.ts") / 188))
packets_before=$((ts_packets / 2))
{
  head -c $((packets_before * 188)) "$scratch/long.ts"
  tail -c $(((ts_packets - packets_before - 1) * 188)) "$scratch/long.ts"
} >"$media/damaged-lost-packet.ts"
# MPEG-2 video whose last transport packet is a second program map table that names H.264, code
# 0x1b, for the same stream. The packets state their length, so FFmpeg has the whole last picture
# before that table and still holds it when the file ends. A failed assertion of FFmpeg ended the
# program there before patch 0008 of the FFmpeg build. The workspace's own test picture does not
# reach that assertion.
ff -f lavfi -i testsrc2=size=64x32:rate=25 -frames:v 3 -an -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact -pix_fmt yuv420p -c:v mpeg2video -q:v 2 -g 9 \
  -omit_video_pes_length 0 "$scratch/mpeg2-stated-lengths.ts"
log not-read-codec-change-in-the-last-packet.ts
{
  cat "$scratch/mpeg2-stated-lengths.ts"
  # The table with version 1 and its CRC-32, ISO/IEC 13818-1 2.4.4.8, then stuffing up to the 188
  # bytes of a transport packet.
  printf '%b' '\x47\x50\x00\x11\x00\x02\xb0\x12\x00\x01\xc3\x00\x00\xe1\x00\xf0\x00' \
    '\x1b\xe1\x00\xf0\x00\x1a\x50\x8b\x5a'
  head -c 162 /dev/zero | tr '\0' '\377'
} >"$media/not-read-codec-change-in-the-last-packet.ts"
# A list of other files to play, which FFmpeg would read as one video. seizurecheck opens only
# containers that hold their video themselves.
log playlist.ffconcat
printf 'ffconcat version 1.0\nfile h264-420-8-bt709.mp4\n' >"$media/playlist.ffconcat"
log damaged-empty.mp4
: >"$media/damaged-empty.mp4"
log damaged-not-a-video.mp4
printf 'This file holds text, not video.\n' >"$media/damaged-not-a-video.mp4"

# --- A frame that is missing from a well-formed H.264 stream ----------------------------------
# docs/adr/0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md has the
# rule these files test: the decoder follows the frame numbers of the stream. FFmpeg's H.264
# decoder predicts the frames after a missing one from a copy of an earlier frame and reports
# no error.
#
# Nine frames that each depend on the one before, written without the fifth: once in MP4, where
# a length stands before each unit of a frame, and once as a bare stream with start codes.
# Without scenecut=0 the encoder would start anew at every frame of this source, and no frame
# would depend on another.
without_fifth_packet=(-bsf:v 'noise=drop=eq(n\,4)')
only_p_frames=("${x264[@]}" -bf 0 -g 9 -refs 1 -x264-params scenecut=0)
encode damaged-missing-frame.mp4 yuv420p 64x32 9 "${only_p_frames[@]}" \
  "${without_fifth_packet[@]}"
encode damaged-missing-frame.h264 yuv420p 64x32 9 "${only_p_frames[@]}" \
  "${without_fifth_packet[@]}" -f h264

# The frame numbers of four bits start again at 0 after 15. Twenty such frames without the one before the
# number 0.
mapfile -t repeated < <(printf '%s\n' -stream_loop 3; raw yuv420p 64x32)
log damaged-missing-frame-before-number-0.h264
ff "${repeated[@]}" -frames:v 20 -an -threads 1 -fflags +bitexact -flags:v +bitexact \
  "${x264[@]}" -bf 0 -g 20 -refs 1 -x264-params scenecut=0 -bsf:v 'noise=drop=eq(n\,15)' \
  -f h264 "$media/damaged-missing-frame-before-number-0.h264"

# PPS 1 names SPS 0 but no slice uses it. Its bytes are the complete PPS 0 from
# damaged-missing-frame.h264 (68 ef 01 af 2c), with the first ue(v) changed from 0 to 1
# and trailing alignment adjusted: 68 5b c0 6b cb. No original byte is removed.
# Inserting it before packet 4 must not erase the missing 3-to-5 frame-number step.
for entry in \
  "damaged-missing-frame.h264 damaged-missing-frame-after-unused-pps.h264" \
  "h264-no-timestamps.h264 h264-unused-pps.h264"; do
  read -r original with_unused <<<"$entry"
  packet "$media/$original" 4
  log "$with_unused"
  {
    head -c "$offset" "$media/$original"
    printf '\000\000\000\001\150\133\300\153\313'
    tail -c "+$((offset + 1))" "$media/$original"
  } >"$media/$with_unused"
done

# Frames that nothing depends on stand between the others here: I P b b P b b P b in the order
# of the stream. The encoder writes such frames for this source only when it may lose detail,
# hence no "${x264[@]}".
with_b_frames=(-c:v libx264 -preset medium -crf 20 -bf 2 -b_strategy 0 -refs 1 -g 9
  -x264-params scenecut=0:b-pyramid=none -f h264)
# Without the second P frame. Every picture that is left carries the number of the picture
# before it or the next number, and still a frame that others depend on is missing.
encode damaged-missing-frame-after-b-frames.h264 yuv420p 64x32 9 "${with_b_frames[@]}" \
  "${without_fifth_packet[@]}"
# Without the first b frame. No number shows that, and the decoder cannot notice it.
encode unnoticed-missing-frame-nothing-depends-on.h264 yuv420p 64x32 9 "${with_b_frames[@]}" \
  -bsf:v 'noise=drop=eq(n\,2)'
# A b frame after each P frame, without the P frame before the number 1. The stream states its order counts.
# In one that leaves them to the frame numbers, another check would refuse the skipped 0.
log damaged-missing-frame-before-number-1.h264
ff "${repeated[@]}" -frames:v 36 -an -threads 1 -fflags +bitexact -flags:v +bitexact \
  "${with_b_frames[@]}" -bf 1 -g 36 -bsf:v 'noise=drop=eq(n\,31)' \
  "$media/damaged-missing-frame-before-number-1.h264"

# A stream that starts with a picture other than an IDR picture, as a recording that begins in
# the middle of a broadcast does: the last five frames of a stream whose second and third key
# frame are no IDR pictures. The encoder writes such key frames only when it may lose detail.
encode "$scratch/open-gop.h264" yuv420p 64x32 9 -c:v libx264 -preset medium -crf 20 -bf 2 -g 4 \
  -x264-params open-gop=1:keyint=4:min-keyint=4:scenecut=0 -f h264
packet "$scratch/open-gop.h264" 4
log h264-starts-without-idr.h264
tail -c "+$((offset + 1))" "$scratch/open-gop.h264" >"$media/h264-starts-without-idr.h264"
# The same five frames without the third.
packet "$media/h264-starts-without-idr.h264" 2
log damaged-missing-frame-without-idr.h264
{
  head -c "$offset" "$media/h264-starts-without-idr.h264"
  tail -c "+$((offset + size + 1))" "$media/h264-starts-without-idr.h264"
} >"$media/damaged-missing-frame-without-idr.h264"

# Parameter sets that change in the middle of a stream. FLV keeps them apart from the frames,
# in a configuration record, and stores a second record where they change. The two halves of
# this stream differ in the width of their frame numbers: the encoder writes five bits when a
# frame may depend on sixteen others and four bits when it may depend on one. The frames hold
# no parameter set, so the second record is the only place that states the new width.
encode "$scratch/five-bit-numbers.h264" yuv420p 64x32 5 "${x264[@]}" -bf 0 -g 9 -refs 16 \
  -x264-params scenecut=0 -f h264
encode "$scratch/four-bit-numbers.h264" yuv420p 64x32 5 "${only_p_frames[@]}" -f h264
cat "$scratch/five-bit-numbers.h264" "$scratch/four-bit-numbers.h264" >"$scratch/sets-change.h264"
sets_apart='extract_extradata=remove=1'
log h264-new-parameter-sets.flv
ff -i "$scratch/sets-change.h264" -c copy -bsf:v "$sets_apart" -map_metadata -1 \
  -fflags +bitexact "$media/h264-new-parameter-sets.flv"
# The same file without the third frame of its second half.
log damaged-missing-frame-after-new-parameter-sets.flv
ff -i "$scratch/sets-change.h264" -c copy -bsf:v "$sets_apart,noise=drop=eq(n\,7)" \
  -map_metadata -1 -fflags +bitexact "$media/damaged-missing-frame-after-new-parameter-sets.flv"

# --- Frame times that repeat, step back or jump --------------------------------------------
# The cases of
# docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md. The
# source runs twice, 18 frames at 25 frames per second, with B-frames and a key frame every 9
# frames, in an MP4 time base of 1/90,000 s as the MP4 files made from HLS segments have. The
# last -f of a command is the one FFmpeg takes.
mapfile -t twice < <(printf '%s\n' -stream_loop 1; raw yuv420p 64x32)
times_source="$scratch/times-source.mp4"
log "${times_source##*/}"
ff "${twice[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact "${with_b_frames[@]}" -f mp4 -video_track_timescale 90000 "$times_source"
# Rewrites the timestamps of a copy of the source with the setts filter. Arguments: output, then
# the filter's options.
retimed() {
  log "$1"
  ff -i "$times_source" -c copy -bsf:v "setts=$2" -map_metadata -1 -fflags +bitexact \
    "$media/$1"
}
# The shape of an MP4 file made from HLS segments: the frame after each key frame in the decoding
# order carries its decoding time as its presentation time, which is the key frame's time or
# earlier. The decoder shows it three frames later.
retimed times-step-back-after-key-frames.mp4 "pts='if(eq(N\\,1)+eq(N\\,10)\\,DTS\\,PTS)'"
# The second key frame carries the time of the frame before it, and its decoding time is one
# tick after the decoding time of the packet before.
retimed times-repeat-at-a-key-frame.mp4 \
  "pts='if(eq(N\\,9)\\,PTS-3600\\,PTS)':dts='if(eq(N\\,9)\\,PREV_OUTDTS+1\\,DTS)'"
# A frame repeats the time of the frame before, and the decoding time FFmpeg gives it is one tick
# later, because the key frame after it repeats the decoding time before it and the ffmpeg
# program moves that on by one tick. The step back at the second packet makes FFmpeg's
# best-effort timestamp follow the decoding times from there on.
retimed times-near-repeat-before-a-key-frame.mp4 \
  "pts='if(eq(N\\,1)\\,DTS\\,if(eq(N\\,7)\\,PTS-3600\\,PTS))':dts='if(eq(N\\,9)\\,DTS-3600\\,DTS)'"
# The same near repeat without the step back before it, and the key frame after it carries a time
# one frame early, which is the time the repeated frame is placed at. Its best-effort timestamp is
# one frame after that.
early_after_near_repeat="pts='if(eq(N\\,7)+eq(N\\,9)\\,PTS-3600\\,PTS)':dts='if(eq(N\\,9)\\,DTS-3600\\,DTS)'"
retimed times-early-frame-after-a-near-repeat.mp4 "$early_after_near_repeat"
# The same file cut after that key frame, which is then the last frame. The last packet keeps the
# duration it has in the whole file, so that the file still states 25 frames per second.
log times-early-frame-after-a-near-repeat-at-the-end.mp4
ff -i "$times_source" -c copy -frames:v 10 \
  -bsf:v "setts=$early_after_near_repeat:duration='if(eq(N\\,9)\\,7199\\,DURATION)'" \
  -map_metadata -1 -fflags +bitexact "$media/times-early-frame-after-a-near-repeat-at-the-end.mp4"
# Three key frames in a row at frames 0 and 9. The second repeats the time of the first, with a
# decoding time one tick later, and the third carries a time one frame early. Without an edit
# list: with one, FFmpeg's MP4 reader leaves out the first frame, whose time the second repeats.
log times-early-frames-after-near-repeats-at-the-start-and-later.mp4
ff "${twice[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -force_key_frames 'expr:lt(mod(n,9),3)' "${with_b_frames[@]}" -f mp4 \
  -video_track_timescale 90000 "$scratch/key-frames-in-a-row.mp4"
ff -i "$scratch/key-frames-in-a-row.mp4" -c copy \
  -bsf:v "setts=pts='if(eq(N\\,1)+eq(N\\,2)+eq(N\\,10)+eq(N\\,11)\\,PTS-3600\\,PTS)':dts='if(eq(N\\,2)+eq(N\\,11)\\,DTS-3600\\,DTS)'" \
  -use_editlist 0 -map_metadata -1 -fflags +bitexact \
  "$media/times-early-frames-after-near-repeats-at-the-start-and-later.mp4"
# The same repeated key frame as times-repeat-at-a-key-frame.mp4 in a picture of black and white
# that frame number gives: the frame before the repeated one is the only black frame between two
# white ones, and its two transitions make 7 in one second.
log times-flash-before-a-repeat.mp4
ff "${twice[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact \
  -vf "geq=lum='if(eq(N\\,0)+eq(N\\,2)+eq(N\\,4)+eq(N\\,8)\\,16\\,235)':cb=128:cr=128" \
  "${with_b_frames[@]}" -f mp4 -video_track_timescale 90000 "$scratch/flash-source.mp4"
ff -i "$scratch/flash-source.mp4" -c copy \
  -bsf:v "setts=pts='if(eq(N\\,9)\\,PTS-3600\\,PTS)':dts='if(eq(N\\,9)\\,PREV_OUTDTS+1\\,DTS)'" \
  -map_metadata -1 -fflags +bitexact "$media/times-flash-before-a-repeat.mp4"
# The near repeat of times-near-repeat-before-a-key-frame.mp4 in the same kind of picture: frame
# 7, which players show for one tick, is black between two white frames, and its two transitions
# make 7 in one second.
log times-flash-before-a-near-repeat.mp4
ff "${twice[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact \
  -vf "geq=lum='if(eq(N\\,0)+eq(N\\,2)+eq(N\\,4)+eq(N\\,7)\\,16\\,235)':cb=128:cr=128" \
  "${with_b_frames[@]}" -f mp4 -video_track_timescale 90000 "$scratch/near-flash-source.mp4"
ff -i "$scratch/near-flash-source.mp4" -c copy \
  -bsf:v "setts=pts='if(eq(N\\,1)\\,DTS\\,if(eq(N\\,7)\\,PTS-3600\\,PTS))':dts='if(eq(N\\,9)\\,DTS-3600\\,DTS)'" \
  -map_metadata -1 -fflags +bitexact "$media/times-flash-before-a-near-repeat.mp4"
# --- Edit lists that start or end inside a frame ---------------------------------------------
# The cases of docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md. The
# source runs 18 frames at 25 frames per second with B-frames, in an MP4 time base of
# 1/90,000 s. FFmpeg's geq filter makes the even frames before frame 8 white and every other
# frame black. Frame n is shown from 3,600 * (n + 1) ticks, and the edit list FFmpeg writes
# starts there.
edit_source="$scratch/edit-list-source.mp4"
log "${edit_source##*/}"
ff "${twice[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -vf "geq=lum='if(lt(N\\,8)*not(mod(N\\,2))\\,235\\,16)':cb=128:cr=128" \
  "${with_b_frames[@]}" -f mp4 -video_track_timescale 90000 "$edit_source"
# Prints a number as the four bytes of a big-endian 32-bit integer, written as hexadecimal pairs
# with spaces between them.
bytes_of_number() {
  printf '%08x' "$1" | sed 's/../& /g'
}
# Prints the big-endian 32-bit integer at an offset of a file. Arguments: file, offset.
big_endian_number_at() {
  local high_byte second third low_byte
  read -r high_byte second third low_byte < <(od -An -tu1 -j"$2" -N4 "$1")
  echo $(((high_byte << 24) | (second << 16) | (third << 8) | low_byte))
}
# Prints bytes given as hexadecimal pairs with spaces between them.
bytes_of_hex_pairs() {
  local escaped
  # shellcheck disable=SC2086 # one argument per byte
  escaped=$(printf '\\x%s' $1)
  printf '%b' "$escaped"
}
# Copies an MP4 file and writes the entries of its first edit list, which keep their number and
# version 0: per entry the duration in ticks of the movie (1/1,000 s), the media time in ticks
# of the media and the rate, as hexadecimal pairs. Arguments: source, name of the copy, bytes.
edited() {
  log "$2"
  cp "$1" "$media/$2"
  local list
  list=$(offsets_of "$1" "65 6c 73 74" | sed -n 1p)
  # The entries follow the box type, the version, the flags and the number of entries.
  bytes_of_hex_pairs "$3" | dd of="$media/$2" bs=1 seek=$((list + 12)) conv=notrunc status=none
}
# One edit from 5,400 ticks, halfway through frame 0, for 690 ms, which ends three quarters into
# the last frame. Players show frame 0, a white one, for 20 ms; FFmpeg's reader leaves it out.
edited "$edit_source" edit-list-starting-and-ending-inside-a-frame.mp4 \
  "00 00 02 b2 00 00 15 18 00 01 00 00"
# The whole media at the rate 0, a dwell, which players play at the rate 1.
edited "$edit_source" edit-list-holding-a-frame-still.mp4 "00 00 02 d0 00 00 0e 10 00 00 00 00"
# Two edits: frames 0 and 1 for 80 ms, then 200 ms from 23,400 ticks, halfway through frame 5.
# A start delay makes FFmpeg write two entries, an empty edit and one for the media.
ff -i "$edit_source" -c copy -output_ts_offset 0.08 -map_metadata -1 -fflags +bitexact \
  "$scratch/edit-list-two-entries.mp4"
edited "$scratch/edit-list-two-entries.mp4" \
  edit-list-with-a-second-edit-starting-inside-a-frame.mp4 \
  "00 00 00 50 00 00 0e 10 00 01 00 00 00 00 00 c8 00 00 5b 68 00 01 00 00"
# The ProRes field patch whose time-to-sample box times 24 of its 25 pictures, which no tool
# writes. The count of the first entry follows the box type, the version, the flags and the
# number of entries.
log damaged-sample-table-timing-24-of-25-pictures.mov
cp "$media/prores-field-patch-tff.mov" "$media/damaged-sample-table-timing-24-of-25-pictures.mov"
written_over damaged-sample-table-timing-24-of-25-pictures.mov \
  $(($(offsets_of "$media/prores-field-patch-tff.mov" "73 74 74 73") + 12)) '\x00\x00\x00\x18'
# Files as cameras, phones, editors and DASH packagers lay them out, whose sample tables
# seizurecheck reads when it opens them: a MOV file with a timecode track and two PCM audio tracks
# beside the video; a phone-style MP4 file with a variable frame rate on a 90 kHz media clock,
# AAC audio and a turn by 90 degrees; an MP4 file with two video tracks; DASH-style fragments,
# whose moov box holds an empty sample table; and fragments after the first pictures, whose table
# in the moov box times those.
sample_tables=(-map_metadata -1 -fflags +bitexact -flags:v +bitexact -flags:a +bitexact -threads 1)
log sample-table-beside-timecode-and-audio.mov
ff -f lavfi -i "testsrc=s=64x48:r=25:d=1" -f lavfi -i "sine=f=440:d=1" \
  -f lavfi -i "sine=f=880:d=1" -map 0:v -map 1:a -map 2:a "${sample_tables[@]}" -c:v libx264 \
  -preset medium -qp 20 -c:a pcm_s16le -timecode 10:00:00:00 \
  "$media/sample-table-beside-timecode-and-audio.mov"
log sample-table-variable-rate-turned-with-audio.mp4
ff -f lavfi -i "testsrc=s=64x48:r=30:d=2" -f lavfi -i "sine=f=440:d=2" "${sample_tables[@]}" \
  -bf 0 -vf "settb=1/90000,setpts=N*3000+mod(N\,2)*30" -fps_mode passthrough \
  -enc_time_base:v 1/90000 -video_track_timescale 90000 -c:v libx264 -preset medium -qp 20 \
  -c:a aac -b:a 64k -shortest "$scratch/phone.mp4"
ff -display_rotation 90 -i "$scratch/phone.mp4" -map 0 -c copy "${sample_tables[@]}" \
  "$media/sample-table-variable-rate-turned-with-audio.mp4"
log sample-table-of-two-video-tracks.mp4
ff -f lavfi -i "testsrc=s=64x48:r=25:d=1" -f lavfi -i "testsrc2=s=32x32:r=10:d=1" -map 0:v \
  -map 1:v "${sample_tables[@]}" -c:v libx264 -preset medium -qp 20 \
  "$media/sample-table-of-two-video-tracks.mp4"
log sample-table-in-dash-fragments.mp4
ff -f lavfi -i "testsrc=s=64x48:r=25:d=2" "${sample_tables[@]}" -c:v libx264 -preset medium \
  -qp 20 -g 10 -movflags frag_keyframe+empty_moov+default_base_moof+separate_moof \
  "$media/sample-table-in-dash-fragments.mp4"
log sample-table-before-fragments.mp4
ff -f lavfi -i "testsrc=s=64x48:r=25:d=2" "${sample_tables[@]}" -c:v libx264 -preset medium \
  -qp 20 -g 10 -movflags frag_keyframe "$media/sample-table-before-fragments.mp4"
# Copies whose sample tables contradict themselves, which no tool writes: the table in the moov
# box of the fragmented file times 9 of its 10 pictures, the table of the second video track
# times 9 of its 10, and the sample size box of the first video track states 26 sizes and holds 25.
log damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4
cp "$media/sample-table-before-fragments.mp4" \
  "$media/damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4"
written_over damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4 \
  $(($(offsets_of "$media/sample-table-before-fragments.mp4" "73 74 74 73") + 12)) '\x00\x00\x00\x09'
log damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4
cp "$media/sample-table-of-two-video-tracks.mp4" \
  "$media/damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4"
written_over damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4 \
  $(($(offsets_of "$media/sample-table-of-two-video-tracks.mp4" "73 74 74 73" | tail -n 1) + 12)) \
  '\x00\x00\x00\x09'
log damaged-sample-table-sizes-26-stated-25-held.mp4
cp "$media/sample-table-of-two-video-tracks.mp4" "$media/damaged-sample-table-sizes-26-stated-25-held.mp4"
written_over damaged-sample-table-sizes-26-stated-25-held.mp4 \
  $(($(offsets_of "$media/sample-table-of-two-video-tracks.mp4" "73 74 73 7a" | head -n 1) + 12)) \
  '\x00\x00\x00\x1a'
# Copies a fragmented MP4 file, for which FFmpeg writes no edit list, and puts an edit list box
# after the track header: one edit of no length, which runs to the end of the media, from 1,800
# ticks after the start of frame 0. The fragments address their data from their own moof box, so
# only the sizes of moov and trak grow, by the 36 bytes of edts. The random access index at the
# end stores the offsets of the fragments in the file and is left out. Arguments: the fragmented
# file, name of the copy, ticks from the start of frame 0 where they are not 1,800.
with_an_edit_list() {
  log "$2"
  local movie track track_header after_header index first_shown movie_size track_size edit_start
  movie=$(($(offsets_of "$1" "6d 6f 6f 76" | sed -n 1p) - 4))
  track=$(($(offsets_of "$1" "74 72 61 6b" | sed -n 1p) - 4))
  track_header=$(($(offsets_of "$1" "74 6b 68 64" | sed -n 1p) - 4))
  after_header=$((track_header + $(big_endian_number_at "$1" "$track_header")))
  index=$(($(offsets_of "$1" "6d 66 72 61" | tail -n 1) - 4))
  read -r first_shown < <(
    ffprobe -v error -ignore_editlist 1 -select_streams v:0 -show_entries packet=pts \
      -of csv=p=0 "$1" | sort -n | sed -n 1p
  )
  movie_size=$(($(big_endian_number_at "$1" "$movie") + 36))
  track_size=$(($(big_endian_number_at "$1" "$track") + 36))
  edit_start=$((first_shown + ${3:-1800}))
  {
    bytes_of "$1" 0 "$movie"
    bytes_of_hex_pairs "$(bytes_of_number "$movie_size")"
    bytes_of "$1" $((movie + 4)) $((track - movie - 4))
    bytes_of_hex_pairs "$(bytes_of_number "$track_size")"
    bytes_of "$1" $((track + 4)) $((after_header - track - 4))
    bytes_of_hex_pairs "00 00 00 24 65 64 74 73 00 00 00 1c 65 6c 73 74 00 00 00 00 00 00 00 01"
    bytes_of_hex_pairs "00 00 00 00 $(bytes_of_number "$edit_start") 00 01 00 00"
    bytes_of "$1" "$after_header" $((index - after_header))
  } >"$media/$2"
}
fragments="$scratch/edit-list-fragments.mp4"
ff -i "$edit_source" -c copy -movflags +frag_keyframe+empty_moov+default_base_moof \
  -map_metadata -1 -fflags +bitexact "$fragments"
with_an_edit_list "$fragments" edit-list-in-a-fragmented-file.mp4
# The same with negative composition offsets, by which FFmpeg's reader moves the frame times of
# the fragments.
negative_fragments="$scratch/edit-list-fragments-with-negative-offsets.mp4"
ff -i "$edit_source" -c copy \
  -movflags +frag_keyframe+empty_moov+default_base_moof+negative_cts_offsets \
  -map_metadata -1 -fflags +bitexact "$negative_fragments"
with_an_edit_list "$negative_fragments" \
  edit-list-in-a-fragmented-file-with-negative-composition-offsets.mp4

# --- Fragments whose negative composition offsets grow ----------------------------------------
# The cases of docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md.
# All hold the same 6 s, whose grey changes every 4 frames in the first second. A group of 2
# pictures has no B pictures and no negative offset, one of 3 has offsets down to -1 frame, and a
# longer one down to -2 frames. Arguments: name, times of the key frames, FFmpeg's flags for the
# file, further options.
growing_offsets() {
  local name=$1 keys=$2 flags=$3
  shift 3
  log "$name"
  ff -f lavfi -i "color=gray:s=64x64:r=25:d=6" "$@" -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -flags:a +bitexact -pix_fmt yuv420p \
    -vf "geq=lum='if(mod(floor((min(N\,25)+3)/4)\,2)\,140\,110)':cb=128:cr=128" \
    -c:v libx264 -preset medium -crf 15 -force_key_frames "$keys" -movflags "$flags" "$media/$name"
}
indexed=+cmaf+global_sidx+frag_keyframe
growing_offsets growing-offsets-without-fragments.mp4 0,0.08 +faststart
growing_offsets growing-offsets-without-an-index.mp4 0,0.08 +cmaf+frag_keyframe
growing_offsets growing-offsets-with-an-index.mp4 0,0.08 "$indexed"
growing_offsets growing-offsets-twice.mp4 0,0.08,0.2 "$indexed"
growing_offsets growing-offsets-from-one-frame-to-two.mp4 0,0.12 "$indexed"
growing_offsets equal-offsets-with-an-index.mp4 0,1,2,3,4,5 "$indexed"
growing_offsets growing-offsets-beside-audio-and-a-second-video.mp4 0,0.08 "$indexed" \
  -f lavfi -i "sine=f=440:r=48000:d=6" -f lavfi -i "color=gray:s=32x32:r=10:d=6" \
  -map 0:v -map 1:a -map 2:v -c:a aac -b:a 32k
# An index before each fragment. FFmpeg's reader takes the last one for complete, so it reads all
# fragments but the last when it opens the file.
growing_offsets growing-offsets-with-an-index-of-each-fragment.mp4 0,0.08 \
  +dash+negative_cts_offsets+frag_keyframe
# The sample table in the moov box holds the first pictures: 2 without negative offsets before a
# fragment with them, and 25 with them, with an index and without one.
growing_offsets growing-offsets-after-a-sample-table.mp4 0,0.08 \
  +frag_keyframe+global_sidx+negative_cts_offsets+default_base_moof
growing_offsets negative-offsets-in-a-sample-table-before-indexed-fragments.mp4 0,1 \
  +frag_keyframe+global_sidx+negative_cts_offsets+default_base_moof
growing_offsets negative-offsets-in-a-sample-table-before-fragments.mp4 0,1 \
  +frag_keyframe+negative_cts_offsets
# The same with an edit list, which FFmpeg writes where a fragment has no negative offset. The table holds
# the first 12 pictures. The edit shows all of the media, all of it after 500 ms without a picture, or
# the media from 220 ms, inside frame 5. The last file shows the first second and then the media from 1.2 s.
tabled="negative-offsets-in-a-sample-table-with-an-edit-list"
without_later_offsets='expr:eq(n,0)+gte(n,12)*not(mod(n,2))'
growing_offsets "$tabled.mp4" "$without_later_offsets" \
  +frag_keyframe+negative_cts_offsets -use_editlist 1
growing_offsets "$tabled-after-a-delay.mp4" "$without_later_offsets" \
  +frag_keyframe+negative_cts_offsets -use_editlist 1 -output_ts_offset 0.5
log "$tabled-from-inside-a-frame.mp4"
cp "$media/$tabled.mp4" "$media/$tabled-from-inside-a-frame.mp4"
written_over "$tabled-from-inside-a-frame.mp4" \
  $(($(offsets_of "$media/$tabled.mp4" "65 6c 73 74") + 16)) '\x00\x00\x0b\x00'
log "$tabled-of-two-edits.mp4"
cp "$media/$tabled-after-a-delay.mp4" "$media/$tabled-of-two-edits.mp4"
# Each entry holds its length in milliseconds, its media time in ticks of 1/12800 s and its rate.
written_over "$tabled-of-two-edits.mp4" \
  $(($(offsets_of "$media/$tabled-after-a-delay.mp4" "65 6c 73 74") + 12)) \
  '\x00\x00\x03\xe8\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x3c\x00'
# A free box with the mark of the Anevia packager, 16 bytes long, makes FFmpeg take the times of the fragments
# from the random access index at the end of the file (mfra). It takes its own shift out of them, so the
# third fragment starts a frame too early and overlaps the second, and FFmpeg leaves a picture out. Each
# entry of the index holds a time, the place of a fragment, which the mark moves, and 3 more bytes.
marked=growing-offsets-with-the-mark-of-a-packager.mp4
growing_offsets "$marked" 0,0.08,0.28 +frag_keyframe+empty_moov+default_base_moof+negative_cts_offsets
unmarked="$scratch/$marked"
mv "$media/$marked" "$unmarked"
file_type_ends=$(big_endian_number_at "$unmarked" 0)
{
  bytes_of "$unmarked" 0 "$file_type_ends"
  bytes_of_hex_pairs "00 00 00 10 66 72 65 65 41 6e 65 76 69 61 1a 1a"
  tail -c "+$((file_type_ends + 1))" "$unmarked"
} >"$media/$marked"
first_place=$(($(offsets_of "$media/$marked" "74 66 72 61") + 32))
for place in 0 19 38; do
  at=$((first_place + place))
  moved=$(bytes_of_number $(($(big_endian_number_at "$media/$marked" "$at") + 16)))
  moved=${moved% }
  written_over "$marked" "$at" "\\x${moved// /\\x}"
done

# --- Bytes after the last box of an MP4 file, and cuts inside its mdat box --------------------
# The cases of docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md. Four zero
# bytes are too few for a box header, and the first four letters of a text state a size far past
# the end of the file.
followed_by() {
  log "$3"
  { cat "$media/$1" && printf '%b' "$2"; } >"$media/$3"
}
followed_by edit-list-starting-and-ending-inside-a-frame.mp4 '\0\0\0\0' \
  edit-list-with-zero-bytes-after-the-last-box.mp4
followed_by edit-list-starting-and-ending-inside-a-frame.mp4 'written after the last box\n' \
  edit-list-with-text-after-the-last-box.mp4
followed_by edit-list-in-a-fragmented-file.mp4 'written after the last box\n' \
  damaged-edit-list-in-a-fragmented-file-with-text-after-the-last-box.mp4
# Copies whose index comes before the pictures and the sound, with FFmpeg's edit list and without
# one. The damaged-truncated files above are cut at and inside a picture and have an edit list.
# These are cut so too without one, and once in the sound after the last picture with and without.
for edits in with without; do
  log "cuts-$edits-an-edit-list"
  uncut="$scratch/uncut-$edits-an-edit-list.mp4"
  edit_options=()
  if [ "$edits" = without ]; then edit_options=(-use_editlist 0); fi
  ff -i "$fragmented" -c copy "${edit_options[@]}" -movflags +faststart -map_metadata -1 \
    -fflags +bitexact "$uncut"
  packet "$uncut" 8
  sound=$((offset + size))
  uncut_size=$(stat -c %s "$uncut")
  if [ "$((uncut_size - sound))" -lt 100 ]; then
    log "${uncut##*/} holds no sound after its last picture"
    exit 1
  fi
  truncated "$uncut" $(((sound + uncut_size) / 2)) \
    "damaged-cut-in-the-sound-$edits-an-edit-list.mp4"
  if [ "$edits" = without ]; then
    truncated "$uncut" "$offset" damaged-cut-before-the-last-picture-without-an-edit-list.mp4
    truncated "$uncut" $((offset + size / 2)) \
      damaged-cut-in-the-last-picture-without-an-edit-list.mp4
  fi
done
# The fragmented file with an edit list above, cut in the moof box of its second fragment, 4 bytes
# into the traf box of the video. FFmpeg opens it. It refuses a file cut inside a trun box, and
# after that box the pictures of the fragment lie past the end of the file.
in_fragments="$media/edit-list-in-a-fragmented-file.mp4"
truncated "$in_fragments" "$(offsets_of "$in_fragments" "74 72 61 66" | tail -n 1)" \
  damaged-cut-in-a-fragment-header-with-an-edit-list.mp4
# Cut files whose edit list decides which pictures a time range holds: 1 s of grey, then 17 frames
# that switch between white and black, then grey up to 2 s, with sound up to 2.6 s. The edit list
# starts 1 s in, so the flashing is shown from 0 s, and without the list from 1 s. The cut is in the
# sound after the last picture. In a second copy of each file the edit list box states 2 edits and
# holds 1.
late_edit="$scratch/late-edit.mp4"
log "${late_edit##*/}"
ff -f lavfi -i "color=gray:s=64x64:r=25:d=2" -f lavfi -i "sine=r=48000:d=2.6" -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -flags:a +bitexact -pix_fmt yuv420p \
  -vf "geq=lum='if(between(N\\,25\\,41)\\,if(mod(N\\,2)\\,235\\,16)\\,126)':cb=128:cr=128" \
  -c:v libx264 -preset medium -crf 20 -bf 2 -g 25 -c:a aac -movflags +faststart \
  -video_track_timescale 90000 "$late_edit"
ff -i "$late_edit" -c copy -movflags +frag_keyframe+empty_moov+default_base_moof \
  -map_metadata -1 -fflags +bitexact "$scratch/late-edit-fragments.mp4"
# FFmpeg's edit starts at frame 0, 7,200 ticks into the media. This one starts at frame 25.
media="$scratch" edited "$late_edit" whole-cut-with-a-late-edit-list.mp4 \
  "00 00 03 e8 00 01 7b b0 00 01 00 00"
media="$scratch" with_an_edit_list "$scratch/late-edit-fragments.mp4" \
  whole-fragmented-cut-with-a-late-edit-list.mp4 90000
# FFmpeg leaves out the 25 packets before the edit, but in a fragmented file it applies no edit list.
for name in cut fragmented-cut; do
  whole="$scratch/whole-$name-with-a-late-edit-list.mp4"
  last_packet=49
  if [ "$name" = cut ]; then last_packet=24; fi
  packet "$whole" "$last_packet"
  whole_size=$(stat -c %s "$whole")
  if [ "$((whole_size - 100))" -le "$((offset + size))" ]; then
    log "${whole##*/} holds too little sound after its last picture"
    exit 1
  fi
  truncated "$whole" $((whole_size - 100)) "damaged-$name-with-a-late-edit-list.mp4"
  unreadable="damaged-$name-with-an-edit-list-stating-2-edits-and-holding-1.mp4"
  log "$unreadable"
  cp "$media/damaged-$name-with-a-late-edit-list.mp4" "$media/$unreadable"
  written_over "$unreadable" \
    $(($(offsets_of "$media/$unreadable" "65 6c 73 74" | sed -n 1p) + 8)) '\x00\x00\x00\x02'
done
# The movie box of two copies states 8 bytes, the size of its header, so the track lies outside it. FFmpeg
# still reads the track.
log track-outside-the-movie-box-with-a-late-edit-list.mp4
cp "$scratch/whole-cut-with-a-late-edit-list.mp4" \
  "$media/track-outside-the-movie-box-with-a-late-edit-list.mp4"
log damaged-cut-with-the-track-outside-the-movie-box.mp4
cp "$media/damaged-cut-with-a-late-edit-list.mp4" \
  "$media/damaged-cut-with-the-track-outside-the-movie-box.mp4"
for name in track-outside-the-movie-box-with-a-late-edit-list.mp4 \
  damaged-cut-with-the-track-outside-the-movie-box.mp4; do
  written_over "$name" $(($(offsets_of "$media/$name" "6d 6f 6f 76" | sed -n 1p) - 4)) \
    '\x00\x00\x00\x08'
done
# Two frames that nothing depends on swap their times, so the decoder shows them out of the
# order their times give.
retimed times-out-of-order.mp4 \
  "pts='if(eq(N\\,2)\\,PTS+3600\\,if(eq(N\\,3)\\,PTS-3600\\,PTS))'"
# Two segments made on their own that overlap by one frame, joined byte for byte: the first
# frame of the second has the time of the last frame of the first. The ffmpeg program moves that
# time on by one tick when it writes the joined stream to an MP4 file.
encode "$scratch/segment-0.ts" yuv420p 64x32 9 "${only_p_frames[@]}" -f mpegts
encode "$scratch/segment-1.ts" yuv420p 64x32 9 "${only_p_frames[@]}" -f mpegts \
  -output_ts_offset 0.32
cat "$scratch/segment-0.ts" "$scratch/segment-1.ts" >"$scratch/overlap.ts"
log times-one-tick-apart-at-a-join.mp4
ff -i "$scratch/overlap.ts" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/times-one-tick-apart-at-a-join.mp4"
# The same overlap where nothing moves it: from frame 9 on every time is one frame early, so
# frame 9 has the time of frame 8. Matroska stores no decoding times.
mapfile -t twice_p < <(printf '%s\n' -stream_loop 1; raw yuv420p 64x32)
log times-step-back-at-a-join.mkv
ff "${twice_p[@]}" -frames:v 18 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact "${only_p_frames[@]}" -bsf:v "setts=ts='if(gte(N\\,9)\\,TS-1\\,TS)'" \
  "$media/times-step-back-at-a-join.mkv"
# The HLS segments of one stream joined without the middle one: the time jumps on at the join.
mapfile -t thrice < <(printf '%s\n' -stream_loop 2; raw yuv420p 64x32)
mkdir "$scratch/segments"
log times-gap-at-a-join.mp4
ff "${thrice[@]}" -frames:v 27 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact "${only_p_frames[@]}" -f hls -hls_time 0.36 -hls_playlist_type vod \
  -hls_segment_filename "$scratch/segments/%d.ts" "$scratch/segments/index.m3u8"
cat "$scratch/segments/0.ts" "$scratch/segments/2.ts" >"$scratch/gap.ts"
ff -i "$scratch/gap.ts" -c copy -map_metadata -1 -fflags +bitexact "$media/times-gap-at-a-join.mp4"

# --- A packet without data --------------------------------------------------------------------
# Only Theora gives a packet without data a meaning. NUT writes the size of a small frame in
# the two bytes before it: 129 and 0 for the 128 bytes of a grey frame. The copy states 128
# and 0 there, which is the size 0, and leaves the bytes of its third frame out.
nut="$media/raw-gray.nut"
packet "$nut" 2
log damaged-empty-packet.nut
if [ "$(od -An -tu1 -j"$((offset - 2))" -N2 "$nut" | tr -s ' ')" != " 129 0" ]; then
  log "raw-gray.nut does not store the size of its third frame where this script expects it"
  exit 1
fi
{
  head -c "$((offset - 2))" "$nut"
  printf '\200\000'
  tail -c "+$((offset + size + 1))" "$nut"
} >"$media/damaged-empty-packet.nut"

# --- Zero stuffing after the last slice of an MPEG-1 picture -----------------------------------
# MPEG-1 video allows zero bytes before a start code. mpeg1.m1v has groups of pictures of three,
# four and two frames with B pictures, and two slices to a picture; its packets 0 to 8 hold one
# picture each, with the headers before it. Its group time codes count its pictures, so the
# decoder can tell stuffing from a picture overwritten with zeros. The high scene change
# threshold keeps the encoder from starting a group where the picture changes.
encode mpeg1.m1v yuv420p 64x32 9 -c:v mpeg1video -q:v 2 -g 4 -bf 1 -sc_threshold 1000000000 \
  -slices 2 -f mpeg1video
mpeg1="$media/mpeg1.m1v"
packet "$mpeg1" 3
# The encoder starts every group with a sequence header, as the clip has one after its stuffing.
if [ "$(od -An -tx1 -j"$offset" -N4 "$mpeg1" | tr -d ' ')" != "000001b3" ]; then
  log "the second group of mpeg1.m1v does not start with a sequence header"
  exit 1
fi
stuffing_bytes=324
# Octal escapes for printf of a run of bytes. Arguments: how many, and the byte as three octal
# digits.
run_of() {
  local left
  for ((left = $1; left > 0; left--)); do
    printf '\\%s' "$2"
  done
}
# Copies a file with bytes put in at a byte offset. Arguments: the file, the offset, the bytes
# as octal escapes for printf, and the name of the copy.
inserted_at() {
  log "$4"
  {
    head -c "$2" "$1"
    # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
    printf "$3"
    tail -c "+$(($2 + 1))" "$1"
  } >"$media/$4"
}
# The same before one of the file's packets, or at its end. Arguments: the file, the packet or
# "end", the bytes and the name of the copy.
inserted() {
  local at
  at=$(stat -c %s "$1")
  if [ "$2" != end ]; then
    packet "$1" "$2"
    at=$offset
  fi
  inserted_at "$1" "$at" "$3" "$4"
}
# Zero bytes as an old encoder wrote them in a clip of the media repository.
stuffing=$(run_of "$stuffing_bytes" 000)
# After the last picture of the first group and after a picture in the middle of the second
# group: the pictures shown after the zeros are numbered on.
inserted "$mpeg1" 3 "$stuffing" mpeg1-zero-stuffing-after-the-last-slice.m1v
inserted "$mpeg1" 6 "$stuffing" mpeg1-zero-stuffing-in-the-middle-of-a-group.m1v
# In the last group, before its last packet and after it. The stream shows every picture the
# temporal references number.
inserted "$mpeg1" 8 "$stuffing" mpeg1-zero-stuffing-in-the-last-group.m1v
inserted "$mpeg1" end "$stuffing" mpeg1-zero-stuffing-after-the-last-picture.m1v
# Every bit set, and only the first bit set.
inserted "$mpeg1" 3 "$(run_of "$stuffing_bytes" 377)" damaged-bits-after-the-last-slice.m1v
inserted "$mpeg1" 3 "\\200$(run_of "$((stuffing_bytes - 1))" 000)" \
  damaged-bit-in-the-stuffing-after-the-last-slice.m1v
# One bit set after the first 100 of the zero bytes. FFmpeg looks at 23 bits after the last
# macroblock of a picture and decodes this file without an error.
inserted "$mpeg1" 3 "$(run_of 100 000)\\200$(run_of "$((stuffing_bytes - 101))" 000)" \
  damaged-bit-late-in-the-stuffing-after-the-last-slice.m1v

# Copies a file with zeros in place of byte ranges. Arguments: the file, the name of the copy,
# then offset and size of each range.
zeroed() {
  log "$2"
  local copy="$media/$2"
  cp "$1" "$copy"
  shift 2
  while [ "$#" -gt 0 ]; do
    head -c "$2" /dev/zero | dd of="$copy" bs=1 seek="$1" conv=notrunc 2>/dev/null
    shift 2
  done
}
# The byte ranges of packets of a file. Arguments: the file, then the packets.
packets() {
  local file=$1 number
  shift
  for number in "$@"; do
    packet "$file" "$number"
    printf '%s %s ' "$offset" "$size"
  done
}
# Animated images whose frames state a delay of 0, which FFmpeg and browsers show for 100 ms.
# A GIF's delay is the 16 bits after the flags of a graphic control extension, `21 f9 04`, and a
# WebP's the 24 bits 12 bytes into the data of an `ANMF` chunk, after its 8 bytes of header.
delay_ranges=()
controls=$(offsets_of "$media/gif-delays-of-20-ms.gif" "21 f9 04")
for control in $controls; do
  delay_ranges+=($((control + 4)) 2)
done
zeroed "$media/gif-delays-of-20-ms.gif" gif-delays-of-0-ms.gif "${delay_ranges[@]}"
delay_ranges=()
frames=$(offsets_of "$media/webp-delays-of-20-ms.webp" "41 4e 4d 46")
for frame in $frames; do
  delay_ranges+=($((frame + 20)) 3)
done
zeroed "$media/webp-delays-of-20-ms.webp" webp-delays-of-0-ms.webp "${delay_ranges[@]}"
# shellcheck disable=SC2046 # the ranges are words on purpose
{
  zeroed "$mpeg1" damaged-zeros-for-a-picture-in-the-middle-of-a-group.m1v $(packets "$mpeg1" 5)
  zeroed "$mpeg1" damaged-zeros-for-the-first-picture-of-a-group.m1v $(packets "$mpeg1" 3)
  zeroed "$mpeg1" damaged-zeros-for-the-last-picture-of-a-group.m1v $(packets "$mpeg1" 6)
  zeroed "$mpeg1" damaged-zeros-for-a-whole-group.m1v $(packets "$mpeg1" 3 4 5 6)
  zeroed "$mpeg1" damaged-zeros-for-two-pictures.m1v $(packets "$mpeg1" 5 6)
  # Zeros in place of the last picture of the stream leave a stream that stops one picture
  # earlier, which gets a verdict without the zeros too.
  zeroed "$mpeg1" accepted-zeros-for-the-last-picture.m1v $(packets "$mpeg1" 8)
}
# Where a start code first begins in a packet of an MPEG video file, counted in bytes from the
# start of the packet. Arguments: the file, the packet, then the start code as hex digits, prefix
# included.
bytes_before() {
  local hex before
  packet "$1" "$2"
  hex=$(od -An -v -tx1 -j "$offset" -N "$size" "$1" | tr -d ' \n')
  before=${hex%%"$3"*}
  if [ "$before" = "$hex" ] || [ $((${#before} % 2)) -ne 0 ]; then
    log "packet $2 of $(basename "$1") holds no start code $3"
    exit 1
  fi
  printf '%s' $((${#before} / 2))
}
# The two slices of packet 5: the first from its start code to the second's, the second from
# its start code to the end of the packet.
first_slice=$(bytes_before "$mpeg1" 5 00000101)
last_slice=$(bytes_before "$mpeg1" 5 00000102)
packet "$mpeg1" 5
zeroed "$mpeg1" damaged-zeros-for-the-first-slice-of-a-picture.m1v "$((offset + first_slice))" \
  "$((last_slice - first_slice))"
zeroed "$mpeg1" damaged-zeros-for-the-last-slice-of-a-picture.m1v "$((offset + last_slice))" \
  "$((size - last_slice))"
# The sequence header that starts packet 3, up to the group header after it. The zeros follow
# the last picture of the first group as stuffing would, and every picture is still there.
group_header=$(bytes_before "$mpeg1" 3 000001b8)
packet "$mpeg1" 3
zeroed "$mpeg1" damaged-zeros-for-a-sequence-header.m1v "$offset" "$group_header"
# Sets the pictures of the time code in the group header of a packet, the 6 bits that end 7 bits
# before the end of the 4 bytes after the start code, and then zeros in place of another packet.
# Packets are counted before the zeros, which the parser joins to the packet before them.
# Arguments: the source, the name of the copy, the packet with the group header, the count and
# the packet to overwrite.
recounted() {
  local copy="$media/$2"
  log "$2"
  cp "$1" "$copy"
  recount "$copy" "$3" "$4"
  packet "$copy" "$5"
  head -c "$size" /dev/zero | dd of="$copy" bs=1 seek="$offset" conv=notrunc 2>/dev/null
}
# Sets the pictures of the time code in the group header of a packet. Arguments: the file, the
# packet, the count.
recount() {
  local at hex bits
  at=$(bytes_before "$1" "$2" 000001b8)
  packet "$1" "$2"
  at=$((offset + at + 4))
  hex=$(od -An -tx1 -j "$at" -N4 "$1" | tr -d ' ')
  bits=$(((16#$hex & ~(63 << 7)) | ($3 << 7)))
  # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
  printf "$(printf '\\%03o' $((bits >> 24 & 255)) $((bits >> 16 & 255)) $((bits >> 8 & 255)) \
    $((bits & 255)))" | dd of="$1" bs=1 seek="$at" conv=notrunc 2>/dev/null
}
# Zeros in place of the P picture of the first group, coded I0 P2 B1, and the second group's time
# code set to 2 to match: the temporal references of what is left are 0 and 1, but the B picture
# would be shown before the I picture.
recounted "$mpeg1" damaged-zeros-and-a-matching-time-code-before-a-b-picture.m1v 3 2 1

# Three encodings joined: six pictures in groups at time codes 00:00:00:00 and 00:00:00:03, three
# whose time code starts again at 00:00:00:00, as an inserted clip may, and three at 00:00:00:06.
# With zeros in place of the middle one, or of a sequence end code between the first and the
# last, and the zeros left out, the file is the join of the first and the last byte for byte: a
# stream that the standard allows as it is, which every player shows the same.
joined=(-c:v mpeg1video -q:v 2 -g 3 -bf 0 -sc_threshold 1000000000 -f mpeg1video)
encode "$scratch/joined-first.m1v" yuv420p 64x32 6 "${joined[@]}"
encode "$scratch/joined-middle.m1v" yuv420p 64x32 3 "${joined[@]}" -timecode 00:00:00:00
encode "$scratch/joined-last.m1v" yuv420p 64x32 3 "${joined[@]}" -timecode 00:00:00:06
log mpeg1-joined.m1v
cat "$scratch/joined-first.m1v" "$scratch/joined-last.m1v" >"$media/mpeg1-joined.m1v"
log accepted-zeros-for-a-joined-clip.m1v
{
  cat "$scratch/joined-first.m1v"
  head -c "$(stat -c %s "$scratch/joined-middle.m1v")" /dev/zero
  cat "$scratch/joined-last.m1v"
} >"$media/accepted-zeros-for-a-joined-clip.m1v"
log accepted-zeros-for-a-sequence-end-code.m1v
{
  cat "$scratch/joined-first.m1v"
  head -c 4 /dev/zero
  cat "$scratch/joined-last.m1v"
} >"$media/accepted-zeros-for-a-sequence-end-code.m1v"
# Zeros in place of the last picture of the first group, coded I0 P1 P2, and the second group's
# time code set to 2 to match: with the zeros left out, the time codes count the pictures there
# are, and every player shows the same five.
recounted "$scratch/joined-first.m1v" accepted-zeros-and-a-matching-time-code-for-the-last-picture.m1v \
  3 2 2

# --- Zero stuffing after the last slice of an MPEG-2 picture -----------------------------------
# mpeg2.m2v has the groups, pictures and slices of mpeg1.m1v. The same copies of it: 324 zero
# bytes after the last picture of the first group and after a picture in the middle of the
# second, and zeros in place of a picture in the middle of a group.
encode mpeg2.m2v yuv420p 64x32 9 -c:v mpeg2video -q:v 2 -g 4 -bf 1 -sc_threshold 1000000000 \
  -slices 2 -f mpeg2video
mpeg2="$media/mpeg2.m2v"
inserted "$mpeg2" 3 "$stuffing" mpeg2-zero-stuffing-after-the-last-slice.m2v
inserted "$mpeg2" 6 "$stuffing" mpeg2-zero-stuffing-in-the-middle-of-a-group.m2v
# shellcheck disable=SC2046 # the ranges are words on purpose
zeroed "$mpeg2" damaged-zeros-for-a-picture-in-the-middle-of-a-group.m2v $(packets "$mpeg2" 5)
# 16 zero bytes between the two slices of a picture: one fewer than the headers of an MPEG-2
# picture take, so no other picture can have started in their place.
second_slice=$(bytes_before "$mpeg2" 5 00000102)
packet "$mpeg2" 5
inserted_at "$mpeg2" "$((offset + second_slice))" "$(run_of 16 000)" \
  mpeg2-zero-stuffing-between-two-slices.m2v
# What FFmpeg's encoder writes at a constant bit rate: it fills each picture up to the rate with
# zero bytes. At 200 kbit/s the pictures of this size need less, and most get some hundred zero
# bytes after their last slice.
encode mpeg2-constant-bit-rate.m2v yuv420p 64x32 9 -c:v mpeg2video -b:v 200k -minrate 200k \
  -maxrate 200k -bufsize 40k -g 4 -bf 1 -sc_threshold 1000000000 -f mpeg2video
# That file cut in the first slice of its last picture, as a recording that stops in the middle
# of a picture is. The zero bytes after the picture before then end the stream that is left.
constant_rate="$media/mpeg2-constant-bit-rate.m2v"
first_slice=$(bytes_before "$constant_rate" 8 00000101)
last_slice=$(bytes_before "$constant_rate" 8 00000102)
packet "$constant_rate" 8
truncated "$constant_rate" "$((offset + (first_slice + last_slice) / 2))" \
  cut-in-the-last-picture-at-a-constant-bit-rate.m2v

# --- A sequence end code after the last slice of a picture -------------------------------------
# MPEG-1 and MPEG-2 video end a sequence with the code 00 00 01 B7, which FFmpeg's encoder does
# not write.
joined_mpeg2=("${joined[@]/mpeg1video/mpeg2video}")
encode "$scratch/joined-first.m2v" yuv420p 64x32 6 "${joined_mpeg2[@]}"
encode "$scratch/joined-last.m2v" yuv420p 64x32 3 "${joined_mpeg2[@]}" -timecode 00:00:00:06
log mpeg2-joined.m2v
cat "$scratch/joined-first.m2v" "$scratch/joined-last.m2v" >"$media/mpeg2-joined.m2v"
# Zeros from the second slice of the second picture of the first file to the second slice of
# its third picture, both P pictures. The parser makes one packet of what is left, and FFmpeg
# decodes one picture out of the upper half of the one and the lower half of the other, with no
# error.
first_joined="$scratch/joined-first.m2v"
upper_half=$(bytes_before "$first_joined" 1 00000102)
packet "$first_joined" 1
from=$((offset + upper_half))
lower_half=$(bytes_before "$first_joined" 2 00000102)
packet "$first_joined" 2
zeroed "$first_joined" damaged-zeros-from-the-middle-of-a-picture-to-the-middle-of-the-next.m2v \
  "$from" "$((offset + lower_half - from))"
end_code='\000\000\001\267'
# Writes the end code fixtures of one video format. Arguments: the plain file, the first and the
# last part of the joined file, and the extension.
end_codes() {
  local plain=$1 first_part=$2 last_part=$3 extension=$4 format
  format=${extension#m}
  format="mpeg${format%v}"
  # At the end of the stream, and between two joined sequences: the same pictures as without.
  inserted "$plain" end "$end_code" "$format-ending-with-a-sequence-end-code.$extension"
  log "$format-joined-with-a-sequence-end-code.$extension"
  {
    cat "$first_part"
    # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
    printf "$end_code"
    cat "$last_part"
  } >"$media/$format-joined-with-a-sequence-end-code.$extension"
  # Before the second group of pictures, which is open: its B picture after the I picture
  # predicts from the picture before the code.
  inserted "$plain" 3 "$end_code" "unproven-sequence-end-code-before-an-open-group.$extension"
  # A set bit between the last slice and the code.
  inserted "$plain" end "\\200$end_code" "damaged-bit-before-a-sequence-end-code.$extension"
  # The last slice of the last picture cut in the middle, then the code.
  log "damaged-cut-in-the-last-slice-before-a-sequence-end-code.$extension"
  local slice
  slice=$(bytes_before "$plain" 8 00000102)
  packet "$plain" 8
  {
    head -c "$((offset + (slice + size) / 2))" "$plain"
    # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
    printf "$end_code"
  } >"$media/damaged-cut-in-the-last-slice-before-a-sequence-end-code.$extension"
  # The code written over 4 bytes in the middle of the last slice of the sixth picture.
  local copy="$media/damaged-sequence-end-code-in-a-slice.$extension"
  log "${copy##*/}"
  cp "$plain" "$copy"
  slice=$(bytes_before "$plain" 5 00000102)
  packet "$plain" 5
  # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
  printf "$end_code" | dd of="$copy" bs=1 seek="$((offset + (slice + size) / 2))" conv=notrunc \
    2>/dev/null
}
end_codes "$mpeg1" "$scratch/joined-first.m1v" "$scratch/joined-last.m1v" m1v
end_codes "$mpeg2" "$scratch/joined-first.m2v" "$scratch/joined-last.m2v" m2v
# Sequences after the code with other parameters than the one before, which FFmpeg reads as a
# repeat of that one and keeps fields of: a sequence that sets low_delay, after mpeg2.m2v and
# before it, a sequence of interlaced frames 8 lines high after progressive ones, at a height
# where FFmpeg sets itself up anew and drops the picture it holds back, and an MPEG-1 sequence
# after an MPEG-2 one.
encode "$scratch/low-delay.m2v" yuv420p 64x32 3 "${joined_mpeg2[@]}" -flags +low_delay \
  -timecode 00:00:00:09
encode "$scratch/8-lines.m2v" yuv420p 16x8 6 "${joined_mpeg2[@]}"
encode "$scratch/8-lines-interlaced.m2v" yuv420p 16x8 3 "${joined_mpeg2[@]}" \
  -flags +ilme+ildct -timecode 00:00:00:06
for parts in "$mpeg2 $scratch/low-delay.m2v before-a-low-delay-sequence" \
  "$scratch/low-delay.m2v $mpeg2 after-a-low-delay-sequence" \
  "$scratch/8-lines.m2v $scratch/8-lines-interlaced.m2v before-interlaced-frames" \
  "$mpeg2 $scratch/joined-last.m1v before-an-mpeg-1-sequence"; do
  read -r first_part last_part name <<<"$parts"
  name="unproven-sequence-end-code-$name.m2v"
  log "$name"
  {
    cat "$first_part"
    # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
    printf "$end_code"
    cat "$last_part"
  } >"$media/$name"
done
# A picture of three rows of macroblocks without the slice of its last row, then the code, zero
# bytes and a new sequence. The code stays, as zeros follow it, and lets the slice before end
# cleanly; FFmpeg's error concealment then lets the last row of an MPEG-2 picture go missing
# without an error when the picture has an odd number of rows.
three_rows=("${joined_mpeg2[@]}" -vf crop=16:48:0:0)
encode "$scratch/three-rows.m2v" yuv420p 16x576 6 "${three_rows[@]}"
encode "$scratch/three-rows-last.m2v" yuv420p 16x576 3 "${three_rows[@]}" -timecode 00:00:00:06
log damaged-last-row-missing-before-a-sequence-end-code.m2v
last_row=$(bytes_before "$scratch/three-rows.m2v" 5 00000103)
packet "$scratch/three-rows.m2v" 5
{
  head -c "$((offset + last_row))" "$scratch/three-rows.m2v"
  # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
  printf "$end_code"
  head -c 8 /dev/zero
  cat "$scratch/three-rows-last.m2v"
} >"$media/damaged-last-row-missing-before-a-sequence-end-code.m2v"

# --- A sequence end code FFmpeg reads past, and a sequence header that changes ----------------
# FFmpeg reads past a code that does not end a packet right after a slice, and reads a sequence
# header after it, or one without a code before it, as a repeat of the sequence before: it keeps
# low_delay, and decodes an MPEG-1 sequence with the coding of coefficients of an MPEG-2 one.
# The first part uses that coding: a DC precision of 10 bits, the non-linear quantiser scale,
# the alternate scan and the other table of intra coefficients.
encode "$scratch/mpeg2-tools.m2v" yuv420p 64x32 6 "${joined_mpeg2[@]}" -qmax 28 -dc 10 \
  -non_linear_quant 1 -alternate_scan 1 -intra_vlc 1
tools="$scratch/mpeg2-tools.m2v"
mpeg1_last="$scratch/joined-last.m1v"
user_data='\000\000\001\262\125'
sequence_error_code='\000\000\001\264'
# Copies the first file, the bytes and the second file one after the other. Arguments: the first
# file, the bytes as octal escapes for printf, the second file and the name of the copy.
joined_with() {
  log "$4"
  {
    cat "$1"
    # shellcheck disable=SC2059 # the format string is octal escapes of the bytes
    printf "$2"
    cat "$3"
  } >"$media/$4"
}
joined_with "$tools" "$user_data$end_code" "$mpeg1_last" \
  unproven-sequence-end-code-after-user-data.m2v
joined_with "$tools" "$sequence_error_code$end_code" "$mpeg1_last" \
  unproven-sequence-end-code-after-a-sequence-error-code.m2v
joined_with "$tools" "" "$mpeg1_last" unproven-mpeg-1-sequence-after-mpeg-2-without-an-end-code.m2v
joined_with "$mpeg2" "" "$scratch/low-delay.m2v" unproven-low-delay-sequence-without-an-end-code.m2v
# At the end of the stream nothing follows the code, but the syntax has no user data after the
# last slice of a picture.
joined_with "$mpeg2" "$user_data$end_code" /dev/null \
  unproven-user-data-and-a-sequence-end-code-at-the-end.m2v
# A repeated sequence header may load other quantiser matrices, and FFmpeg loads them anew.
encode "$scratch/flat-matrix.m2v" yuv420p 64x32 3 "${joined_mpeg2[@]}" -timecode 00:00:00:06 \
  -intra_matrix "$(printf '16,%.0s' {1..63})16"
joined_with "$scratch/joined-first.m2v" "" "$scratch/flat-matrix.m2v" \
  mpeg2-joined-with-other-quantiser-matrices.m2v

# Matroska stores packets as they are given, but FFmpeg's parser ends a packet after each code
# and the ffmpeg program drops a packet that comes before the first key frame, so these files
# are written here: an EBML header, a segment and a cluster of unknown size, one track, and a
# simple block per packet, 40 ms apart. Arguments: the name, the codec ID, the width, the
# height, a file with the decoder configuration the track stores or an empty string for none,
# then the packets as files.
ebml() {
  # An element ID in hex, then its content from standard input, with the size in 8 bytes.
  local content
  content=$(od -An -v -tx1 | tr -d ' \n')
  printf '%s01%014x%s' "$1" $((${#content} / 2)) "$content"
}
unsigned() {
  # An element ID in hex and a number of up to 4 bytes.
  printf '%s84%08x' "$1" "$2"
}
hex_bytes() {
  # Hex digits from standard input as the bytes they stand for.
  xxd -r -p
}
text() {
  # An element ID in hex and a string of up to 127 bytes.
  printf '%s%02x' "$1" $((0x80 | ${#2}))
  printf '%s' "$2" | od -An -v -tx1 | tr -d ' \n'
}
matroska() {
  local name=$1 codec=$2 width=$3 height=$4 private=$5 timestamp=0 header tracks
  shift 5
  log "$name"
  header=$({
    unsigned 4286 1
    unsigned 42f7 1
    unsigned 42f2 4
    unsigned 42f3 8
    text 4282 matroska
    unsigned 4287 4
    unsigned 4285 2
  } | hex_bytes | ebml 1a45dfa3)
  tracks=$({
    unsigned d7 1
    unsigned 73c5 1
    unsigned 83 1
    text 86 "$codec"
    if [ -n "$private" ]; then
      ebml 63a2 <"$private"
    fi
    {
      unsigned b0 "$width"
      unsigned ba "$height"
      # PixelCropLeft, PixelCropTop, PixelCropRight and PixelCropBottom, when CROP names them.
      if [ -n "${CROP:-}" ]; then
        read -r left top right bottom <<<"$CROP"
        unsigned 54cc "$left"
        unsigned 54bb "$top"
        unsigned 54dd "$right"
        unsigned 54aa "$bottom"
      fi
    } | hex_bytes | ebml e0
  } | hex_bytes | ebml ae | hex_bytes | ebml 1654ae6b)
  {
    printf '%s' "$header"
    printf '1853806701ffffffffffffff'
    { unsigned 2ad7b1 1000000; } | hex_bytes | ebml 1549a966
    printf '%s' "$tracks"
    printf '1f43b67501ffffffffffffff'
    unsigned e7 0
    for block in "$@"; do
      { printf '81%04x80' "$timestamp"; od -An -v -tx1 "$block" | tr -d ' \n'; } |
        hex_bytes | ebml a3
      timestamp=$((timestamp + 40))
    done
  } | hex_bytes >"$media/$name"
}
# Splits an elementary stream into one file per packet, as FFmpeg's parser cuts it. Arguments:
# the stream and the directory for the packets, which it names 000, 001 and so on.
split_packets() {
  mkdir -p "$2"
  local number=0 pos size
  while IFS='|' read -r size pos; do
    bytes_of "$1" "${pos#pos=}" "${size#size=}" \
      >"$2/$(printf '%03d' "$number")"
    number=$((number + 1))
  done < <(ffprobe -v error -f mpegvideo -show_entries packet=size,pos -of compact=p=0 "$1")
}
split_packets "$tools" "$scratch/tools-packets"
split_packets "$mpeg1_last" "$scratch/mpeg1-packets"
# shellcheck disable=SC2059 # the format string is octal escapes of the bytes
printf "$end_code" >"$scratch/end-code"
cat "$scratch/end-code" "$scratch/mpeg1-packets/000" >"$scratch/end-code-first"
matroska unproven-sequence-end-code-at-the-start-of-a-packet.mkv V_MPEG2 64 32 "" \
  "$scratch"/tools-packets/* "$scratch/end-code-first" "$scratch"/mpeg1-packets/00[1-9]
matroska unproven-sequence-end-code-alone-in-a-packet.mkv V_MPEG2 64 32 "" \
  "$scratch"/tools-packets/* "$scratch/end-code" "$scratch"/mpeg1-packets/*
# FFmpeg reads each Matroska packet on its own. It misses a start code cut between two, and drops
# without an error the slices of a packet whose picture header is in the packet before: here the
# sequence header of the last part of the MPEG-1 join cut after its prefix, and the second
# picture of the MPEG-2 join cut before its first slice.
mpeg1_joined_packets="$scratch/joined-packets"
split_packets "$media/mpeg1-joined.m1v" "$mpeg1_joined_packets"
cat "$mpeg1_joined_packets/005" <(head -c 3 "$mpeg1_joined_packets/006") \
  >"$scratch/ending-in-a-prefix"
tail -c +4 "$mpeg1_joined_packets/006" >"$scratch/after-the-prefix"
matroska unproven-start-code-cut-between-two-packets.mkv V_MPEG1 64 32 "" \
  "$mpeg1_joined_packets"/00[0-4] "$scratch/ending-in-a-prefix" "$scratch/after-the-prefix" \
  "$mpeg1_joined_packets"/00[7-8]
mpeg2_joined_packets="$scratch/mpeg2-joined-packets"
split_packets "$media/mpeg2-joined.m2v" "$mpeg2_joined_packets"
slice_start=$(bytes_before "$media/mpeg2-joined.m2v" 1 00000101)
head -c "$slice_start" "$mpeg2_joined_packets/001" >"$scratch/picture-header"
tail -c "+$((slice_start + 1))" "$mpeg2_joined_packets/001" >"$scratch/picture-slices"
matroska unproven-picture-cut-before-its-first-slice.mkv V_MPEG2 64 32 "" \
  "$mpeg2_joined_packets/000" "$scratch/picture-header" "$scratch/picture-slices" \
  "$mpeg2_joined_packets"/00[2-8]
# The decoder configuration of a Matroska track is the first sequence FFmpeg reads: an MPEG-2
# sequence header and sequence extension before the last part of the MPEG-1 join, whose own
# header has the same values but no extension.
head -c "$(bytes_before "$media/mpeg2-joined.m2v" 0 000001b8)" "$media/mpeg2-joined.m2v" \
  >"$scratch/mpeg-2-configuration"
matroska unproven-mpeg-2-configuration-for-an-mpeg-1-stream.mkv V_MPEG1 64 32 \
  "$scratch/mpeg-2-configuration" "$mpeg1_joined_packets"/00[6-8]
# FFmpeg decodes the first picture of a Matroska packet and may drop a second with no more than
# a warning: here the last two pictures of the MPEG-1 join share one packet.
cat "$mpeg1_joined_packets"/00[7-8] >"$scratch/two-pictures"
matroska unproven-two-frames-in-one-packet.mkv V_MPEG1 64 32 "" \
  "$mpeg1_joined_packets"/00[0-6] "$scratch/two-pictures"
# FFmpeg decodes every picture after user data that holds the mark of the TMPGEnc encoder with a
# workaround for that encoder's streams: here such user data follows the first sequence header
# of mpeg1.m1v.
log unproven-encoder-mark-in-user-data.m1v
first_group=$(bytes_before "$mpeg1" 0 000001b8)
{
  head -c "$first_group" "$mpeg1"
  printf '\0\0\1\262\0\0\0\0\0TMPGEXS\0'
  head -c 20 /dev/zero
  tail -c "+$((first_group + 1))" "$mpeg1"
} >"$media/unproven-encoder-mark-in-user-data.m1v"

# --- MPEG-1 and MPEG-2 video outside the set seizurecheck reads -----------------------------------
# docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md has the set.
# FFmpeg decodes each of the unproven- files here without an error, but for the field picture.
three_rows_stream="$scratch/three-rows.m2v"
# Copies a file without some of its bytes. Arguments: the source, the offset and the size of the
# bytes to leave out, and the name of the copy.
without() {
  log "$4"
  {
    head -c "$2" "$1"
    tail -c "+$(($2 + $3 + 1))" "$1"
  } >"$media/$4"
}
# Copies a file with bytes of a file put in at an offset. Arguments: the source, the
# offset, the file the bytes come from, their offset and size there, and the name of the copy.
spliced() {
  log "$6"
  {
    head -c "$2" "$1"
    bytes_of "$3" "$4" "$5"
    tail -c "+$(($2 + 1))" "$1"
  } >"$media/$6"
}
# Copies a file with bits of one byte cleared and set. Arguments: the source, the offset of the
# byte, the bits to keep and the bits to set as numbers, and the name of the copy.
rewritten() {
  log "$5"
  cp "$1" "$media/$5"
  local byte
  byte=$(od -An -tu1 -j"$2" -N1 "$1")
  # shellcheck disable=SC2059 # the format string is the octal escape of the new byte
  printf "\\$(printf '%o' $(((byte & $3) | $4)))" |
    dd of="$media/$5" bs=1 seek="$2" conv=notrunc status=none
}
# Copies a file up to an offset, then bytes of a file and two zero bytes. Without the zero
# bytes FFmpeg reads beyond the end of the last slice and reports that; two are fewer than the
# four that must be shown to be stuffing. Arguments: the source, the offset, the file the bytes
# after it come from, their offset and size there, and the name of the copy.
ending_with() {
  log "$6"
  {
    head -c "$2" "$1"
    bytes_of "$3" "$4" "$5"
    head -c 2 /dev/zero
  } >"$media/$6"
}
# The last picture of a stream of three macroblock rows without the slice of its last row, as
# a recording that stops between two slices is. FFmpeg's error concealment lets the last row of
# an MPEG-2 picture with an odd number of rows go missing without an error, so seizurecheck leaves
# the picture out itself. damaged-last-row-missing-before-a-sequence-end-code.m2v has the same
# picture where the stream goes on.
last_row=$(bytes_before "$three_rows_stream" 5 00000103)
second_row=$(bytes_before "$three_rows_stream" 5 00000102)
packet "$three_rows_stream" 5
ending_with "$three_rows_stream" "$((offset + last_row))" /dev/null 0 0 \
  cut-before-the-last-row.m2v
# The same picture with the slice of its second row written twice in place of the third: FFmpeg
# counts the macroblocks its slices decode, and the second copy makes up for the missing row.
ending_with "$three_rows_stream" "$((offset + last_row))" "$three_rows_stream" \
  "$((offset + second_row))" "$((last_row - second_row))" unproven-slice-written-twice.m2v
# mpeg2.m2v cut in the first slice of its last picture, as a recording that stops in the middle
# of a picture is, and mpeg1.m1v without the last slice of its last picture. An MPEG-1 slice may
# go on into the next row, so seizurecheck leaves that one for FFmpeg to find.
first_slice=$(bytes_before "$mpeg2" 8 00000101)
last_slice=$(bytes_before "$mpeg2" 8 00000102)
packet "$mpeg2" 8
cut_in_the_last_picture=$((offset + (first_slice + last_slice) / 2))
truncated "$mpeg2" "$cut_in_the_last_picture" cut-in-the-last-picture.m2v
last_slice=$(bytes_before "$mpeg1" 8 00000102)
packet "$mpeg1" 8
ending_with "$mpeg1" "$((offset + last_slice))" /dev/null 0 0 damaged-last-slice-missing.m1v
# mpeg2.m2v from its second picture on, a P picture, as a recording that starts in the middle
# of a sequence is: its first sequence header comes two pictures later. The B picture after the
# I picture there predicts from the P picture, which the decoder has left out by then.
packet "$mpeg2" 1
without "$mpeg2" 0 "$offset" cut-at-the-start.m2v
# The second group of mpeg2-joined.m2v without its I picture: the group header is followed by a
# P picture, which FFmpeg predicts from the last picture of the group before.
joined_stream="$media/mpeg2-joined.m2v"
before_picture=$(bytes_before "$joined_stream" 3 00000100)
packet "$joined_stream" 3
without "$joined_stream" "$((offset + before_picture))" "$((size - before_picture))" \
  unproven-group-that-starts-with-a-p-picture.m2v
# The sequence extension of mpeg2.m2v a second time after the second group header, where FFmpeg
# applies it and the syntax has none: 4 bytes of start code and 6 of fields.
extension=$(bytes_before "$mpeg2" 3 000001b5)
before_picture=$(bytes_before "$mpeg2" 3 00000100)
packet "$mpeg2" 3
spliced "$mpeg2" "$((offset + before_picture))" "$mpeg2" "$((offset + extension))" 10 \
  unproven-sequence-extension-after-a-group-header.m2v
# The picture coding extension of the second picture of mpeg2.m2v, 4 bytes of start code and 5
# of fields, after the header of the second picture of mpeg1.m1v: MPEG-1 reserves the extension
# start code, and FFmpeg applies the extension.
coding=$(bytes_before "$mpeg2" 1 000001b5)
packet "$mpeg2" 1
coding=$((offset + coding))
first_slice=$(bytes_before "$mpeg1" 1 00000101)
packet "$mpeg1" 1
spliced "$mpeg1" "$((offset + first_slice))" "$mpeg2" "$coding" 9 \
  unproven-extension-start-code-in-mpeg-1.m1v
# The second picture of mpeg2.m2v marked as a top field: picture_structure is the last 2 bits of
# the third byte after the start code of the picture coding extension, 3 for a frame and 1 for a
# top field. The sequence is progressive, where the standard has no field pictures.
rewritten "$mpeg2" "$((coding + 6))" 252 1 unproven-field-picture.m2v
# A reserved start code with one byte before the fifth picture of mpeg2.m2v. FFmpeg skips it.
inserted "$mpeg2" 4 '\000\000\001\260\125' unproven-reserved-start-code.m2v
# Zero bytes before the first start code of a stream are stuffing: the pictures of mpeg2.m2v.
log mpeg2-zero-bytes-before-the-first-start-code.m2v
{
  head -c 3 /dev/zero
  cat "$mpeg2"
} >"$media/mpeg2-zero-bytes-before-the-first-start-code.m2v"
# Two zero bytes before the first group header of mpeg2.m2v, which is stuffing too. FFmpeg's
# demuxer hands on the sequence header, the sequence extension and these zeros as the decoder
# configuration. The extension ends in two zero bytes of its own, so the configuration ends in
# four, and the decoder logs them as a start code with the number 0. The pictures of mpeg2.m2v.
log mpeg2-zero-bytes-before-the-first-group-header.m2v
group_header=$(bytes_before "$mpeg2" 0 000001b8)
{
  head -c "$group_header" "$mpeg2"
  head -c 2 /dev/zero
  tail -c "+$((group_header + 1))" "$mpeg2"
} >"$media/mpeg2-zero-bytes-before-the-first-group-header.m2v"
# Copies a stream or a file with closed_gop set in the group header of its first packet.
# Arguments: the stream or file, the name of the copy.
marked_closed() {
  local group_header
  group_header=$(bytes_before "$1" 0 000001b8)
  packet "$1" 0
  rewritten "$1" "$((offset + group_header + 7))" 255 64 "$2"
}
# mpeg2.m2v from its second group on, which is open and stores the pictures I1 B0 P3 B2: FFmpeg
# leaves out the B picture before the second reference picture of a stream. The second copy sets
# closed_gop in the group header, the second bit of the fourth byte after its start code, and
# FFmpeg decodes that B picture with a grey frame in place of the picture it predicts from. The
# encoder coded it in an open group, and 5 of its 8 macroblocks predict from that picture, so
# the mark is false.
packet "$mpeg2" 3
without "$mpeg2" 0 "$offset" mpeg2-starting-with-an-open-group.m2v
marked_closed "$media/mpeg2-starting-with-an-open-group.m2v" \
  damaged-b-picture-first-in-a-group-marked-closed.m2v
# 12 pictures of the source filters, at most 2 B pictures in a row. Arguments: the source
# filters, the codec, the group length, the path to write, and more options.
encode_with_b_pictures() {
  local source=$1 codec=$2 group=$3 path=$4
  shift 4
  ff -f lavfi -i "$source" \
    -frames:v 12 -an -threads 1 -map_metadata -1 -fflags +bitexact -flags:v +bitexact "$@" \
    -c:v "$codec" -q:v 4 -g "$group" -bf 2 -sc_threshold 1000000000 -slices 2 "$path"
}
# The same layout from an encoder, with a true mark and with a false one. Groups of 6 pictures, I B
# B P B B in decoding order I P B B ..., store I6 B4 B5 at the start of the second group. Each
# stream is cut at that group, which the copy marks closed, as above. Where the scene changes
# between the pictures 3 and 4, B4 and B5 are the picture 6 and the encoder predicts every
# macroblock from it alone: the mark is true. Where the scene changes between the pictures 5 and 6,
# B4 and B5 are the picture 3 and every macroblock predicts from it: the mark is false. In both, the
# middle two macroblocks of the second row of B4 and B5 are skipped and take the prediction of the
# macroblock before. The interlaced copies are frame pictures of two fields from different times, so
# B4 and B5 have macroblocks with field prediction, from I6 alone with the true mark and from the
# picture 3 with the false one. In the last MPEG-2 copy the scene changes at the pictures 4, 5 and
# 6, so B4 is the picture 6 and predicts from I6, and B5 is the picture 3 and predicts from it: the
# mark is false, and B5 alone breaks it. Arguments: the codec, the source filters, the name of the
# copy, and more encoder options.
closed_group() {
  local codec=$1 source=$2 stream="$scratch/whole-$3" cut="$scratch/$3" name=$3
  shift 3
  encode_with_b_pictures "$source" "$codec" 6 "$stream" "$@" -f "$codec"
  packet "$stream" 4
  tail -c "+$((offset + 1))" "$stream" >"$cut"
  marked_closed "$cut" "$name"
}
held_from='testsrc2=size=64x32:rate=25,loop=loop=-1:size=1:start='
fields='testsrc2=size=64x16:rate=50,tinterlace=mode=merge'
# The last -flags:v counts, so it repeats +bitexact.
interlaced=(-flags:v +bitexact+ilme+ildct -top 1)
closed_group mpeg1video "${held_from}4,negate=enable='lt(n,4)'" \
  mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v
closed_group mpeg2video "${held_from}4,negate=enable='lt(n,4)'" \
  mpeg2-b-pictures-predicting-backward-in-a-closed-group.m2v
closed_group mpeg1video "${held_from}0,negate=enable='gte(n,6)'" \
  damaged-b-pictures-predicting-forward-in-a-closed-group.m1v
closed_group mpeg2video "${held_from}0,negate=enable='gte(n,6)'" \
  damaged-b-pictures-predicting-forward-in-a-closed-group.m2v
closed_group mpeg2video "${held_from}0,negate=enable='eq(n,4)+gte(n,6)'" \
  damaged-b-picture-predicting-forward-after-one-predicting-backward-in-a-closed-group.m2v
closed_group mpeg2video "$fields,negate=enable='lt(n,4)'" \
  mpeg2-field-predicted-b-pictures-predicting-backward-in-a-closed-group.m2v "${interlaced[@]}"
closed_group mpeg2video "$fields,negate=enable='gte(n,6)'" \
  damaged-field-predicted-b-pictures-predicting-forward-in-a-closed-group.m2v "${interlaced[@]}"
# mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v with the two slices of B4 written by
# hand, each a row of 4 intra macroblocks, so that B4 has no motion vectors at all. In bits: the
# quantiser scale 01000 and extra_bit_slice 0; then for each macroblock the address increment 1, the
# macroblock type 00011 (intra in a B picture, Table B.2c of ISO/IEC 11172-2:1993), and for each of
# the 4 luma blocks the DC size 100 (0) and the end of block 10, for each of the 2 chroma blocks the
# DC size 00 (0) and the end of block 10; zeros to the byte. FFmpeg's encoder codes no intra
# macroblock in a B picture.
log unproven-b-picture-of-intra-macroblocks-first-in-a-closed-group.m1v
intra_source="$media/mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v"
first_slice=$(bytes_before "$intra_source" 1 00000101)
packet "$intra_source" 1
{
  head -c "$((offset + first_slice))" "$intra_source"
  printf '\000\000\001\001\102\071\112\122\042\216\122\224\210\243\224\245\042\050\345\051\110\210'
  printf '\000\000\001\002\102\071\112\122\042\216\122\224\210\243\224\245\042\050\345\051\110\210'
  tail -c "+$((offset + size + 1))" "$intra_source"
} >"$media/unproven-b-picture-of-intra-macroblocks-first-in-a-closed-group.m1v"

# MPEG-2 in MP4 files whose edit list starts after the first picture in the order they are shown, as
# a copy cut with -ss writes it. FFmpeg starts at the key frame at or before the edit and does not
# return the pictures before the edit.
# The first stores I0 P3 B1 B2 and starts at B1, which predicts from I0: the file holds every
# picture. The other two store the second group of the streams above, I6 B4 B5, in a group
# marked closed, and start at I6: FFmpeg decodes B4 and B5 and does not return them, with a true
# and with a false mark. Arguments: the source filters, the group length, the start in seconds,
# and the name.
edited_mp4() {
  local stream="$scratch/whole-$4"
  encode_with_b_pictures "$1" mpeg2video "$2" "$stream"
  ff -ss "$3" -i "$stream" -c copy -map_metadata -1 -fflags +bitexact "$scratch/$4"
}
edited_mp4 "${held_from}0,negate=enable='between(n,2,3)'" 12 0.04 \
  mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4
cp "$scratch/mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4" "$media/"
edited_mp4 "${held_from}4,negate=enable='lt(n,4)'" 6 0.24 \
  mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4
marked_closed "$scratch/mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4" \
  mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4
edited_mp4 "${held_from}0,negate=enable='gte(n,6)'" 6 0.24 \
  damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4
marked_closed "$scratch/damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4" \
  damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4
# mpeg2.m2v in an AVI file under the code VCR2, for which FFmpeg swaps the two chroma planes of
# every picture.
log unproven-codec-tag-vcr2.avi
ff -i "$mpeg2" -c copy -tag:v VCR2 -map_metadata -1 -fflags +bitexact \
  "$media/unproven-codec-tag-vcr2.avi"
# Two pictures of two macroblocks. The slice of the first, an I picture, is written by hand. The
# first block of its first macroblock holds a coefficient escape with the run 0 and the level 0,
# which M2 7.2.2.3 forbids, and then a second escape. The zero bits of the first and the 1 that
# starts the second are the bytes 00 00 01, and the byte 01 after them makes a slice start code.
# Read as a slice header, the bits that follow give the quantiser scale 2 and the second
# macroblock of the row. Unpatched FFmpeg reads all of it as coefficients of the first slice
# and decodes both macroblocks. Strict coefficient checks instead reject the zero escape.
# In bits: the quantiser scale code 00010 and extra_bit_slice 0; the address increment 1, the
# macroblock type 1 (intra), the DC size 110 and difference 1000, the DC size 110 of the block
# after; the escape 000001 with run 000000 and level 000000000000; the escape 000001 with run
# 000000 and level 010001000110; the end of block 10; the other five blocks and the second
# macroblock.
# The second picture follows as the encoder wrote it, so that the file shows which packet a
# refusal names.
encode "$scratch/two-macroblocks.m2v" yuv420p 64x32 2 -c:v mpeg2video -q:v 2 -vf crop=32:16:0:0 \
  -f mpeg2video
log unproven-start-code-in-the-data-of-a-slice.m2v
packet "$scratch/two-macroblocks.m2v" 1
{
  head -c "$(bytes_before "$scratch/two-macroblocks.m2v" 0 00000101)" "$scratch/two-macroblocks.m2v"
  printf '\000\000\001\001\023\321\201\000\000\001\001\021\251\112\104\134\245\051\021\000'
  tail -c "+$((offset + 1))" "$scratch/two-macroblocks.m2v"
} >"$media/unproven-start-code-in-the-data-of-a-slice.m2v"

# --- An animated image without a stated delay -------------------------------------------------
# A GIF whose frames last half a second, without the graphic control extension of 8 bytes before
# its second image. FFmpeg gives that image the half second of the first, where browsers show it
# for 100 ms. Why:
# docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md.
RATE=2 encode "$scratch/gif-delays-of-500-ms.gif" pal8 16x8 3 -c:v gif -loop 0
controls=$(offsets_of "$scratch/gif-delays-of-500-ms.gif" "21 f9 04")
mapfile -t controls <<<"$controls"
without "$scratch/gif-delays-of-500-ms.gif" "${controls[1]}" 8 \
  gif-without-a-graphic-control-extension-before-the-second-image.gif

# --- MPEG recordings cut out of a longer stream ------------------------------------------------
# docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md has
# the rule. A capture of a broadcast starts and stops where the recorder did, not where a
# sequence or a picture does. cut-at-the-start.m2v, cut-in-the-last-picture.m2v,
# cut-before-the-last-row.m2v and cut-in-the-last-picture-at-a-constant-bit-rate.m2v are made
# above, next to the files they are cut from.
# mpeg2.m2v from the middle of its second picture to the first slice of its last, where
# cut-in-the-last-picture.m2v stops.
log cut-at-both-ends.m2v
packet "$mpeg2" 1
cut_in_the_second_picture=$((offset + size / 2))
bytes_of "$mpeg2" "$cut_in_the_second_picture" \
  "$((cut_in_the_last_picture - cut_in_the_second_picture))" >"$media/cut-at-both-ends.m2v"
# A transport stream without transport packets at its two ends. Its pictures have 36 macroblock
# rows, so each takes more than one transport packet. The copy starts with the transport packet
# after the one that starts the second picture, and lacks the last two transport packets, which
# hold the last two rows of the last picture.
encode "$scratch/recording.ts" yuv420p 16x576 9 -c:v mpeg2video -q:v 2 -g 4 -bf 1 \
  -sc_threshold 1000000000 -f mpegts
log cut-at-both-ends.ts
recording_hex=$(od -An -v -tx1 "$scratch/recording.ts" | tr -d ' \n')
# The second packet of the video's elementary stream starts with the second 00 00 01 E0.
after_first=${recording_hex#*000001e0}
before_second=${after_first%%000001e0*}
second_picture=$(((${#recording_hex} - ${#after_first} + ${#before_second}) / 2))
# A transport packet has 188 bytes, ISO/IEC 13818-1 2.4.3.2.
transport_packet=188
recording_start=$(((second_picture / transport_packet + 1) * transport_packet))
recording_size=$((${#recording_hex} / 2))
recording_end=$((recording_size - 2 * transport_packet))
# Both transport packets left out must be of the video and start no picture: each starts with
# the sync byte 0x47 and the stream's number 0x100, with no start of a packet of the elementary
# stream. The slice of the last row, 00 00 01 24, must start in them: a cut inside that slice is
# one that seizurecheck cannot see.
continues_the_video=470100
left_out=${recording_hex:$((recording_end * 2))}
if [ "${left_out:0:6}" != "$continues_the_video" ] ||
  [ "${left_out:$((transport_packet * 2)):6}" != "$continues_the_video" ] ||
  [ "${left_out#*00000124}" = "$left_out" ]; then
  log "the last two transport packets of recording.ts are not the ones expected"
  exit 1
fi
bytes_of "$scratch/recording.ts" "$recording_start" "$((recording_end - recording_start))" \
  >"$media/cut-at-both-ends.ts"
# A recording that never has an I picture after a sequence header: the second picture of
# mpeg2.m2v, a P picture, then the sequence header and the sequence extension of its first
# packet, and the P picture again.
log unproven-cut-recording-without-an-i-picture.m2v
packet "$mpeg2" 1
{
  bytes_of "$mpeg2" "$offset" "$size"
  head -c "$(bytes_before "$mpeg2" 0 000001b8)" "$mpeg2"
  bytes_of "$mpeg2" "$offset" "$size"
} >"$media/unproven-cut-recording-without-an-i-picture.m2v"
# The same two packets before the whole of mpeg2.m2v: the first sequence header comes before a
# P picture, and the second before an I picture. FFmpeg takes the decoder configuration, the
# frame rate and the colours from the first sequence header it finds while it opens the file,
# so the stream is read from that header or not at all.
log unproven-cut-recording-with-a-sequence-header-before-a-p-picture.m2v
cat "$media/unproven-cut-recording-without-an-i-picture.m2v" "$mpeg2" \
  >"$media/unproven-cut-recording-with-a-sequence-header-before-a-p-picture.m2v"
# A sequence display extension and the same P picture before the whole of mpeg2.m2v, which
# states no colours. FFmpeg takes the colours of the stream from that extension while it opens
# the file, with no sequence header before it, and its decoder keeps them for a sequence that
# states none. The bytes are the extension start code, the identifier 2 with video_format 5 and
# colour_description set, the BT.2020 primaries, the PQ transfer function and the BT.2020
# matrix, and a display size of 64 by 32, M2 6.2.2.4.
log unproven-cut-recording-with-a-display-extension-before-the-first-sequence-header.m2v
packet "$mpeg2" 1
{
  printf '\000\000\001\265\053\011\020\011\001\002\001\000'
  bytes_of "$mpeg2" "$offset" "$size"
  cat "$mpeg2"
} >"$media/unproven-cut-recording-with-a-display-extension-before-the-first-sequence-header.m2v"
# mpeg2-constant-bit-rate.m2v with zeros in place of its seventh picture, a B picture, and cut
# in the first slice of the picture after it, the I picture of the next group. The P picture
# stored before the zeros is shown after that B picture, so the picture that is missing is one
# among the pictures that are left, not one at the end.
log unproven-zeros-for-a-b-picture-before-a-cut-last-picture.m2v
first_slice=$(bytes_before "$constant_rate" 7 00000101)
last_slice=$(bytes_before "$constant_rate" 7 00000102)
packet "$constant_rate" 7
cut_in_the_i_picture=$((offset + (first_slice + last_slice) / 2))
packet "$constant_rate" 6
{
  head -c "$offset" "$constant_rate"
  head -c "$size" /dev/zero
  bytes_of "$constant_rate" "$((offset + size))" "$((cut_in_the_i_picture - offset - size))"
} >"$media/unproven-zeros-for-a-b-picture-before-a-cut-last-picture.m2v"
# A recording that starts at a group header. The sequence header before it, which loads a flat
# intra matrix, is gone, and the next sequence header has the default matrices. FFmpeg takes
# the decoder configuration of a stream whose container stores none from that next header, and
# would decode the first group with the wrong matrices. As an elementary stream and in a
# Matroska track without a configuration.
cat "$scratch/flat-matrix.m2v" "$scratch/joined-last.m2v" >"$scratch/matrices.m2v"
split_packets "$scratch/matrices.m2v" "$scratch/matrices-packets"
matrices_headers=$(bytes_before "$scratch/matrices.m2v" 0 000001b8)
head -c "$matrices_headers" "$scratch/matrices-packets/000" >"$scratch/matrices-headers"
tail -c "+$((matrices_headers + 1))" "$scratch/matrices-packets/000" \
  >"$scratch/from-the-group-header"
log cut-before-a-group-header.m2v
cat "$scratch/from-the-group-header" "$scratch"/matrices-packets/00[1-5] \
  >"$media/cut-before-a-group-header.m2v"
matroska cut-before-a-group-header.mkv V_MPEG2 64 32 "" \
  "$scratch/from-the-group-header" "$scratch"/matrices-packets/00[1-5]
# The same packets in a track that stores the sequence header: the file holds every table.
matroska mpeg2-first-sequence-header-only-in-the-container.mkv V_MPEG2 64 32 \
  "$scratch/matrices-headers" "$scratch/from-the-group-header" \
  "$scratch"/matrices-packets/00[1-5]
# The first group of that track, whose stored sequence header states no colours, before a
# sequence that states BT.709 in a sequence display extension. FFmpeg tags the first two frames
# as untagged and the others as BT.709, the last frame of the first group among them.
encode "$scratch/bt709.m2v" yuv420p 64x32 3 -vf "$bt709" "${joined_mpeg2[@]}" \
  -timecode 00:00:00:06
split_packets "$scratch/bt709.m2v" "$scratch/bt709-packets"
matroska unproven-colours-only-in-a-later-sequence-header.mkv V_MPEG2 64 32 \
  "$scratch/matrices-headers" "$scratch/from-the-group-header" \
  "$scratch"/matrices-packets/00[1-2] "$scratch"/bt709-packets/00[0-2]

# --- H.264 and HEVC recordings that start inside a stream --------------------------------------
# docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md
# has the rule. A capture of a broadcast starts where the recorder did, inside a group of
# pictures. Each stream has 24 frames in two groups of 12, with three B pictures between two I or
# P pictures. In an open group, the three B pictures coded after the I picture of frame 12 are
# shown before it and predict from the P picture before it too. The B pictures of H.264 form a
# pyramid over four reference frames, and the encoder marks the middle one unused for reference by
# its frame number, which right after the I picture of frame 12 names a picture before it.
start_inside_source=(-f lavfi -i testsrc2=size=96x64:rate=25 -frames:v 24 -an -threads 1
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact)
x264_groups=(-c:v libx264 -preset medium -crf 20 -bf 3 -refs 4 -g 12)
x264_groups_params=keyint=12:min-keyint=12:scenecut=0:b-adapt=0:b-pyramid=normal
x265_groups=(-c:v libx265 -preset medium -crf 20 -g 12)
# x265 plans B pictures in batches when it has a worker pool, and whether it has one depends on
# the machine, so it gets none and works on one frame at a time.
x265_groups_params=keyint=12:min-keyint=12:scenecut=0:bframes=3:b-adapt=0
x265_groups_params+=:log-level=error:info=0:pools=none:frame-threads=1:lookahead-slices=0
# The three transport packets the muxer writes first hold the tables that name the streams,
# which a recorder writes at its start too. A copy keeps them and goes on at the transport
# packet where the PES packet of the video packet given starts. Arguments: the whole stream, the
# number of the video packet in decoding order, the name of the copy.
start_inside() {
  log "$3"
  packet "$1" "$2"
  {
    head -c $((3 * 188)) "$1"
    tail -c "+$((offset + 1))" "$1"
  } >"$media/$3"
}
log h264-open-groups.ts
ff "${start_inside_source[@]}" "${x264_groups[@]}" \
  -x264-params "$x264_groups_params:open-gop=1" -f mpegts "$media/h264-open-groups.ts"
log h264-closed-groups.ts
ff "${start_inside_source[@]}" "${x264_groups[@]}" \
  -x264-params "$x264_groups_params" -f mpegts "$media/h264-closed-groups.ts"
log hevc-open-groups.ts
ff "${start_inside_source[@]}" "${x265_groups[@]}" \
  -x265-params "$x265_groups_params:open-gop=1" -f mpegts "$media/hevc-open-groups.ts"
log hevc-closed-groups.ts
ff "${start_inside_source[@]}" "${x265_groups[@]}" \
  -x265-params "$x265_groups_params:open-gop=0" -f mpegts "$media/hevc-closed-groups.ts"
# Each copy starts with the second packet in decoding order, the P picture of frame 4.
for stream in h264-open-groups h264-closed-groups hevc-open-groups hevc-closed-groups; do
  start_inside "$media/$stream.ts" 1 "$stream-cut-inside.ts"
done
# The open H.264 stream from the I picture of frame 12, packet 9 in decoding order, so that no
# packet is left out before it.
start_inside "$media/h264-open-groups.ts" 9 h264-open-groups-cut-at-frame-12.ts
# The same encode of 48 frames, from the I picture of frame 36, packet 33 in decoding order. The
# encoder counts the frame numbers from the IDR picture of frame 0 and starts again at 0 after 15,
# and that I picture has a low number, so FFmpeg sees no gap before it and stands no frames in for
# the pictures the file does not hold. The P pictures after it list more references than there are.
log h264-four-open-groups.ts
ff "${start_inside_source[@]}" -frames:v 48 "${x264_groups[@]}" \
  -x264-params "$x264_groups_params:open-gop=1" -f mpegts "$media/h264-four-open-groups.ts"
start_inside "$media/h264-four-open-groups.ts" 33 h264-four-open-groups-cut-at-frame-36.ts
# Streams coded as field pictures that start at a recovery point with a low frame number too,
# streams of field and frame pictures that start at an IDR picture, and copies that lost one field or two.
# Also streams of whole frames whose order counts x264 does not write.
# x264 writes no field pictures, so examples/fixture_sources.rs writes them bit by bit:
# tests/support/h264_field_pictures.rs. Two of the streams of both kinds of picture go into
# containers too, with a packet for each picture.
while read -r name; do
  log "$name.h264"
  cp "$sources/field-pictures/$name.h264" "$media/"
done <"$sources/field-pictures/h264-names.txt"
# Two sequences, of which only the second has pictures out of order.
for second in later later-without-a-limit; do
  name="h264-field-and-frame-pictures-before-pictures-further-out-of-order-$second"
  log "$name.h264"
  cat "$media/h264-field-and-frame-pictures.h264" \
    "$media/h264-pictures-further-out-of-order-$second.h264" >"$media/$name.h264"
done
for name in h264-field-and-frame-pictures \
  damaged-h264-field-and-frame-pictures-without-a-second-field; do
  for container in ts mp4; do
    log "$name.$container"
    ff -fflags +genpts -i "$media/$name.h264" -c copy -map_metadata -1 -fflags +bitexact \
      "$media/$name.$container"
  done
done
# A stream with one IDR picture and no other picture that decoding can start at, from its
# second packet.
log one-group.ts
ff "${start_inside_source[@]}" -c:v libx264 -preset medium -crf 20 -bf 0 -g 250 \
  -x264-params scenecut=0 -f mpegts "$scratch/one-group.ts"
start_inside "$scratch/one-group.ts" 1 h264-without-a-start.ts
# The open H.264 stream without the P picture of frame 16, packet 13 in decoding order, cut like
# the copies above, so that a frame others depend on is missing after the first random access
# picture. The packet is lost before the muxer, whose transport packets stay numbered without a
# gap, so only the frame numbers show it.
log h264-open-groups-without-frame-16.ts
ff "${start_inside_source[@]}" "${x264_groups[@]}" \
  -x264-params "$x264_groups_params:open-gop=1" -bsf:v 'noise=drop=eq(n\,13)' \
  -f mpegts "$scratch/h264-open-groups-without-frame-16.ts"
start_inside "$scratch/h264-open-groups-without-frame-16.ts" 1 \
  damaged-h264-open-groups-cut-inside.ts
# The open H.264 stream coded as interlaced frames, top field first, cut the same way. The PES
# headers of the three B pictures after the I picture of frame 12 state times before its own.
log h264-interlaced-open-groups.ts
ff "${start_inside_source[@]}" -vf setfield=tff "${x264_groups[@]}" \
  -flags:v +ilme+ildct+bitexact -x264-params "$x264_groups_params:open-gop=1:tff=1" \
  -f mpegts "$scratch/h264-interlaced-open-groups.ts"
start_inside "$scratch/h264-interlaced-open-groups.ts" 1 h264-interlaced-open-groups-cut-inside.ts
# The copies in AVI and MP4, as a stream copy of a recording writes them. `-copyinkf` keeps the
# packets before the first key frame, which FFmpeg leaves out otherwise. The MP4 muxer writes an
# edit list that starts at the time of the first packet.
for copy in h264-open-groups-cut-inside.avi h264-open-groups-cut-inside.mp4 \
  h264-open-groups-cut-at-frame-12.mp4; do
  log "$copy"
  ff -i "$media/${copy%.*}.ts" -c copy -copyinkf -map_metadata -1 -fflags +bitexact \
    "$media/$copy"
done
# The copy from frame 12 in MOV with a timecode track that starts at 10:00:00:00, without an edit
# list and with one.
for edit_list in 0 1; do
  copy=h264-open-groups-cut-at-frame-12-timecode-10h
  if ((edit_list)); then copy+=-and-edit-list; fi
  log "$copy.mov"
  ff -i "$media/h264-open-groups-cut-at-frame-12.ts" -c copy -copyinkf -map_metadata -1 \
    -fflags +bitexact -timecode 10:00:00:00 -use_editlist "$edit_list" "$media/$copy.mov"
done
# The open HEVC stream as a bare stream from its second picture, with an access unit delimiter
# and no picture at its end.
log hevc-open-groups-cut-inside-ending-with-an-access-unit-delimiter.hevc
ff -i "$media/hevc-open-groups.ts" -c copy -f hevc "$scratch/hevc-open-groups.hevc"
packet "$scratch/hevc-open-groups.hevc" 1
{
  tail -c "+$((offset + 1))" "$scratch/hevc-open-groups.hevc"
  printf '\0\0\0\1\x46\x01\x50'
} >"$media/hevc-open-groups-cut-inside-ending-with-an-access-unit-delimiter.hevc"
# The open HEVC stream as a file that joins two recordings at frame 12, packet 9 in decoding order.
# A splicer turns the clean random access picture there (unit type 21) into a broken link access
# picture (16), or leaves the unit that ends a sequence (type 36) before it. x265 writes one slice for
# each picture here, so only one unit changes.
bare="$scratch/hevc-open-groups.hevc"
packet "$bare" 9
log hevc-joined-after-an-end-of-sequence.hevc
{
  head -c "$offset" "$bare"
  printf '\0\0\0\1\x48\x01'
  tail -c "+$((offset + 1))" "$bare"
} >"$media/hevc-joined-after-an-end-of-sequence.hevc"
for join in "$bare" "$media/hevc-open-groups.ts"; do
  name="hevc-joined-at-a-broken-link.${join##*.}"
  log "$name"
  cp "$join" "$media/$name"
  slice=$(offsets_of "$join" "00 00 01 2a 01")
  written_over "$name" "$((slice + 3))" '\x20'
done
# The unit that ends a sequence behind an access unit delimiter, in the packet of the clean random
# access picture, where FFmpeg does not take it for the end of the sequence before that picture.
log hevc-end-of-sequence-behind-a-delimiter.hevc
{
  head -c "$offset" "$bare"
  printf '\0\0\0\1\x46\x01\x50\0\0\0\1\x48\x01'
  tail -c "+$((offset + 1))" "$bare"
} >"$media/hevc-end-of-sequence-behind-a-delimiter.hevc"
# The file with the broken link access picture in MP4, where frame n has the media time
# 7,200 + 3,600 n. One edit shows frames 0 to 10 for 440 ms, the other frames 12 to 23 for 480 ms.
ff -i "$media/hevc-joined-at-a-broken-link.ts" -c copy -map_metadata -1 -fflags +bitexact \
  "$scratch/hevc-joined.mp4"
edited "$scratch/hevc-joined.mp4" hevc-joined-behind-the-end-of-the-edit.mp4 \
  "00 00 01 b8 00 00 1c 20 00 01 00 00"
edited "$scratch/hevc-joined.mp4" hevc-joined-before-the-start-of-the-edit.mp4 \
  "00 00 01 e0 00 00 c4 e0 00 01 00 00"
# The stream again with sequence parameter sets that state too few pictures: 1 before a picture that is
# shown earlier (`sps_max_num_reorder_pics`), or 4 to keep (`sps_max_dec_pic_buffering_minus1` of 3). It
# needs 2 and 5. One bit makes the difference, in the byte 23 bytes after the start of each set.
# Arguments: the source, the name of the copy and the byte.
understated() {
  local at sets
  log "$2"
  cp "$1" "$media/$2"
  sets=$(offsets_of "$1" "42 01 01 01 60")
  for at in $sets; do
    written_over "$2" "$((at + 23))" "$3"
  done
}
name=hevc-pictures-further-out-of-order-than-stated
understated "$bare" "$name.hevc" '\x54'
understated "$media/hevc-open-groups.ts" "$name.ts" '\x54'
log "$name.mp4"
ff -i "$media/$name.ts" -c copy -map_metadata -1 -fflags +bitexact "$media/$name.mp4"
understated "$bare" hevc-more-pictures-to-keep-than-stated.hevc '\x46'

# VVC: 24 pictures, of which up to 5 come before one that is shown earlier
# (`dpb_max_num_reorder_pics`). In MP4 the stream comes twice, so its picture order counts start again
# at frame 24.
# The picture that is decoded first is shown last of the 24, so ffmpeg would start the time of the file there.
from_0=(-bsf:v 'setts=pts=PTS+82800:dts=DTS+82800')
log vvc.mp4
cat "$sources/vvc.ts" "$sources/vvc.ts" >"$scratch/vvc-twice.ts"
ff -i "$scratch/vvc-twice.ts" -c copy "${from_0[@]}" -map_metadata -1 -fflags +bitexact "$media/vvc.mp4"
# Copies a VVC stream with a time for its first picture alone. Arguments: the source and the copy.
with_the_first_time_alone() {
  log "$2"
  ff -i "$1" -c copy -bsf:v 'setts=pts=if(N\,NOPTS\,82800):dts=N*3600' -muxdelay 0 -muxpreload 0 \
    -map_metadata -1 -fflags +bitexact "$media/$2"
}
with_the_first_time_alone "$sources/vvc.ts" vvc-first-time-alone.ts
# Puts a bare VVC stream into a transport stream that way. Arguments: the source and the copy.
in_a_transport_stream() {
  ff -i "$1" -c copy "${from_0[@]}" -map_metadata -1 -fflags +bitexact "$scratch/bare.ts"
  with_the_first_time_alone "$scratch/bare.ts" "$2"
}
# The stream with a sequence parameter set that states 3 instead of 5. The number is an exponential
# Golomb code, `00110` for 5 and `00100` for 3. One bit makes the difference, in the byte 15 bytes
# after the start of the unit.
cp "$sources/vvc.ts" "$scratch/vvc.ts"
printf '\x72' | dd of="$scratch/vvc.ts" bs=1 conv=notrunc status=none \
  seek="$(($(offset_of "$scratch/vvc.ts" 0000010079) + 18))"
# The unit that ends a sequence behind the packet before a clean random access picture. That packet starts
# with an access unit delimiter and the second sequence parameter set of the stream.
name=vvc-sequence-end-in-the-packet-before.ts
cut_at=$(offsets_of "$sources/vvc-random-access.vvc" "00 00 00 01 00 a1 88 00 00 00 01 00 79" | sed -n 2p)
{
  head -c "$cut_at" "$sources/vvc-random-access.vvc"
  printf '\0\0\1\0\251'
  tail -c "+$((cut_at + 1))" "$sources/vvc-random-access.vvc"
} >"$scratch/end.vvc"
in_a_transport_stream "$scratch/end.vvc" "$name"
# Pictures that FFmpeg leaves out without a message. First the stream twice, where the slice header of the
# second IDR picture says to leave out the pictures that still wait to be shown
# (`sh_no_output_of_prior_pics_flag`). It is the first bit of the last byte named here.
name=vvc-joined-without-the-pictures-that-wait
cp "$scratch/vvc-twice.ts" "$scratch/joined.ts"
idr=$(offsets_of "$scratch/joined.ts" "00 00 01 00 39 c4 5d 02" | sed -n 2p)
printf '\x82' | dd of="$scratch/joined.ts" bs=1 conv=notrunc status=none seek="$((idr + 7))"
log "$name.mp4"
ff -i "$scratch/joined.ts" -c copy "${from_0[@]}" -map_metadata -1 -fflags +bitexact "$media/$name.mp4"
log "$name.ts"
ff -i "$media/$name.mp4" -c copy -map_metadata -1 -fflags +bitexact "$media/$name.ts"
# Then a clean random access picture that starts a sequence: behind the end of a sequence in its own packet,
# after the access unit delimiter, and as the first picture of the file.
delimiter=7
{
  head -c "$((cut_at + delimiter))" "$sources/vvc-random-access.vvc"
  printf '\0\0\1\0\251'
  tail -c "+$((cut_at + delimiter + 1))" "$sources/vvc-random-access.vvc"
} >"$scratch/joined.vvc"
in_a_transport_stream "$scratch/joined.vvc" vvc-joined-after-an-end-of-sequence.ts
tail -c "+$((cut_at + 1))" "$sources/vvc-random-access.vvc" >"$scratch/open.vvc"
in_a_transport_stream "$scratch/open.vvc" vvc-from-a-clean-random-access-picture.ts
# The same with a gradual decoding refresh picture in its place, whose recovery point is the next picture
# after it in the order they are shown in: another type of the unit, `ph_gdr_pic_flag` set, and 1 for
# `ph_recovery_poc_cnt`, whose three bits fit into the padding of the header.
refresh_at=$(offset_of "$scratch/open.vvc" 0049c47d4ffffb0978)
printf '\x00\x51\xd4\x7d\x29\xff\xff\x61\x2f' |
  dd of="$scratch/open.vvc" bs=1 conv=notrunc status=none seek="$refresh_at"
in_a_transport_stream "$scratch/open.vvc" vvc-from-a-gradual-decoding-refresh-picture.ts
name=vvc-pictures-further-out-of-order-than-stated
with_the_first_time_alone "$scratch/vvc.ts" "$name.ts"
log "$name.mp4"
ff -i "$scratch/vvc.ts" -c copy "${from_0[@]}" -map_metadata -1 -fflags +bitexact "$media/$name.mp4"

# --- Damage that leaves no sign ---------------------------------------------------------------
# A bare stream has no index and states no length. Cut right before its last packet, it is a
# shorter stream that is well formed, and the decoder cannot notice the cut.
bare="$media/h264-no-timestamps.h264"
packet "$bare" 8
truncated "$bare" "$offset" unnoticed-cut-at-a-frame-boundary.h264

# Streams with B pictures, which are coded ahead of pictures shown before them. Cut after such a
# picture and before the pictures it skips, a stream leaves a hole in the order its pictures are
# shown in, and the report names it. Each cut keeps the packets before the one named. FFmpeg's
# testsrc2 moves enough for the encoders to code B pictures. Arguments: the path to write, the
# number of frames, and the options of the encoder.
moving() {
  local file=$1 frames=$2
  shift 2
  log "${file##*/}"
  ff -f lavfi -i testsrc2=size=64x32:rate=25 -frames:v "$frames" -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact "$@" "$file"
}
moving "$media/h264-b-pictures.h264" 24 -c:v libx264 -preset medium -bf 3 -f h264
moving "$media/hevc-b-pictures.hevc" 24 "${elementary_x265[@]}" -x265-params "$x265_run"
moving "$media/mpeg2-b-pictures.m2v" 24 -c:v mpeg2video -g 12 -bf 2 -f mpeg2video
# Open groups of 30 frames whose picture order count wraps every 32 frames, past two wraps.
moving "$media/h264-open-groups.h264" 72 -c:v libx264 -preset medium -bf 3 \
  -x264-params keyint=30:open-gop=1 -f h264
# Each cut leaves a hole of two pictures.
for cut in h264-b-pictures.h264:17:.h264 hevc-b-pictures.hevc:20:.hevc \
  mpeg2-b-pictures.m2v:20:.m2v h264-open-groups.h264:70:-past-a-wrap.h264; do
  IFS=: read -r stream before ending <<<"$cut"
  packet "$media/$stream" "$before"
  truncated "$media/$stream" "$offset" "cut-after-a-picture-shown-later$ending"
done
# The second group of a stream with groups of 28, 30 and 2 pictures alone, packets 28 to 57: an
# open group whose two B pictures shown first FFmpeg leaves out, as they rest on a picture before
# the stream. The group holds more pictures than a hole near the end can be from, so the places
# it lacks at its start must not count.
moving "$scratch/three-groups.m2v" 60 -c:v mpeg2video -g 30 -bf 2 -f mpeg2video
log starts-with-an-open-group.m2v
packet "$scratch/three-groups.m2v" 28
group_start=$offset
packet "$scratch/three-groups.m2v" 58
bytes_of "$scratch/three-groups.m2v" "$group_start" "$((offset - group_start))" \
  >"$media/starts-with-an-open-group.m2v"

# --- Streams the decoder does not analyse -----------------------------------------------------
# docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md
# has the rule these files test. MPEG-2 video and MPEG audio in a transport stream and in a
# program stream, as a broadcast recording holds them. The tone is FFmpeg's own sine source.
# Arguments: the output, then the options after the inputs.
with_audio() {
  local output=$1 input
  shift
  log "${output##*/}"
  mapfile -t input < <(raw yuv420p 64x32)
  ff "${input[@]}" -f lavfi -i sine=frequency=440:sample_rate=48000:duration=0.36 \
    -map 0:v -map 1:a -frames:v 9 -threads 1 -map_metadata -1 -fflags +bitexact \
    -flags:v +bitexact -flags:a +bitexact -c:v mpeg2video -q:v 2 -c:a mp2 -b:a 64k "$@" "$output"
}
with_audio "$scratch/audio.ts" -f mpegts
with_audio "$scratch/audio.mpg" -f vob
# The bytes of a file as hex digits, two per byte.
hex_of() {
  od -An -v -tx1 "$1" | tr -d ' \n'
}
# Writes 0x55 bytes into a file. Arguments: the file, the first byte and the byte after the last.
fill() {
  head -c "$(($3 - $2))" /dev/zero | tr '\0' '\125' |
    dd of="$1" bs=1 seek="$2" conv=notrunc status=none
}
# Copies a file and overwrites the data of the first packet of an elementary stream after its
# header. In a transport stream the overwrite ends with the 188-byte transport packet. In a
# program stream it ends with the packet of the elementary stream. Arguments: the source, the
# stream's start code as hex digits, prefix included, and the name of the copy.
overwritten() {
  local hex before at header end
  log "$3"
  cp "$1" "$media/$3"
  hex=$(hex_of "$1")
  before=${hex%%"$2"*}
  if [ "$before" = "$hex" ] || [ $((${#before} % 2)) -ne 0 ]; then
    log "$(basename "$1") holds no start code $2"
    exit 1
  fi
  at=$((${#before} / 2))
  # The header of a packet of an elementary stream: the start code, the packet length in 2
  # bytes, 2 bytes of flags and the length of the rest of the header in 1 byte.
  header=$((at + 9 + 16#${hex:$(((at + 8) * 2)):2}))
  if [ "${1##*.}" = ts ]; then
    end=$((at / 188 * 188 + 188))
  else
    end=$((at + 6 + 16#${hex:$(((at + 4) * 2)):4}))
  fi
  fill "$media/$3" "$header" "$end"
}
audio=000001c0
video=000001e0
# The audio starts in the middle of a frame, as in a recording cut out of a longer stream.
overwritten "$scratch/audio.ts" "$audio" audio-starts-inside-a-frame.ts
overwritten "$scratch/audio.mpg" "$audio" audio-starts-inside-a-frame.mpg
# The same, and the data of the transport packet after the first one of the video overwritten
# too: damage to both streams. That packet carries the rest of the first picture. It has the
# video stream's number 0x100, no start of a packet of the elementary stream, and an adaptation
# field of stuffing before the data.
overwritten "$scratch/audio.ts" "$audio" damaged-audio-and-video.ts
video_hex=$(hex_of "$scratch/audio.ts")
video_start=${video_hex%%"$video"*}
next_packet=$(((${#video_start} / 2 / 188 + 1) * 188))
if [ "${video_hex:$((next_packet * 2)):7}" != 4701003 ]; then
  log "the transport packet after the first video packet of audio.ts is not the one expected"
  exit 1
fi
data=$((next_packet + 5 + 16#${video_hex:$(((next_packet + 4) * 2)):2}))
fill "$media/damaged-audio-and-video.ts" "$data" "$((next_packet + 188))"

# --- Sequence parameter sets that describe the colours in different ways ----------------------
# docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md
# has the rule these files test. Each joins two streams of three frames byte for byte. FFmpeg
# keeps the colour tags of a set that describes the colours for frames whose own set describes
# none, also for frames before it.
encode "$scratch/no-description.h264" yuv420p 16x8 3 "${x264[@]}" -f h264
encode "$scratch/description.h264" yuv420p 16x8 3 -vf "$bt709" "${x264[@]}" -f h264
encode "$scratch/full-range.h264" yuv420p 16x8 3 -vf setparams=range=pc "${x264[@]}" -f h264
x265=(-c:v libx265 -preset medium -x265-params "$x265_run:lossless=1" -f hevc)
encode "$scratch/no-description.hevc" yuv420p 64x32 3 "${x265[@]}"
encode "$scratch/description.hevc" yuv420p 64x32 3 -vf "$bt709" "${x265[@]}"
# These two each state their colours, and their pictures are decoded in another order than shown.
bt601="$(tags tv smpte170m smpte170m smpte170m)"
encode "$scratch/bt709-b-pictures.hevc" yuv420p 64x32 4 -vf "$bt709" "${x265[@]}" -bf 2
encode "$scratch/bt601-b-pictures.hevc" yuv420p 64x32 4 -vf "$bt601" "${x265[@]}" -bf 2
for parts in \
  "no-description description h264 unproven-colour-description-after-none" \
  "description no-description h264 unproven-no-colour-description-after-one" \
  "no-description full-range h264 unproven-full-range-after-no-colour-description" \
  "description description h264 colour-description-twice" \
  "no-description description hevc unproven-colour-description-after-none" \
  "description no-description hevc unproven-no-colour-description-after-one" \
  "description description hevc colour-description-twice" \
  "bt709-b-pictures bt601-b-pictures hevc colour-changes"; do
  read -r first_part last_part codec name <<<"$parts"
  log "$name.$codec"
  cat "$scratch/$first_part.$codec" "$scratch/$last_part.$codec" >"$media/$name.$codec"
done

# --- The sequence parameter set FFmpeg makes up for H.264 in MXF and MOV ---------------------
# docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md
# has the rule these files test. FFmpeg's MXF reader gives every H.264 stream that is 1920,
# 1440, 1280 or 960 pixels wide a configuration of its own: one of six sequence parameter sets
# that state the full range and BT.709, picked by the width and by whether the file says
# progressive. A stream that brings its own sets before its first slice replaces it.
# One lossless stream for each of the six sets, with sets of its own that state the narrow range.
for size in 1920x32 1440x32 1280x32 960x32; do
  encode "h264-in-mxf-${size%x*}-wide.mxf" yuv420p "$size" 3 -vf "$bt709" "${x264[@]}" -f mxf
done
for size in 1920x32 1440x32; do
  encode "h264-in-mxf-${size%x*}-wide-interlaced.mxf" yuv420p "$size" 3 \
    -vf "setfield=tff,$bt709" "${x264[@]}" -flags:v +ilme+ildct+bitexact -f mxf
done
# A stream with P and B frames at 1920 by 1080 that states BT.709, from the small source, and
# its copy by the ffmpeg program, which writes the made-up set into the configuration record of
# the MP4 file.
encode h264-long-gop.mxf yuv420p 64x32 3 -vf "scale=1920:1080:flags=neighbor,$bt709" \
  -c:v libx264 -preset medium -crf 30 -f mxf
log h264-long-gop-copied-from-mxf.mp4
ff -i "$media/h264-long-gop.mxf" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/h264-long-gop-copied-from-mxf.mp4"
# AVC-Intra of x264, whose sets describe no colours: class 100 at 1920 by 1080, interlaced, and
# class 50 at 960 by 720 and 50 frames per second. x264 fills every frame with filler data up to
# the size the class fixes, 568,832 bytes at class 100, which the copies leave out. No decoder
# reads filler data.
encode "$scratch/avc-intra-100.h264" yuv422p10le 64x32 3 \
  -vf scale=1920:1080:flags=neighbor,setfield=tff -c:v libx264 -preset medium \
  -avcintra-class 100 -flags:v +ilme+ildct+bitexact -f h264
RATE=50 encode "$scratch/avc-intra-50.h264" yuv420p10le 64x32 3 \
  -vf scale=960:720:flags=neighbor -c:v libx264 -preset medium -avcintra-class 50 -f h264
# Copies a bare AVC-Intra stream without some kinds of unit. Arguments: the stream in the
# scratch directory without its ending, the frames per second, the unit types to leave out, the
# name of the copy, then the options of the output.
avc_intra_copy() {
  local stream=$1 rate=$2 types=$3 name=$4
  shift 4
  log "$name"
  ff -fflags +genpts -r "$rate" -i "$scratch/$stream.h264" -c copy \
    -bsf:v "filter_units=remove_types=$types" -map_metadata -1 -fflags +bitexact "$@" \
    "$media/$name"
}
avc_intra_copy avc-intra-100 25 12 avc-intra-100.mxf -f mxf
# In a MOV file the ffmpeg program gives the stream a sample entry of AVC-Intra and no
# configuration, and FFmpeg's MOV reader makes up the same sets as its MXF reader. The second
# file has no parameter sets of its own, as the class allows, so FFmpeg decodes it with the
# made-up ones.
avc_intra_copy avc-intra-50 50 12 avc-intra-50.mov
avc_intra_copy avc-intra-50 50 '7|8|12' avc-intra-50-without-parameter-sets.mov
# The same in MXF, where the container can state a range: none, the levels 64, 940 and 897 of the
# narrow range as the BBC's bmx writes them, and the levels of the full range as the ffmpeg program
# writes them into a copy. FFmpeg's MXF writer takes the kind of the video from the stream's own
# sets, so each file is written with them, and their units then get the type of filler data, 12,
# which no decoder reads.
for range in unspecified tv pc; do
  case $range in
    unspecified) name=avc-intra-50-without-parameter-sets.mxf ;;
    tv) name=avc-intra-50-without-parameter-sets-in-a-narrow-range-container.mxf ;;
    pc) name=unproven-avc-intra-50-without-parameter-sets-in-a-full-range-container.mxf ;;
  esac
  avc_intra_copy avc-intra-50 50 12 "$name" -color_range "$range" -f mxf
  for header in 67 68; do
    units=$(offsets_of "$media/$name" "00 00 01 $header")
    if [ "$(wc -w <<<"$units")" -ne 3 ]; then
      log "$name does not hold three units with the header $header"
      exit 1
    fi
    for unit in $units; do
      written_over "$name" "$((unit + 3))" '\x0c'
    done
  done
done
# The copy of the ffmpeg program holds the made-up set in its configuration record, and its
# container states the full range and BT.709 of that set.
log unproven-avc-intra-50-without-parameter-sets-copied.mp4
ff -i "$media/avc-intra-50-without-parameter-sets.mov" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/unproven-avc-intra-50-without-parameter-sets-copied.mp4"
# AVC-Intra whose own sets state the full range, as those of camera recordings do. In a MOV file its
# sample entry names the format. In MXF the label of the coding does, which FFmpeg's writer gives only
# to frames of the size the class fixes. So the label of the copies is written over, from that of the
# High 10 Intra profile to that of class 50 of SMPTE RP 2027 at 720 lines and 50 frames per second.
# Their containers state no range, the narrow range and the full range. One file keeps the label of
# the profile, which other H.264 has too.
full_range=(-c copy -bsf:v "filter_units=remove_types=12,h264_metadata=video_full_range_flag=1"
  -map_metadata -1 -fflags +bitexact)
log avc-intra-50-full-range.mov
ff -fflags +genpts -r 50 -i "$scratch/avc-intra-50.h264" "${full_range[@]}" \
  "$media/avc-intra-50-full-range.mov"
log h264-high-10-intra-full-range.mxf
ff -fflags +genpts -r 50 -i "$scratch/avc-intra-50.h264" "${full_range[@]}" -f mxf \
  "$media/h264-high-10-intra-full-range.mxf"
for copy in \
  "unspecified avc-intra-50-full-range.mxf" \
  "tv avc-intra-50-full-range-in-a-narrow-range-container.mxf" \
  "pc unproven-avc-intra-50-full-range-in-a-full-range-container.mxf"; do
  read -r range name <<<"$copy"
  log "$name"
  ff -fflags +genpts -r 50 -i "$scratch/avc-intra-50.h264" "${full_range[@]}" -color_range "$range" \
    -f mxf "$media/$name"
  label=$(offsets_of "$media/$name" "06 0e 2b 34 04 01 01 0a 04 01 02 02 01 32 20 01")
  for at in $label; do
    written_over "$name" "$((at + 14))" '\x21\x09'
  done
done
# The set of FFmpeg's table, which camera recordings carry too, before each frame of a stream in a
# container that names neither the format nor a colour.
log avc-intra-50-with-the-set-of-the-table.ts
ff -i "$media/avc-intra-50-without-parameter-sets.mov" -c copy -bsf:v dump_extra=freq=all \
  -map_metadata -1 -fflags +bitexact "$media/avc-intra-50-with-the-set-of-the-table.ts"
# AVC-Intra whose own sets change partway: the matrix, the transfer function and the primaries under the
# full range, and the range alone. Their containers state no colours.
no_colours=(-color_range unspecified -color_primaries unspecified -color_trc unspecified -colorspace unspecified)
for part in "full-bt709 1 1" "full-bt601 1 6" "narrow-bt709 0 1"; do
  read -r name full colours <<<"$part"
  ff -i "$scratch/avc-intra-50.h264" -c copy -bsf:v "h264_metadata=video_full_range_flag=$full:\
colour_primaries=$colours:transfer_characteristics=$colours:matrix_coefficients=$colours" \
    -f h264 "$scratch/avc-intra-50-$name.h264"
done
# Smaller pictures of the same shape, which state the same as the first.
RATE=50 encode "$scratch/small.h264" yuv420p10le 64x32 3 -vf scale=480:360:flags=neighbor,setsar=4/3 \
  -c:v libx264 -preset medium -profile:v high10 -g 1 -f h264
ff -i "$scratch/small.h264" -c copy -bsf:v "h264_metadata=video_full_range_flag=1:\
colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1" -f h264 "$scratch/avc-intra-50-small.h264"
for joined in \
  "full-bt709 full-bt601 avc-intra-50-full-range-colour-changes.mov" \
  "full-bt709 small avc-intra-50-full-range-with-smaller-pictures.mov" \
  "narrow-bt709 full-bt709 unproven-avc-intra-50-full-range-from-the-fourth-frame.mov"; do
  read -r first last name <<<"$joined"
  cat "$scratch/avc-intra-50-$first.h264" "$scratch/avc-intra-50-$last.h264" >"$scratch/avc-intra-50-joined.h264"
  avc_intra_copy avc-intra-50-joined 50 12 "$name" "${no_colours[@]}" -tag:v ai5q
done
# The first frame of the stream without its parameter sets, then the whole stream: FFmpeg
# decodes the first of the four frames with the made-up sets, and the second brings the stream's
# own. While the ffmpeg program looks for the size of the joined stream it reports that the
# first frame names a set it has not read, which the log level leaves out.
ff -i "$scratch/avc-intra-50.h264" -c copy -frames:v 1 -bsf:v 'filter_units=remove_types=7|8' \
  -f h264 "$scratch/avc-intra-50-first-frame.h264"
cat "$scratch/avc-intra-50-first-frame.h264" "$scratch/avc-intra-50.h264" \
  >"$scratch/avc-intra-50-after-a-frame-without.h264"
avc_intra_copy avc-intra-50-after-a-frame-without 50 12 \
  unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov -loglevel fatal
# The stream's own sets describe the colours in two ways: three frames with none, then three
# with BT.709.
encode "$scratch/wide-no-description.h264" yuv420p 1920x32 3 "${x264[@]}" -f h264
encode "$scratch/wide-description.h264" yuv420p 1920x32 3 -vf "$bt709" "${x264[@]}" -f h264
cat "$scratch/wide-no-description.h264" "$scratch/wide-description.h264" \
  >"$scratch/wide-joined.h264"
log unproven-colour-description-after-none.mxf
ff -i "$scratch/wide-joined.h264" -c copy -map_metadata -1 -fflags +bitexact -f mxf \
  "$media/unproven-colour-description-after-none.mxf"

# --- A container that states other colours than its stream -----------------------------------
# docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md
# has the rule these files test. Each copies the H.264 stream whose `colr` box and parameter sets
# both state BT.709 and the narrow range, and changes one tag in the stream or in the container.
# The stream's transfer function of SMPTE 170M is a curve of the same television systems.
for changed in \
  "-bsf:v h264_metadata=transfer_characteristics=13 unproven-srgb-in-the-stream-only.mp4" \
  "-bsf:v h264_metadata=transfer_characteristics=13 unproven-srgb-in-the-stream-only.mkv" \
  "-color_trc iec61966-2-1 unproven-srgb-in-the-container-only.mp4" \
  "-bsf:v h264_metadata=video_full_range_flag=1 unproven-full-range-in-the-stream-only.mp4" \
  "-bsf:v h264_metadata=transfer_characteristics=6 smpte170m-transfer-in-the-stream-only.mp4"; do
  read -r option value name <<<"$changed"
  log "$name"
  ff -i "$media/h264-420-8-bt709.mp4" -c copy -map_metadata -1 -fflags +bitexact \
    "$option" "$value" "$media/$name"
done
# MXF has one label for the transfer functions of gamma 2.2 and 2.8, which FFmpeg reads as 2.2.
# The MPEG-2 stream states gamma 2.8.
encode mpeg2-gamma28.mxf yuv420p 16x8 3 -vf "$(tags tv bt470bg bt470bg bt470bg)" \
  -c:v mpeg2video -q:v 2 -f mxf
# The configuration record of the MP4 copy with level 4 in its sequence parameter set, where
# FFmpeg's made-up set says 4.1: a set FFmpeg did not make up, which describes the colours in
# another way than the set in the frames. The level is the fourth byte of the set.
not_made_up=unproven-colour-description-of-a-configuration-set-ffmpeg-did-not-make-up.mp4
log "$not_made_up"
cp "$media/h264-long-gop-copied-from-mxf.mp4" "$media/$not_made_up"
made_up_set=$(offsets_of "$media/$not_made_up" "67 7a 10 29 b6 d4")
if [ "$(wc -w <<<"$made_up_set")" -ne 1 ]; then
  log "$not_made_up holds the start of the made-up set at: $made_up_set"
  exit 1
fi
written_over "$not_made_up" $((made_up_set + 3)) '\x28'

# --- Headers of other codecs that describe the colours in different ways ---------------------
# docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md
# has the rule these files test. FFmpeg's decoders for AV1, MPEG-4 Part 2 and PNG keep the
# colours of a header that states them for frames whose own header states none.
# Joins two streams in a container with FFmpeg's concat demuxer. Arguments: the first part, the
# last part and the name of the join.
joined() {
  log "${3##*/}"
  printf 'ffconcat version 1.0\nfile %s\nfile %s\n' "$1" "$2" >"$scratch/parts.ffconcat"
  ff -safe 0 -f concat -i "$scratch/parts.ffconcat" -c copy -map_metadata -1 -fflags +bitexact \
    "$3"
}
# AV1 joins its streams byte for byte, as H.264 and HEVC do.
encode "$scratch/no-description.obu" yuv420p 64x32 3 "${av1[@]}" "${av1_at_25[@]}" -f obu
encode "$scratch/description.obu" yuv420p 64x32 3 -vf "$bt709" "${av1[@]}" "${av1_at_25[@]}" \
  -f obu
encode "$scratch/bt601.obu" yuv420p 64x32 3 -vf "$bt601" "${av1[@]}" "${av1_at_25[@]}" -f obu
for parts in \
  "no-description description unproven-colour-description-after-none" \
  "description no-description unproven-no-colour-description-after-one" \
  "description description colour-description-twice" \
  "description bt601 colour-changes"; do
  read -r first_part last_part name <<<"$parts"
  log "$name.obu"
  cat "$scratch/$first_part.obu" "$scratch/$last_part.obu" >"$media/$name.obu"
done
# FFmpeg's MPEG-4 encoder writes a visual object header without a video signal type before
# every frame. The copies with one have each rewritten: video format 5, the narrow range, and
# primaries, transfer function and matrix 1, or 6 each, then the stuffing to the next byte
# (ISO/IEC 14496-2, 6.2.2).
encode "$scratch/no-description.m4v" yuv420p 64x32 3 -c:v mpeg4 -q:v 4 -f m4v
hex=$(hex_of "$scratch/no-description.m4v")
without=${hex//000001b58913/}
if [ "${hex:0:22}" != "000001b001000001b58913" ] || [ "${without//000001b5/}" != "$without" ]; then
  echo "the MPEG-4 encoder wrote another visual object header than the one rewritten" >&2
  exit 1
fi
for part in "description 1d4040405f" "bt601 1d4181819f"; do
  read -r name signal_type <<<"$part"
  # shellcheck disable=SC2059 # the format string is hexadecimal escapes of the bytes
  printf "$(printf '%s' "${hex//000001b58913/000001b589$signal_type}" | sed 's/../\\x&/g')" \
    >"$scratch/$name.m4v"
done
joined description.m4v no-description.m4v "$media/unproven-no-colour-description-after-one.avi"
joined no-description.m4v description.m4v "$media/unproven-colour-description-after-none.avi"
joined description.m4v description.m4v "$media/colour-description-twice.avi"
joined description.m4v bt601.m4v "$media/colour-changes.avi"
# Frames before the first visual object header take the tags a later one states.
hex=$(hex_of "$scratch/no-description.m4v")
# shellcheck disable=SC2059 # the format string is hexadecimal escapes of the bytes
printf "$(printf '%s' "${hex//000001b58913/}" | sed 's/../\\x&/g')" >"$scratch/no-header.m4v"
joined no-header.m4v description.m4v "$media/unproven-colour-description-after-no-header.avi"
# PNG: FFmpeg's encoder writes a gAMA chunk, with a cICP chunk, for the gamma 2.2 of BT.470 M.
encode "$scratch/no-chunks.mkv" rgb24 64x32 3 -c:v png
encode "$scratch/chunks.mkv" rgb24 64x32 3 -vf setparams=color_trc=bt470m -c:v png
joined no-chunks.mkv chunks.mkv "$media/unproven-colour-chunks-after-none.mkv"
joined chunks.mkv no-chunks.mkv "$media/unproven-no-colour-chunks-after-some.mkv"
joined chunks.mkv chunks.mkv "$media/colour-chunks-twice.mkv"
# The same chunks on the other side of the picture data: the three pictures with chunks, the
# last with its `gAMA` chunk, which is 16 bytes long, moved behind its `IDAT` chunk, after three
# as they are. FFmpeg sets the tags of a frame at its first `IDAT` chunk and libpng passes over
# a `gAMA` chunk after it, so the picture states its colours in another way than the first.
# FFmpeg copies the packets into a new file, so the check value of the Matroska cluster fits.
moved="$scratch/chunks.mkv"
gama=$(($(offsets_of "$moved" "67 41 4d 41" | tail -n 1) - 4))
data=$(($(offsets_of "$moved" "49 44 41 54" | tail -n 1) - 4))
data_end=$((data + 12 + $(big_endian_number_at "$moved" "$data")))
if [ "$data" -ne $((gama + 16)) ]; then
  echo "the last gAMA chunk of $moved does not end at its IDAT chunk" >&2
  exit 1
fi
{
  head -c "$gama" "$moved"
  bytes_of "$moved" "$data" $((data_end - data))
  bytes_of "$moved" "$gama" 16
  tail -c "+$((data_end + 1))" "$moved"
} >"$scratch/chunk-after-data.mkv"
joined chunks.mkv chunk-after-data.mkv "$media/unproven-colour-chunk-after-the-picture-data.mkv"
# Prints a PNG chunk with its length and its check value. Arguments: the type and the data as
# hexadecimal pairs with spaces between them.
png_chunk() {
  {
    printf '%s' "$1"
    bytes_of_hex_pairs "$2"
  } >"$scratch/png-chunk"
  bytes_of_hex_pairs "$(bytes_of_number $(($(stat -c %s "$scratch/png-chunk") - 4)))"
  cat "$scratch/png-chunk"
  png_check_value_of "$scratch/png-chunk"
}
# Copies a PNG or an animated PNG with the chunks from standard input put in at a byte offset,
# where a chunk starts. Arguments: the fixture, the offset, and the path of the copy.
with_chunks_at() {
  local source="$media/$1" at=$2
  {
    head -c "$at" "$source"
    cat
    tail -c "+$((at + 1))" "$source"
  } >"$3"
}
# Does that with `gAMA` chunks in the media directory. Arguments: the fixture, the offset, the
# name of the copy, and the value of each chunk.
with_gama_chunks_at() {
  local value
  log "$3"
  for value in "${@:4}"; do
    png_chunk gAMA "$(bytes_of_number "$value")"
  done | with_chunks_at "$1" "$2" "$media/$3"
}
# A `gAMA` chunk holds the gamma times 100,000. FFmpeg's decoder names a transfer function for
# 45,455, which is 1 / 2.2, and none for 55,556, which is 1 / 1.8, so the frames of such a file
# look as if it stated no transfer function. The chunk goes after `IHDR`, which ends at byte 33,
# and in one file after the `fcTL` chunk of the first frame, which ends at byte 112 of
# `apng-rgb-8.apng`: FFmpeg's reader hands on the chunks from there with the first packet. Why
# the files that state a gamma are measured with its power:
# docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md.
# Why the one with two chunks gets no verdict:
# docs/adr/0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md.
with_gama_chunks_at apng-rgb-8.apng 33 apng-gama-of-1-over-1.8.apng 55556
with_gama_chunks_at apng-rgb-8.apng 112 apng-gama-of-1-over-1.8-after-the-first-fctl-chunk.apng 55556
with_gama_chunks_at still.png 33 png-gama-of-1-over-1.8.png 55556
with_gama_chunks_at apng-rgb-8.apng 33 unproven-two-gama-chunks.apng 55556 45455
with_gama_chunks_at apng-rgb-8.apng 33 apng-gama-of-1-over-2.2.apng 45455
with_gama_chunks_at apng-rgb-8.apng 33 apng-gama-of-zero.apng 0
# Each header puts its colour description before the gamma of 2.2. Both ICC
# profiles carry the name sRGB, but only Display P3 uses the sRGB curve.
log apng-cicp-and-gama.apng
png_chunk cICP "01 0d 00 01" |
  with_chunks_at apng-gama-of-1-over-2.2.apng 33 "$media/apng-cicp-and-gama.apng"
log apng-display-p3-and-gama.apng
png_chunk iCCP "$(od -An -v -tx1 /icc/DisplayP3-v4.iccp)" |
  with_chunks_at apng-gama-of-1-over-2.2.apng 33 "$media/apng-display-p3-and-gama.apng"
log unproven-scrgb-and-gama.apng
png_chunk iCCP "$(od -An -v -tx1 /icc/scRGB-v2.iccp)" |
  with_chunks_at apng-gama-of-1-over-2.2.apng 33 "$media/unproven-scrgb-and-gama.apng"
# The cICP chunk omits its range byte ahead of the recognised profile.
log unproven-short-cicp-and-profile.apng
png_chunk cICP "01 0d 00" |
  with_chunks_at apng-display-p3-and-gama.apng 33 "$media/unproven-short-cicp-and-profile.apng"
# A `gAMA` chunk of five bytes: 45,455 and one byte more. FFmpeg reads the first four, and
# libpng passes over the chunk.
log unproven-gama-chunk-of-five-bytes.apng
png_chunk gAMA "$(bytes_of_number 45455) 07" |
  with_chunks_at apng-rgb-8.apng 33 "$media/unproven-gama-chunk-of-five-bytes.apng"
# A colour chunk FFmpeg does not take, in a file that states 1 / 1.8. An `iCCP` chunk holds the
# name of its profile, a zero byte, the compression method 0 and the profile as a zlib stream.
# In the first file the stream is the two letters "no". In the second it holds one zero byte,
# and the last byte of the check value of the chunk, at offset 56, is turned over. In the third
# that byte of the `gAMA` chunk is, at offset 48. FFmpeg reports each as an error, so none of
# these files is read by its `gAMA` chunk or as one with a profile.
log damaged-profile-that-is-no-zlib-stream.apng
{
  png_chunk iCCP "78 00 00 6e 6f"
  png_chunk gAMA "$(bytes_of_number 55556)"
} | with_chunks_at apng-rgb-8.apng 33 "$media/damaged-profile-that-is-no-zlib-stream.apng"
{
  png_chunk iCCP "78 00 00 78 9c 63 00 00 00 01 00 01"
  png_chunk gAMA "$(bytes_of_number 55556)"
} | with_chunks_at apng-rgb-8.apng 33 "$scratch/profile-and-gama.apng"
flipped "$scratch/profile-and-gama.apng" 56 damaged-check-value-of-a-profile.apng
flipped "$media/apng-gama-of-1-over-1.8.apng" 48 damaged-check-value-of-a-gama-chunk.apng
# Motion JPEG: FFmpeg's encoder writes the comment CS=ITU601 in each narrow-range picture, and
# its decoder keeps the narrow range for every picture after one with the comment.
encode "$scratch/narrow.avi" yuv420p 64x32 3 -vf setparams=range=tv -color_range tv -c:v mjpeg \
  -q:v 4 -strict -1
encode "$scratch/full.avi" yuv420p 64x32 3 -vf format=yuvj420p -c:v mjpeg -q:v 4
joined narrow.avi full.avi "$media/unproven-no-range-comment-after-one.avi"
joined full.avi narrow.avi "$media/unproven-range-comment-after-none.avi"
joined narrow.avi narrow.avi "$media/range-comment-twice.avi"
# ProRes states the colours in each frame header, and FFmpeg's frames show a change of them,
# for the check of each frame's tags against the first.
encode "$scratch/bt709.mov" yuv422p10le 64x32 3 -vf "$bt709" -c:v prores_ks -profile:v proxy
encode "$scratch/bt601.mov" yuv422p10le 64x32 3 -vf "$(tags tv smpte170m smpte170m smpte170m)" \
  -c:v prores_ks -profile:v proxy
joined bt709.mov bt601.mov "$media/colour-changes.mov"

# --- Alternative transfer characteristics messages --------------------------------------------
# docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md
# and docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md
# have the rule these files test. An HLG broadcast states BT.2020 in its sets and HLG in this SEI
# message. x265 writes the message before every picture that can start a sequence, x264 before
# every key frame, an IDR picture. A key frame every third frame makes three sequences of nine
# frames.
hlg_sets="$(tags tv bt2020 bt2020-10 bt2020nc)"
x265_options=$x265_run:lossless=1:keyint=3:min-keyint=3:scenecut=0
x264_options=keyint=3:min-keyint=3:scenecut=0
encode hevc-hlg-message-every-sequence.mp4 yuv420p10le 64x32 9 -vf "$hlg_sets" -c:v libx265 \
  -preset medium -x265-params "$x265_options:atc-sei=18"
encode h264-hlg-message-every-packet.mkv yuv420p10le 16x8 3 -vf "$hlg_sets" "${x264[@]}" \
  -x264-params keyint=1:alternative-transfer=arib-std-b67
encode h264-hlg-message-in-key-frames.mkv yuv420p10le 16x8 9 -vf "$hlg_sets" \
  "${x264[@]}" -x264-params "$x264_options:alternative-transfer=arib-std-b67"
# Two slices to a picture, so that a picture is held against the message once, not per slice.
encode h264-hlg-message-in-key-frames-of-two-slices.mkv yuv420p10le 64x32 9 -vf "$hlg_sets" \
  "${x264[@]}" -x264-params "$x264_options:slices=2:alternative-transfer=arib-std-b67"
# The sets of this copy state HLG like the messages, as x265 writes them for HLG, and the `colr`
# box keeps the BT.2020 curve: no fallback of the stream, so the file is not read.
# docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md
hlg_sets_copy=unproven-hlg-in-the-parameter-sets-under-a-bt2020-container.mp4
log "$hlg_sets_copy"
ff -i "$media/hevc-hlg-message-every-sequence.mp4" -c copy -map_metadata -1 -fflags +bitexact \
  -bsf:v hevc_metadata=transfer_characteristics=18 "$media/$hlg_sets_copy"
for parts in "hlg 18 arib-std-b67" "pq 16 smpte2084" "no-message"; do
  read -r name value x264_value <<<"$parts"
  encode "$scratch/$name.hevc" yuv420p10le 64x32 3 -vf "$hlg_sets" -c:v libx265 -preset medium \
    -x265-params "$x265_options${value:+:atc-sei=$value}" -f hevc
  encode "$scratch/$name.h264" yuv420p10le 16x8 3 -vf "$hlg_sets" "${x264[@]}" \
    -x264-params "$x264_options${x264_value:+:alternative-transfer=$x264_value}" -f h264
done
for parts in \
  "hlg no-message unproven-no-transfer-message-after-one unproven-h264-no-transfer-message-after-one" \
  "no-message hlg unproven-transfer-message-after-none unproven-h264-transfer-message-after-none" \
  "hlg pq unproven-other-transfer-message unproven-h264-other-transfer-message" \
  "hlg hlg transfer-message-twice h264-transfer-message-twice"; do
  read -r first_part last_part hevc_name h264_name <<<"$parts"
  log "$hevc_name.hevc"
  cat "$scratch/$first_part.hevc" "$scratch/$last_part.hevc" >"$media/$hevc_name.hevc"
  log "$h264_name.h264"
  cat "$scratch/$first_part.h264" "$scratch/$last_part.h264" >"$media/$h264_name.h264"
done
# x264 writes no message that leaves the transfer function unspecified. A copy of the HLG stream
# whose message (type 147, size 1, HLG, then the stop bit) says 2, unspecified, follows the HLG
# stream: FFmpeg gives the frames of an H.264 stream after it the transfer function of the sets.
hex=$(hex_of "$scratch/hlg.h264")
before=${hex%%93011280*}
if [ "$before" = "$hex" ] || [ $((${#before} % 2)) -ne 0 ]; then
  log "hlg.h264 holds no HLG message"
  exit 1
fi
cp "$scratch/hlg.h264" "$scratch/unspecified.h264"
printf '\002' | dd of="$scratch/unspecified.h264" bs=1 seek=$((${#before} / 2 + 2)) conv=notrunc \
  status=none
log unproven-h264-unspecified-transfer-message-after-hlg.h264
cat "$scratch/hlg.h264" "$scratch/unspecified.h264" \
  >"$media/unproven-h264-unspecified-transfer-message-after-hlg.h264"
# x265 writes the message with the value it is given, 2 too. The two streams have the same sets,
# so FFmpeg gives the frames of the second the HLG of the first stream's message, not what their
# own message says.
encode "$scratch/unspecified.hevc" yuv420p10le 64x32 3 -vf "$hlg_sets" -c:v libx265 -preset medium \
  -x265-params "$x265_options:atc-sei=2" -f hevc
log unproven-unspecified-transfer-message-after-hlg.hevc
cat "$scratch/hlg.hevc" "$scratch/unspecified.hevc" \
  >"$media/unproven-unspecified-transfer-message-after-hlg.hevc"

# --- Dolby Vision configurations ---------------------------------------------------------------
# docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md
# has the rule these files test. A Dolby Vision file states its profile, and what else its base
# layer is compatible with, in a box of the sample entry: here `dvcC` for profile 5 and `dvvC`
# for profile 8. The encoders here write no Dolby Vision, so these are streams of x265 with the
# box put in. Their pictures are the test picture, and the configuration alone says Dolby Vision.
# Copies an MP4 file whose movie box follows its media data, with a box put at the end of the
# sample entry of one track. The movie box, the five boxes around the sample entry and the entry
# grow by the box. Arguments: the file, the box as hexadecimal pairs, the name of the copy, and
# the number of the track, 1 where none is given.
with_a_box_in_the_sample_entry() {
  log "$3"
  local sized="$scratch/$3.sized" added start size end type nth
  added=$(wc -w <<<"$2")
  cp "$1" "$sized"
  # The last "moov": the media data before the movie box may hold the same four bytes.
  start=$(($(offsets_of "$1" "6d 6f 6f 76" | tail -n 1) - 4))
  for type in "6d 6f 6f 76" "74 72 61 6b" "6d 64 69 61" "6d 69 6e 66" "73 74 62 6c" \
    "73 74 73 64" entry; do
    if [ "$type" = entry ]; then
      # After the size and the type of stsd, its version and flags and its number of entries.
      start=$((start + 16))
    else
      # The track boxes follow each other in the movie box, and every other box is the first
      # of its type from where its parent starts.
      nth=1
      if [ "$type" = "74 72 61 6b" ]; then
        nth=${4:-1}
      fi
      start=$(($(offsets_of "$1" "$type" | awk -v from="$start" '$1 >= from' | sed -n "${nth}p") - 4))
    fi
    size=$(big_endian_number_at "$1" "$start")
    end=$((start + size))
    bytes_of_hex_pairs "$(bytes_of_number $((size + added)))" |
      dd of="$sized" bs=1 seek="$start" conv=notrunc status=none
  done
  {
    head -c "$end" "$sized"
    bytes_of_hex_pairs "$2"
    tail -c "+$((end + 1))" "$sized"
  } >"$media/$3"
}
# Prints a Dolby Vision configuration box of 32 bytes. After the size and the type come version
# 1.0, two bytes with the profile in seven bits, level 1 in six, and one bit each for a reshaping
# stream, an enhancement layer and a base layer, a byte with the compatibility of the base layer
# in its high four bits, and 19 zero bytes. Arguments: the type, then the two bytes and the byte
# with the compatibility, all as hexadecimal pairs.
dolby_vision_box() {
  printf '00 00 00 20 %s 01 00 %s %s %s' "$1" "$2" "$3" \
    "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00"
}
dolby_vision=(-c:v libx265 -preset medium -x265-params "$x265_run:lossless=1")
# Profile 5: the base layer is compatible with nothing (0), and the stream states no colours.
encode "$scratch/dolby-vision-profile-5.mp4" yuv420p10le 64x32 3 "${dolby_vision[@]}"
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-5.mp4" \
  "$(dolby_vision_box "64 76 63 43" "0a 0d" 00)" unproven-dolby-vision-profile-5.mp4
# Profile 8 with a base layer that is HDR10 (1), which a player without Dolby Vision shows.
encode "$scratch/dolby-vision-profile-8.mp4" yuv420p10le 64x32 3 \
  -vf "$(tags tv bt2020 smpte2084 bt2020nc)" "${dolby_vision[@]}"
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-8.mp4" \
  "$(dolby_vision_box "64 76 76 43" "10 0d" 10)" dolby-vision-profile-8-hdr10.mp4
# The same pictures in bare HEVC. Only the third carries Dolby Vision metadata so checking
# the first alone misses it. Append a synthetic type 62 unit with three linear mappings from
# 0 to 1023, no residual and no display metadata. The profile and full-range bits distinguish
# the headers, and each ends with its own CRC and a stop bit.
bare_five=unproven-dolby-vision-profile-5.hevc
bare_eight=dolby-vision-profile-8-hdr10.hevc
log "$bare_five"
ff -i "$media/unproven-dolby-vision-profile-5.mp4" -c copy \
  -bsf:v hevc_mp4toannexb,hevc_metadata=video_full_range_flag=1 "$media/$bare_five"
log "$bare_eight"
ff -i "$media/dolby-vision-profile-8-hdr10.mp4" -c copy -bsf:v hevc_mp4toannexb "$media/$bare_eight"
mapping="d9 41 3c 00 ff e0 07 ff 00 3f ff 40 00 80 01 a0 00 40 00 d0 00 20 00 00"
bytes_of_hex_pairs "00 00 00 01 7c 01 19 08 09 00 40 e6 $mapping 63 24 5d 47 80" >>"$media/$bare_five"
bytes_of_hex_pairs "00 00 00 01 7c 01 19 08 09 08 40 e4 $mapping 56 28 c7 e0 80" >>"$media/$bare_eight"
# Three configurations that are refused each for another reason: profile 8 with a base layer
# compatible with nothing, profile 5 with a base layer that is HDR10, which profile 5 never has,
# and profile 8 without a base layer in the stream.
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-8.mp4" \
  "$(dolby_vision_box "64 76 76 43" "10 0d" 00)" \
  unproven-dolby-vision-profile-8-compatible-with-nothing.mp4
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-5.mp4" \
  "$(dolby_vision_box "64 76 63 43" "0a 0d" 10)" unproven-dolby-vision-profile-5-with-hdr10.mp4
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-8.mp4" \
  "$(dolby_vision_box "64 76 76 43" "10 0c" 10)" unproven-dolby-vision-without-a-base-layer.mp4
# Profile 7 in two video tracks, as an Ultra HD Blu-ray has it: the first track states a base
# layer that is the HDR10 of the disc (6) and no enhancement layer, the second an enhancement
# layer with the reshaping stream and no base layer. The first track holds the test picture and
# the second a grey one, so the frames show which track was decoded. FFmpeg picks the track
# with the higher bit rate, which is the first.
encode "$scratch/dolby-vision-enhancement-layer.mp4" yuv420p10le 64x32 3 \
  -vf "geq=lum=512:cb=512:cr=512,$(tags tv bt2020 smpte2084 bt2020nc)" "${dolby_vision[@]}"
log dolby-vision-profile-7-in-two-tracks.mp4
ff -i "$scratch/dolby-vision-profile-8.mp4" -i "$scratch/dolby-vision-enhancement-layer.mp4" \
  -map 0:v -map 1:v -c copy -map_metadata -1 -fflags +bitexact \
  "$scratch/dolby-vision-two-tracks.mp4"
with_a_box_in_the_sample_entry "$scratch/dolby-vision-two-tracks.mp4" \
  "$(dolby_vision_box "64 76 63 43" "0e 09" 60)" dolby-vision-profile-7-base-track.mp4 1
mv "$media/dolby-vision-profile-7-base-track.mp4" "$scratch/dolby-vision-profile-7-base-track.mp4"
with_a_box_in_the_sample_entry "$scratch/dolby-vision-profile-7-base-track.mp4" \
  "$(dolby_vision_box "64 76 63 43" "0e 0e" 60)" dolby-vision-profile-7-in-two-tracks.mp4 2
for name in unproven-dolby-vision-profile-5 dolby-vision-profile-8-hdr10; do
  log "$name.mkv"
  ff -i "$media/$name.mp4" -c copy -map_metadata -1 -fflags +bitexact "$media/$name.mkv"
done
# Profile 7 in Matroska, where the configuration of an enhancement layer track often says the
# stream holds a base layer too: rpu, el and bl all 1. FFmpeg's Matroska reader pairs the one
# HEVC track with such a configuration with the one other HEVC track, without that flag. The
# tracks are ordinary streams, alike in all FFmpeg picks a track by, and Matroska states no bit
# rate, so FFmpeg picks the first: the track with the configuration in the one file, the track
# without in the other. The third file has the configuration on its one track. In the fourth
# the first track states no base layer (bl 0), which FFmpeg pairs all the same.
# Arguments: the name without `.mkv`, which track gets the box, the two bytes of the box with the
# profile and the flags, and the streams of the tracks.
dolby_vision_in_matroska() {
  local name=$1 track=$2 flags=$3
  shift 3
  local inputs=() maps=() stream
  for stream in "$@"; do
    maps+=(-map "$((${#inputs[@]} / 2)):v")
    inputs+=(-i "$stream")
  done
  ff "${inputs[@]}" "${maps[@]}" -c copy -map_metadata -1 -fflags +bitexact \
    "$scratch/$name-tracks.mp4"
  with_a_box_in_the_sample_entry "$scratch/$name-tracks.mp4" \
    "$(dolby_vision_box "64 76 63 43" "$flags" 60)" "$name.mp4" "$track"
  mv "$media/$name.mp4" "$scratch/$name.mp4"
  log "$name.mkv"
  ff -i "$scratch/$name.mp4" -map 0 -c copy -map_metadata -1 -fflags +bitexact "$media/$name.mkv"
}
dolby_vision_in_matroska unproven-dolby-vision-enhancement-layer-track-first 1 "0e 0f" \
  "$scratch/dolby-vision-enhancement-layer.mp4" "$scratch/dolby-vision-profile-8.mp4"
dolby_vision_in_matroska dolby-vision-profile-7-base-layer-track-first 2 "0e 0f" \
  "$scratch/dolby-vision-profile-8.mp4" "$scratch/dolby-vision-enhancement-layer.mp4"
dolby_vision_in_matroska dolby-vision-profile-7-in-one-track 1 "0e 0f" \
  "$scratch/dolby-vision-profile-8.mp4"
dolby_vision_in_matroska \
  unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer 1 "0e 0e" \
  "$scratch/dolby-vision-enhancement-layer.mp4" "$scratch/dolby-vision-profile-8.mp4"

# --- Container crops ----------------------------------------------------------------------------
# Matroska's PixelCrop elements and MP4's clean aperture ask a player to show part of the stored
# picture. Grey MPEG-2 pictures, 25 a second, 64 by 32: in one the left and right 16 columns turn
# black and white each frame, and the crop takes them off; in the other 14 columns in the middle
# do, 22% of the stored picture and 44% of the 32 columns the same crop leaves.
crop_source() {
  # The file and the luma of a sample from X and N.
  ff -f lavfi -i color=gray:size=64x32:rate=25 -frames:v 25 -an -threads 1 -map_metadata -1 \
    -fflags +bitexact -flags:v +bitexact -vf "format=yuv420p,geq=lum='$2':cb=128:cr=128" \
    -c:v mpeg2video -q:v 2 -g 25 -bf 0 -f mpeg2video "$1"
}
crop_source "$scratch/flashing-border.m2v" \
  'if(lt(X\,16)+gte(X\,48)\,if(mod(N\,2)\,235\,16)\,128)'
crop_source "$scratch/flash-in-the-middle.m2v" \
  'if(gte(X\,25)*lt(X\,39)\,if(mod(N\,2)\,235\,16)\,128)'
split_packets "$scratch/flashing-border.m2v" "$scratch/flashing-border-packets"
split_packets "$scratch/flash-in-the-middle.m2v" "$scratch/flash-in-the-middle-packets"
matroska flashing-border.mkv V_MPEG2 64 32 "" "$scratch"/flashing-border-packets/*
CROP="16 0 16 0" matroska container-crop-over-a-flashing-border.mkv V_MPEG2 64 32 "" \
  "$scratch"/flashing-border-packets/*
CROP="16 0 16 0" matroska container-crop-around-a-flash.mkv V_MPEG2 64 32 "" \
  "$scratch"/flash-in-the-middle-packets/*
# The ffmpeg program writes the crop of a Matroska file it copies as a clean aperture.
log container-crop-around-a-flash.mp4
ff -i "$media/container-crop-around-a-flash.mkv" -c copy -map_metadata -1 -fflags +bitexact \
  "$media/container-crop-around-a-flash.mp4"

# --- MPEG-1 video in elementary streams --------------------------------------------------------
# An elementary stream stores no frame times. The times FFmpeg makes up for MPEG-1 video hold one
# frame for two frame periods near the start; seizurecheck shows each frame one frame period after
# the one before.
# mpeg1.m1v has B pictures, and this copy of its pictures has none.
mpeg1_untimed=(-c:v mpeg1video -q:v 2 -g 4 -sc_threshold 1000000000 -slices 2)
encode mpeg1-without-b-pictures.m1v yuv420p 64x32 9 "${mpeg1_untimed[@]}" -bf 0 -f mpeg1video
# mpeg1.m1v from its second group on, which is open: FFmpeg leaves out the B picture shown before
# that group's I picture.
packet "$mpeg1" 3
without "$mpeg1" 0 "$offset" mpeg1-starting-with-an-open-group.m1v
# At 24,000/1,001 frames per second. FFmpeg's reader of elementary streams states 25 frames per
# second for every stream, and the sequence header states the stream's own rate.
RATE=24000/1001 encode mpeg1-at-24000-over-1001.m1v yuv420p 64x32 9 "${mpeg1_untimed[@]}" \
  -bf 1 -f mpeg1video
RATE=24000/1001 encode mpeg2-at-24000-over-1001.m2v yuv420p 64x32 9 -c:v mpeg2video -q:v 2 \
  -g 4 -bf 1 -sc_threshold 1000000000 -f mpeg2video
# The pictures of mpeg1.m1v in a program stream, which stores their times.
encode mpeg1-program-stream.mpg yuv420p 64x32 9 "${mpeg1_untimed[@]}" -bf 1 -f mpeg
# MPEG-2 without B pictures, which FFmpeg times right.
encode mpeg2-without-b-pictures.m2v yuv420p 64x32 9 -c:v mpeg2video -q:v 2 -g 4 -bf 0 \
  -sc_threshold 1000000000 -f mpeg2video
# 180 black pictures at 30 frames per second, a group of 150 each, without the first packet: a
# recording cut out of a longer stream. FFmpeg reads no sequence header when it opens the stream,
# so it states 25 frames per second, and seizurecheck reads the rate when the first header comes.
log "$scratch/long-groups.m1v"
ff -f lavfi -i color=black:size=64x32:rate=30 -frames:v 180 -an -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact -c:v mpeg1video -q:v 2 -g 150 -bf 2 \
  -sc_threshold 1000000000 -f mpeg1video "$scratch/long-groups.m1v"
packet "$scratch/long-groups.m1v" 1
without "$scratch/long-groups.m1v" 0 "$offset" mpeg1-at-30-cut-before-a-long-group.m1v

# --- Stream crops -------------------------------------------------------------------------------
# An H.264 stream states its crop in the sequence parameter set. Lossless pictures, 64 by 32: the
# left 2 columns turn black and white each frame, and all other luma samples are 16 plus 3 times
# their column. The crop takes 2 columns off the left, 2 rows off the top, 4 columns off the right
# and 4 rows off the bottom, which leaves 58 by 26 pixels from column 2 on.
log stream-crop-over-a-flashing-left-edge.mkv
ff -f lavfi -i color=gray:size=64x32:rate=25 -frames:v 4 -an -threads 1 -map_metadata -1 \
  -fflags +bitexact -flags:v +bitexact \
  -vf "format=yuv420p,geq=lum='if(lt(X\,2)\,if(mod(N\,2)\,235\,16)\,16+3*X)':cb=128:cr=128" \
  "${x264[@]}" -bsf:v h264_metadata=crop_left=2:crop_top=2:crop_right=4:crop_bottom=4 \
  "$media/stream-crop-over-a-flashing-left-edge.mkv"

# --- MPEG-1 video in AVI -----------------------------------------------------------------------
# An AVI file stores the order of the pictures and no presentation times. seizurecheck shows each
# frame one period of the sequence header's rate after the one before, where the file's decoding
# times step by that period.
encode mpeg1-in-avi.avi yuv420p 64x32 9 "${mpeg1_untimed[@]}" -bf 2 -f avi
encode mpeg1-in-avi-without-b-pictures.avi yuv420p 64x32 9 "${mpeg1_untimed[@]}" -bf 0 -f avi
copy_to_avi() {
  log "$2"
  ff -i "$media/$1" -c copy -map_metadata -1 -fflags +bitexact -f avi "$media/$2"
}
copy_to_avi mpeg1-starting-with-an-open-group.m1v mpeg1-in-avi-starting-with-an-open-group.avi
# The program stream's times are in 1/90,000 s, so the AVI file gets a time base of its own
# rather than one frame.
copy_to_avi mpeg1-program-stream.mpg mpeg1-in-avi-copied-from-a-program-stream.avi
# A period of 1,001/24,000 s is 25.025 ticks of 1/600 s, and the AVI file steps by 25.
copy_to_avi mpeg1-at-24000-over-1001.m1v mpeg1-in-avi-at-24000-over-1001-in-ticks-of-1-600.avi
log mpeg1-in-avi-at-another-rate-than-its-sequence-header.avi
ff -i "$media/mpeg1-without-b-pictures.m1v" -c copy -bsf:v setts=ts=N:time_base=1/30 -r 30 \
  -map_metadata -1 -fflags +bitexact -f avi \
  "$media/mpeg1-in-avi-at-another-rate-than-its-sequence-header.avi"
# Prints where an AVI tag of a fixture starts, in bytes: the first one in the file, or with
# "last" the last one before the index. Arguments: the fixture, the tag in hex digits, "first"
# or "last".
avi_tag_at() {
  local hex stored before
  hex=$(hex_of "$media/$1")
  if [ "$3" = last ]; then
    stored=${hex%%69647831*}
    if [ "$stored" = "$hex" ]; then
      log "$1 holds no index"
      exit 1
    fi
    before=${stored%"$2"*}
  else
    stored=$hex
    before=${hex%%"$2"*}
  fi
  if [ "$before" = "$stored" ] || [ $((${#before} % 2)) -ne 0 ]; then
    log "$1 holds no tag $2"
    exit 1
  fi
  printf '%s' $((${#before} / 2))
}
# Prints the number a fixture stores at an offset, the least significant byte first.
# Arguments: the fixture, the offset and how many bytes the number takes.
number_at() {
  local bytes number=0 byte
  read -ra bytes < <(od -An -v -tu1 -j "$2" -N "$3" "$media/$1")
  if [ "${#bytes[@]}" -ne "$3" ]; then
    log "$1 ends before byte $(($2 + $3))"
    exit 1
  fi
  for ((byte = $3 - 1; byte >= 0; byte--)); do
    number=$((number << 8 | bytes[byte]))
  done
  printf '%s' "$number"
}
# Copies a fixture. Arguments: the fixture and the name of the copy.
avi_copied() {
  log "$2"
  cp "$media/$1" "$media/$2"
}
# Copies a fixture and writes bytes over the copy. Arguments: the fixture, the name of the copy,
# the offset and the bytes, with escapes for printf's %b.
avi_overwritten() {
  avi_copied "$1" "$2"
  written_over "$2" "$3" "$4"
}
index=$(avi_tag_at mpeg1-in-avi.avi 69647831 first)
# The tag "idx1" is overwritten with "JUNK", so the file has no index.
avi_overwritten mpeg1-in-avi.avi mpeg1-in-avi-without-an-index.avi "$index" JUNK
# Entries of 16 bytes follow the tag "idx1" and the length of the chunk: a tag, flags, where the
# chunk starts and its length. The fifth and the last are marked as entries of stream 99, which
# the file does not have, so FFmpeg's index leaves those chunks out, while its reader reads them
# from the stored chunks.
avi_overwritten mpeg1-in-avi.avi mpeg1-in-avi-leaving-a-chunk-out-of-its-index.avi \
  $((index + 8 + 4 * 16)) 99dc
avi_overwritten mpeg1-in-avi.avi mpeg1-in-avi-leaving-its-last-chunk-out-of-its-index.avi \
  $((index + 8 + 8 * 16)) 99dc
# The last entry is given the start of the seventh chunk, so the index lists that chunk twice and
# leaves the last one out. Given the start of the chunk of the entry just before it, FFmpeg would
# take the file for one whose chunks are not stored in order, and read it by its index.
log mpeg1-in-avi-indexing-a-chunk-twice.avi
cp "$media/mpeg1-in-avi.avi" "$media/mpeg1-in-avi-indexing-a-chunk-twice.avi"
dd if="$media/mpeg1-in-avi.avi" of="$media/mpeg1-in-avi-indexing-a-chunk-twice.avi" bs=1 \
  skip=$((index + 8 + 6 * 16 + 8)) seek=$((index + 8 + 8 * 16 + 8)) count=4 conv=notrunc \
  status=none
# The tag of the last stored chunk, "00dc", is overwritten with "JUNK", so FFmpeg's reader skips
# the chunk the index lists.
last_chunk=$(avi_tag_at mpeg1-in-avi.avi 30306463 last)
avi_overwritten mpeg1-in-avi.avi mpeg1-in-avi-indexing-a-chunk-it-does-not-store.avi \
  "$last_chunk" JUNK
# The seventh chunk is empty: the file leaves a frame out, and FFmpeg's reader skips it.
encode mpeg1-in-avi-leaving-out-a-frame.avi yuv420p 64x32 9 "${mpeg1_untimed[@]}" -bf 0 \
  -vf 'setpts=N+gte(N\,5)' -fps_mode passthrough -f avi

# --- The two indexes of an AVI file -----------------------------------------------------------
# An AVI file can have two indexes: idx1, whose offsets count from the tag "movi" or, in some
# files, from the start of the file, and the OpenDML index, whose part "indx" in the header of a
# stream points at parts "ix00" that list its chunks. Readers go by one or the other, and guess
# where the offsets of idx1 count from. Every chunk of raw video has the same length, so an entry
# that lists another chunk still lists a whole frame.
encode raw-in-avi.avi yuv420p 64x32 9 -c:v rawvideo -f avi
raw_avi=raw-in-avi.avi
raw_avi_length=$(stat -c %s "$media/$raw_avi")
movi=$(avi_tag_at "$raw_avi" 6d6f7669 first)
movi_length=$(number_at "$raw_avi" $((movi - 4)) 4)
# idx1 follows the list that starts with the tag "movi", and the file ends with it.
idx1=$((movi + movi_length))
idx1_tag=$(dd if="$media/$raw_avi" bs=1 skip="$idx1" count=4 status=none)
idx1_length=$(number_at "$raw_avi" $((idx1 + 4)) 4)
if [ "$idx1_tag" != idx1 ] || [ $((idx1 + 8 + idx1_length)) -ne "$raw_avi_length" ]; then
  log "$raw_avi does not end with idx1 after its chunks"
  exit 1
fi
# An entry of idx1 has 16 bytes: a tag, flags, where the chunk starts and its length.
entries=$((idx1_length / 16))
first_entry=$((idx1 + 8))
fifth_entry=$((first_entry + 16 * 4))
# The fifth entry of idx1 is marked as one of stream 99, which the file does not have, so a reader
# that goes by the index leaves the fifth chunk out, while FFmpeg reads it from the stored chunks.
avi_overwritten "$raw_avi" raw-in-avi-leaving-a-chunk-out-of-its-index.avi "$fifth_entry" 99dc
# The fifth entry of idx1 gives its chunk the length of two chunks and a header, so a reader that
# goes by the index reads the sixth chunk with it.
fifth_length=$(number_at "$raw_avi" $((fifth_entry + 12)) 4)
avi_overwritten "$raw_avi" raw-in-avi-whose-index-gives-a-chunk-another-length.avi \
  $((fifth_entry + 12)) "$(little_endian $((2 * fifth_length + 8)) 4)"
# The fifth entry of idx1 is given the start of the fourth chunk, so a reader that goes by the
# index shows the fourth chunk twice, while FFmpeg leaves the entry out.
fourth_chunk=$(number_at "$raw_avi" $((first_entry + 16 * 3 + 8)) 4)
avi_overwritten "$raw_avi" raw-in-avi-whose-index-lists-a-chunk-twice-in-a-row.avi \
  $((fifth_entry + 8)) "$(little_endian "$fourth_chunk" 4)"
# The file gets an OpenDML index that lists the chunks idx1 lists: a part "ix00" appended to the
# file, whose offsets count from the tag "movi" and point at the data after a chunk's tag and
# length, and a part "indx" written over the space FFmpeg keeps for it in the stream's header.
two_indexes=raw-in-avi-with-two-indexes.avi
ix00_length=$((24 + 8 * entries))
ix00_entries=''
for ((entry = 0; entry < entries; entry++)); do
  chunk=$(number_at "$raw_avi" $((first_entry + 16 * entry + 8)) 4)
  chunk_length=$(number_at "$raw_avi" $((first_entry + 16 * entry + 12)) 4)
  ix00_entries+="$(little_endian $((chunk + 8)) 4)$(little_endian "$chunk_length" 4)"
done
avi_overwritten "$raw_avi" "$two_indexes" "$raw_avi_length" "ix00$(little_endian "$ix00_length" 4)\
$(little_endian 2 2)$(little_endian 0 1)$(little_endian 1 1)$(little_endian "$entries" 4)00dc\
$(little_endian "$movi" 8)$(little_endian 0 4)$ix00_entries"
written_over "$two_indexes" 4 "$(little_endian $((raw_avi_length + ix00_length)) 4)"
strl=$(avi_tag_at "$raw_avi" 7374726c first)
kept=$(avi_tag_at "$raw_avi" 4a554e4b first)
kept_length=$(number_at "$raw_avi" $((kept + 4)) 4)
if [ "$kept" -lt "$strl" ] || [ "$kept" -gt "$movi" ] || [ "$kept_length" -lt 40 ]; then
  log "$raw_avi keeps no space for indx in the header of its stream"
  exit 1
fi
written_over "$two_indexes" "$kept" indx
written_over "$two_indexes" $((kept + 8)) "$(little_endian 4 2)$(little_endian 0 1)\
$(little_endian 0 1)$(little_endian 1 4)00dc$(little_endian 0 12)\
$(little_endian "$raw_avi_length" 8)$(little_endian $((ix00_length + 8)) 4)\
$(little_endian "$entries" 4)"
# The fifth entry of idx1 is given the start of the seventh chunk.
seventh_chunk=$(number_at "$raw_avi" $((first_entry + 16 * 6 + 8)) 4)
avi_overwritten "$two_indexes" \
  raw-in-avi-whose-idx1-lists-another-chunk-than-its-opendml-index.avi $((fifth_entry + 8)) \
  "$(little_endian "$seventh_chunk" 4)"
# The fifth entry of idx1 is marked as one of stream 99, which the file does not have.
avi_overwritten "$two_indexes" \
  raw-in-avi-whose-idx1-leaves-out-a-chunk-its-opendml-index-lists.avi "$fifth_entry" 99dc
# The flag AVIF_MUSTUSEINDEX, 0x20 among the flags of the main header "avih", makes FFmpeg read
# the chunks in the order of the index.
read_by_its_index=raw-in-avi-read-by-its-index.avi
avih=$(avi_tag_at "$raw_avi" 61766968 first)
avih_flags=$(number_at "$raw_avi" $((avih + 20)) 4)
avi_overwritten "$raw_avi" "$read_by_its_index" $((avih + 20)) \
  "$(little_endian $((avih_flags | 0x20)) 4)"
# A copy of the first chunk is stored after idx1, where no index lists it, so FFmpeg, which reads
# the file by its index, stops before it, and a reader that reads on past the index shows it.
stored_after_the_index=raw-in-avi-read-by-its-index-storing-a-chunk-after-it.avi
first_chunk=$((movi + $(number_at "$raw_avi" $((first_entry + 8)) 4)))
first_chunk_length=$((8 + $(number_at "$raw_avi" $((first_entry + 12)) 4)))
avi_copied "$read_by_its_index" "$stored_after_the_index"
dd if="$media/$raw_avi" bs=1 skip="$first_chunk" count="$first_chunk_length" status=none \
  >>"$media/$stored_after_the_index"
written_over "$stored_after_the_index" 4 \
  "$(little_endian $((raw_avi_length - 8 + first_chunk_length)) 4)"
# The fourth and the fifth entry of idx1 swap their chunks, so FFmpeg, which reads the file by
# its index, shows the fifth chunk before the fourth, and a reader that reads the chunks in the
# order they are stored, as from a pipe, shows them in that order.
fifth_chunk=$(number_at "$raw_avi" $((fifth_entry + 8)) 4)
in_another_order=raw-in-avi-read-by-its-index-listing-two-chunks-in-another-order.avi
avi_overwritten "$read_by_its_index" "$in_another_order" $((first_entry + 16 * 3 + 8)) \
  "$(little_endian "$fifth_chunk" 4)"
written_over "$in_another_order" $((fifth_entry + 8)) "$(little_endian "$fourth_chunk" 4)"
# The tag of the last stored chunk is overwritten with "ABCD", a name no reader knows, which a
# reader that reads the chunks in the order they are stored searches byte by byte.
last_raw_chunk=$(avi_tag_at "$raw_avi" 30306463 last)
avi_overwritten "$read_by_its_index" \
  raw-in-avi-read-by-its-index-storing-a-chunk-of-an-unknown-name.avi "$last_raw_chunk" ABCD
# The same chunk is named as one of stream 99, which the file does not have, and FFmpeg searches
# such a chunk byte by byte too.
avi_overwritten "$read_by_its_index" \
  raw-in-avi-read-by-its-index-storing-a-chunk-of-a-stream-it-does-not-have.avi \
  "$last_raw_chunk" 99dc
# idx1 leaves out its first entry, and lists the chunks from the second on.
from_the_second=raw-in-avi-whose-idx1-starts-at-its-second-chunk.avi
without "$media/$read_by_its_index" "$first_entry" 16 "$from_the_second"
written_over "$from_the_second" $((idx1 + 4)) "$(little_endian $((idx1_length - 16)) 4)"
written_over "$from_the_second" 4 "$(little_endian $((raw_avi_length - 8 - 16)) 4)"
# Every offset of idx1 counts from the start of the file.
from_the_start=raw-in-avi-whose-idx1-offsets-count-from-the-start-of-the-file.avi
avi_copied "$raw_avi" "$from_the_start"
for ((entry = 0; entry < entries; entry++)); do
  chunk=$(number_at "$raw_avi" $((first_entry + 16 * entry + 8)) 4)
  written_over "$from_the_start" $((first_entry + 16 * entry + 8)) \
    "$(little_endian $((chunk + movi)) 4)"
done
# The tag "idx1" is overwritten with "JUNK", so these files have no index, and the size the header
# "RIFF" gives the file is overwritten. From a pipe, FFmpeg cannot learn the file's length, takes a
# chunk only if it is no longer than that size and the 8 bytes of the header, and searches a longer
# one byte by byte for other chunks. A chunk of the video is as long as that in the first file and
# a byte longer in the second.
riff_size_fits=raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-8-bytes.avi
avi_overwritten "$raw_avi" "$riff_size_fits" "$idx1" JUNK
written_over "$riff_size_fits" 4 "$(little_endian $((fifth_length - 8)) 4)"
riff_size_short=raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-9-bytes.avi
avi_overwritten "$raw_avi" "$riff_size_short" "$idx1" JUNK
written_over "$riff_size_short" 4 "$(little_endian $((fifth_length - 9)) 4)"
# The first of these with the fifth chunk given the length of two chunks and a header, so that it
# holds the sixth: FFmpeg reads the two as one packet from the file, and from a pipe searches the
# fifth chunk and finds the sixth inside it.
riff_size_holding=raw-in-avi-without-an-index-whose-fifth-chunk-holds-the-sixth.avi
avi_copied "$riff_size_fits" "$riff_size_holding"
written_over "$riff_size_holding" $((movi + 4 + 4 * (8 + fifth_length) + 4)) \
  "$(little_endian $((2 * fifth_length + 8)) 4)"
# The same with a size of 0, which FFmpeg takes for no size at all.
riff_size_0=raw-in-avi-without-an-index-whose-riff-size-is-0.avi
avi_overwritten "$raw_avi" "$riff_size_0" "$idx1" JUNK
written_over "$riff_size_0" 4 "$(little_endian 0 4)"
# The same frames after a stream of PCM audio, so that the video is the second stream, its chunks
# are named 01dc, and idx1 lists the chunks of both streams. Audio of 8,000 samples a second has
# a scale of 1 and a rate of 8,000 in its header.
after_audio=raw-in-avi-after-audio.avi
log "$after_audio"
mapfile -t raw_input < <(raw yuv420p 64x32)
ff "${raw_input[@]}" -f lavfi -i anullsrc=sample_rate=8000:channel_layout=mono:duration=0.36 \
  -map 1:a -map 0:v -frames:v 9 -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -flags:a +bitexact -c:v rawvideo -c:a pcm_u8 -f avi "$media/$after_audio"
# The scale of the audio is written over with 9,000, more than its rate, and VLC leaves out a
# stream whose scale is greater than its rate, so it numbers the video as its first stream.
audio_strh=$(avi_tag_at "$after_audio" 73747268 first)
avi_overwritten "$after_audio" raw-in-avi-after-audio-that-vlc-leaves-out.avi \
  $((audio_strh + 8 + 20)) "$(little_endian 9000 4)"
# Every entry of idx1 for the video is marked as one of stream 99, which the file does not have,
# so idx1 lists the audio alone.
listing_audio_alone=raw-in-avi-after-audio-whose-idx1-lists-the-audio-alone.avi
avi_copied "$after_audio" "$listing_audio_alone"
audio_movi=$(avi_tag_at "$after_audio" 6d6f7669 first)
audio_idx1=$((audio_movi + $(number_at "$after_audio" $((audio_movi - 4)) 4)))
audio_entries=$(($(number_at "$after_audio" $((audio_idx1 + 4)) 4) / 16))
for ((entry = 0; entry < audio_entries; entry++)); do
  at=$((audio_idx1 + 8 + 16 * entry))
  if [ "$(dd if="$media/$after_audio" bs=1 skip="$at" count=4 status=none)" = 01dc ]; then
    written_over "$listing_audio_alone" "$at" 99dc
  fi
done

# --- An ASF file of GStreamer's writer ------------------------------------------------------
# An ASF file of GStreamer's asfmux, which writes a short data packet's length without the
# padding after it. FFmpeg's reader takes the padding as part of that length and reads 2 of the
# 3 frames. The random file ID, 24 bytes after the GUID of the File Properties Object and again
# in the Data Object and the index, and the creation date, 48 bytes after that GUID, are zeroed
# so that the file is the same on every run. Why:
# docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md.
frame_bytes=$((64 * 32 * 3 / 2))
head -c $((frame_bytes * 3)) "$sources/yuv420p-64x32.raw" >"$scratch/three-frames.yuv"
gst-launch-1.0 -q filesrc location="$scratch/three-frames.yuv" blocksize="$frame_bytes" \
  ! rawvideoparse width=64 height=32 format=i420 framerate=25/1 ! avenc_wmv2 \
  ! asfmux packet-size=1000 ! filesink location="$scratch/asfmux.asf" >&2
properties=$(offsets_of "$scratch/asfmux.asf" "a1 dc ab 8c 47 a9 cf 11 8e e4 00 c0 0c 20 53 65")
file_id=$(od -An -tx1 -v -j "$((properties + 24))" -N 16 "$scratch/asfmux.asf" | xargs)
id_ranges=()
file_ids=$(offsets_of "$scratch/asfmux.asf" "$file_id")
for at in $file_ids; do
  id_ranges+=("$at" 16)
done
zeroed "$scratch/asfmux.asf" asfmux-packet-length-without-its-padding.asf \
  "$((properties + 48))" 8 "${id_ranges[@]}"

# --- Coded pictures in ASF media objects ------------------------------------------------------
# Each control has 50 black frames. Read the header size and data-packet count from the file,
# rather than relying on offsets from another FFmpeg build. The last packet uses a word of
# padding; adding 1,200 makes the pinned decoder skip complete payloads without an error.
for asf_codec in h264 hevc mpeg4 mpeg2; do
  case "$asf_codec" in
    h264) asf_options=(-c:v libx264); header_bytes='\0\0\1\11\360' ;;
    hevc) asf_options=(-c:v libx265 -tag:v HEVC -x265-params pools=1:frame-threads=1:log-level=error:info=0)
      header_bytes='\0\0\1\106\1\120' ;;
    mpeg4) asf_options=(-c:v mpeg4); header_bytes='\0\0\1\262test' ;;
    mpeg2) asf_options=(-c:v mpeg2video); header_bytes='\0\0\0\0' ;;
  esac
  asf_name="asf-$asf_codec.asf"
  for asf_size in 3200 200; do
    asf_output="$asf_name"
    if [ "$asf_size" = 200 ]; then asf_output="asf-$asf_codec-split-objects.asf"; fi
    log "$asf_output"
    ff -f lavfi -i color=black:size=64x32:rate=25 -frames:v 50 -an -threads 1 \
      -map_metadata -1 -fflags +bitexact -flags:v +bitexact "${asf_options[@]}" -bf 0 \
      -packet_size "$asf_size" -f asf "$media/$asf_output"
  done
  asf_header=$(number_at "$asf_name" 16 8)
  asf_packets=$(number_at "$asf_name" $((asf_header + 40)) 8)
  asf_last=$((asf_header + 50 + (asf_packets - 1) * 3200))
  test "$(number_at "$asf_name" "$asf_last" 4)" = 285212802
  asf_padding=$(number_at "$asf_name" $((asf_last + 5)) 2)
  cp "$media/$asf_name" "$media/asf-$asf_codec-overstated-padding.asf"
  written_over "asf-$asf_codec-overstated-padding.asf" $((asf_last + 5)) \
    "$(little_endian $((asf_padding + 1200)) 2)"

  # Insert object 0 before object 1 in the first packet. It holds an access-unit delimiter,
  # user data, or MPEG-2 zero stuffing, never a picture. Keep the packet's fixed size.
  asf_first=$((asf_header + 50))
  asf_padding=$(number_at "$asf_name" $((asf_first + 5)) 2)
  asf_payloads=$(number_at "$asf_name" $((asf_first + 13)) 1)
  printf '%b' "$header_bytes" >"$scratch/asf-header"
  asf_header_length=$(stat -c %s "$scratch/asf-header")
  asf_added=$((17 + asf_header_length))
  test "$asf_padding" -ge "$asf_added"
  asf_header_only="asf-$asf_codec-header-object.asf"
  {
    bytes_of "$media/$asf_name" 0 $((asf_first + 14))
    printf '%b' "\201\0$(little_endian 0 4)\10$(little_endian "$asf_header_length" 4)\
$(little_endian 3100 4)$(little_endian "$asf_header_length" 2)"
    cat "$scratch/asf-header"
    bytes_of "$media/$asf_name" $((asf_first + 14)) $((3200 - 14 - asf_added))
    tail -c +$((asf_first + 3201)) "$media/$asf_name"
  } >"$media/$asf_header_only"
  written_over "$asf_header_only" $((asf_first + 13)) "$(little_endian $((asf_payloads + 1)) 1)"
  written_over "$asf_header_only" $((asf_first + 5)) "$(little_endian $((asf_padding - asf_added)) 2)"
done

# Drop the sixth of nine independent pictures, leaving its slot at 200 ms empty.
ff -f lavfi -i color=black:size=64x32:rate=25 -frames:v 9 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v mpeg2video -g 1 -bf 0 \
  -bsf:v "noise=drop='eq(n,5)'" -packet_size 3200 -f asf "$media/asf-mpeg2-missing-frame.asf"
ff -f lavfi -i color=black:size=64x32:rate=25 -frames:v 9 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v mpeg2video -bf 2 \
  -packet_size 3200 -f asf "$media/asf-mpeg2-b-pictures.asf"
# Two cuts without encoding again. Each file opens with the I picture of an open group, and its first
# two B pictures predict from a picture before the cut. FFmpeg raises the first times of the second
# cut, which would be negative.
ff -f lavfi -i testsrc2=size=64x32:rate=25 -frames:v 50 -pix_fmt yuv420p -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v mpeg2video -qscale:v 2 -bf 2 \
  "$scratch/open-groups.mpg"
ff -ss 0.6 -i "$scratch/open-groups.mpg" -map_metadata -1 -fflags +bitexact -c copy -frames:v 12 \
  -packet_size 3200 -f asf "$media/asf-mpeg2-cut-in-an-open-group.asf"
ff -ss 0.5 -i "$scratch/open-groups.mpg" -map_metadata -1 -fflags +bitexact -c copy -frames:v 12 \
  -packet_size 3200 -f asf "$media/asf-mpeg2-cut-with-uneven-times.asf"

# Several slices still describe one picture. Audio first makes the selected video stream 2.
ff -f lavfi -i color=black:size=128x128:rate=25 -frames:v 3 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v libx264 -bf 0 \
  -x264-params slices=2 -f asf "$media/asf-h264-multiple-slices.asf"
ff -f lavfi -i color=black:size=128x128:rate=25 -frames:v 3 -an -threads 1 \
  -map_metadata -1 -fflags +bitexact -flags:v +bitexact -c:v libx265 -tag:v HEVC -bf 0 \
  -x265-params pools=1:frame-threads=1:ctu=32:slices=2:log-level=error:info=0 \
  -f asf "$media/asf-hevc-multiple-slices.asf"
ff -f lavfi -i color=black:size=64x32:rate=25 -f lavfi -i sine=sample_rate=8000 \
  -map 1:a -map 0:v -frames:v 50 -shortest -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -flags:a +bitexact -c:v libx264 -bf 0 -c:a wmav2 -b:a 24k \
  -f asf "$media/asf-h264-after-audio.asf"
# --- An FLV file of GStreamer's writer ------------------------------------------------------
# An FLV file of GStreamer's flvmux, written to a file it can seek in. Its onMetaData tag holds a
# string of more than 2,000 spaces, which is longer than FFmpeg's reader takes, and states the
# size of the file. The cut copy ends where the tag of the third frame starts. The creation date
# is zeroed so that the file is the same on every run. Why:
# docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md.
# flvmux writes the date as text whose length depends on the day of the month: "Tue Dec 1
# 12:00:00 2026" has 23 bytes, and a day of two digits gives 24 and a file one byte longer. So
# flvmux runs with the clock set to a fixed day of two digits, and the script checks the date.
flvmux_date='Wed Nov 18 12:00:00 2026'
FAKETIME='2026-11-18 12:00:00' FAKETIME_DONT_FAKE_MONOTONIC=1 \
  LD_PRELOAD=/usr/lib/faketime/libfaketime.so.1 \
  gst-launch-1.0 -q filesrc location="$scratch/three-frames.yuv" blocksize="$frame_bytes" \
  ! rawvideoparse width=64 height=32 format=i420 framerate=25/1 ! avenc_flv \
  ! flvmux ! filesink location="$scratch/flvmux.flv" >&2
# The length of the name, 12 bytes, the name creationdate and the type of a string, then the
# length of the string in 2 bytes.
created=$(offsets_of "$scratch/flvmux.flv" "00 0c 63 72 65 61 74 69 6f 6e 64 61 74 65 02")
if [ "$(wc -l <<<"$created")" != 1 ]; then
  log "flvmux.flv holds more than one creation date"
  exit 1
fi
read -r high low < <(od -An -tu1 -j"$((created + 15))" -N2 "$scratch/flvmux.flv")
date_bytes=$((high * 256 + low))
# The length is checked first: the comparison of the text alone would pass a length that takes
# in the zero byte after the date, because the shell drops zero bytes.
if [ "$date_bytes" != "${#flvmux_date}" ] ||
  [ "$(bytes_of "$scratch/flvmux.flv" "$((created + 17))" "$date_bytes")" != "$flvmux_date" ]; then
  log "flvmux.flv does not hold the creation date $flvmux_date"
  exit 1
fi
zeroed "$scratch/flvmux.flv" flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv \
  "$((created + 17))" "$date_bytes"
packet "$media/flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv" 2
truncated "$media/flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv" "$offset" \
  damaged-flvmux-cut-at-a-frame-boundary.flv

# Same-length final-tag damage from issue 250. Literal synthetic bytes preserve the exact
# GStreamer counterexample; repeat them for the longer FFmpeg tail. Packet positions come
# from each newly encoded file, so the copies do not depend on old byte offsets.
printf '%b' '\104\040\202\074\375\346\361\302\153\060\371\016\307\335\001\344\210\165\064\242\017\013\015\004\303\156\330\016\161\340\375\167\260\166\160\353\224\013\325\063\137\227\075\252\330\141\233\221\377\311\021\365\174\316\324\130\273\277\054\340\067\123\311\275\372\017\360\026\235\311\127\126\164\006\146\166\317\260\264\353\211\002\304\102\151\332\034\366\272\146\323\370\266\324\261\000\251\352\016\165\132\134\056\202\020\044\052\010\347\007\217\177\211\070\136\260\224\043\125\121\202\126\213\226\350\244\376\362\072\014\237\305\257\327\140\204\067\201\153\335\012\163\011\313\112\022\122\344\332\160\346\162\017\312\244\332\036\230\100\154\030\234\044\047\236\230\121\325\201\102\004\023\157\353\127\023\301\146\261\062\151\335\143\374\065\307\227\377\010\246\315\220\011\120\146\247\105\255\333\155\210\061\302\260\370\170\041\024\053\104\126\125\155\211\252\202\274\255\256\072\225\170\372\105\065\244\024\320\045\302\113\100\256\072\301\047' >"$scratch/flv-tail"
for flv_writer in flvmux ffmpeg; do
  if [ "$flv_writer" = flvmux ]; then
    flv_source="$media/flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv"
  else
    flv_source="$media/h264.flv"
  fi
  packet "$flv_source" 2
  flv_output="$media/damaged-$flv_writer-same-length-final-tag.flv"
  cp "$flv_source" "$flv_output"
  flv_end=$(wc -c <"$flv_source")
  while [ "$offset" -lt "$flv_end" ]; do
    flv_count=$((flv_end - offset))
    if [ "$flv_count" -gt 236 ]; then flv_count=236; fi
    dd if="$scratch/flv-tail" of="$flv_output" bs=1 seek="$offset" count="$flv_count" \
      conv=notrunc 2>/dev/null
    offset=$((offset + flv_count))
  done
done

# --- Invalid MPEG motion codes ---------------------------------------------------------------
# Zero the last byte of the first slice of the first B picture. The third start of slice 2
# follows it in both canonical nine-picture streams. This changes motion data, not stuffing:
# FFmpeg 9.0.2 without the motion-code patch accepts it without reporting an error.
for source in "$mpeg1" "$mpeg2"; do
  slice=$(offsets_of "$source" '00 00 01 02' | sed -n '3p')
  extension=${source##*.}
  byte=$(od -An -tu1 -j"$((slice - 1))" -N1 "$source" | tr -d ' ')
  case "$extension:$byte" in
    m1v:248|m2v:128) ;;
    *) log "unexpected MPEG motion-code source byte: $extension:$byte"; exit 1 ;;
  esac
  zeroed "$source" "damaged-invalid-motion-code.$extension" "$((slice - 1))" 1
done

# --- Typed MPEG coefficient refusals --------------------------------------------------------
# Replace only the first slice of the canonical 64x32 MPEG-2 stream. Each replacement
# holds four intra macroblocks. The first luma block has DC difference +8, then the
# escape run/level pairs below; every other block has zero DC difference and EOB.
# The slice uses linear quantization and the default intra matrix already in the stream.
# scale code 2, run 5/level 2047: inverse quantization needs saturation (11258).
# scale code 2, run 0/level 511 and run 3/level 430: coefficients fit, simple IDCT does not.
# scale code 2, run 0/level 0: a forbidden escape, not a supported zero run.
# scale code 1, run 4/level 862: reconstructs the supported upper endpoint 2047.
first_slice=$(offsets_of "$mpeg2" '00 00 01 01' | sed -n 1p)
second_slice=$(offsets_of "$mpeg2" '00 00 01 02' | sed -n 1p)
for variant in not-read-coefficient-saturation not-read-idct-arithmetic \
  damaged-coefficient-escape mpeg2-coefficient-boundary; do
  case "$variant" in
    not-read-coefficient-saturation) slice='\000\000\001\001\023\320\010\257\377\112\122\042\345\051\110\213\224\245\042\056\122\224\210\200' ;;
    not-read-idct-arithmetic) slice='\000\000\001\001\023\320\010\003\376\010\143\135\112\122\042\345\051\110\213\224\245\042\056\122\224\210\200' ;;
    damaged-coefficient-escape) slice='\000\000\001\001\023\320\010\000\001\112\122\042\345\051\110\213\224\245\042\056\122\224\210\200' ;;
    mpeg2-coefficient-boundary) slice='\000\000\001\001\013\320\010\206\275\112\122\042\345\051\110\213\224\245\042\056\122\224\210\200' ;;
  esac
  log "$variant.m2v"
  {
    head -c "$first_slice" "$mpeg2"
    printf '%b' "$slice"
    tail -c "+$((second_slice + 1))" "$mpeg2"
  } >"$media/$variant.m2v"
done

# --- MPEG macroblock quantiser updates -----------------------------------------------------
# Literal 32x16, 25 fps MPEG-2 streams: three pictures, one slice per picture.
# Slice scale code stays 2. The first macroblock updates it to 2 in each control.
# Intra MB type 01, implicit-zero-motion P type 00001, explicit-motion P type 00010.
# The P pictures use CBP 32 and vectors (0,0). The first coded block has escape
# run 0/level 16; intra DC difference +8. See README.md for the bit positions.
# The damaged twins change only each five-bit macroblock update from 00010 to 00000.
printf '%b' '\000\000\001\263\002\000\020\023\377\377\340\030\000\000\001\265\024\212\000\001\000\000\000\000\001\000\000\017\377\370\000\000\001\265\201\021\023\101\200\000\000\001\001\022\213\100\040\000\205\051\110\213\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\201\021\023\101\200\000\000\001\001\022\213\100\040\000\205\051\110\213\224\245\042\040\000\000\001\000\000\217\377\370\000\000\001\265\201\021\023\101\200\000\000\001\001\022\213\100\040\000\205\051\110\213\224\245\042\040\000\000\001\267' >"$media/mpeg2-quantiser-intra.m2v"
cp "$media/mpeg2-quantiser-intra.m2v" "$media/damaged-zero-quantiser-intra.m2v"
for offset in 44 78 112; do
  printf '\203' | dd of="$media/damaged-zero-quantiser-intra.m2v" bs=1 seek="$offset" conv=notrunc 2>/dev/null
done
printf '%b' '\000\000\001\263\002\000\020\023\377\377\340\030\000\000\001\265\024\212\000\001\000\000\000\000\001\000\000\017\377\370\000\000\001\265\201\021\023\101\200\000\000\001\001\023\320\010\000\041\112\122\042\345\051\110\210\000\000\001\000\000\127\377\373\200\000\000\001\265\201\021\023\101\200\000\000\001\001\022\021\120\040\000\205\070\000\000\001\000\000\227\377\373\200\000\000\001\265\201\021\023\101\200\000\000\001\001\022\021\120\040\000\205\070\000\000\001\267' >"$media/mpeg2-quantiser-zero-mv.m2v"
cp "$media/mpeg2-quantiser-zero-mv.m2v" "$media/damaged-zero-quantiser-zero-mv.m2v"
for offset in 78 107; do
  printf '\020' | dd of="$media/damaged-zero-quantiser-zero-mv.m2v" bs=1 seek="$offset" conv=notrunc 2>/dev/null
done
printf '%b' '\000\000\001\263\002\000\020\023\377\377\340\030\000\000\001\265\024\212\000\001\000\000\000\000\001\000\000\017\377\370\000\000\001\265\201\021\023\101\200\000\000\001\001\023\320\010\000\041\112\122\042\345\051\110\210\000\000\001\000\000\127\377\373\200\000\000\001\265\201\021\023\101\200\000\000\001\001\022\041\164\010\000\041\116\000\000\001\000\000\227\377\373\200\000\000\001\265\201\021\023\101\200\000\000\001\001\022\041\164\010\000\041\116\000\000\001\267' >"$media/mpeg2-quantiser-motion.m2v"
cp "$media/mpeg2-quantiser-motion.m2v" "$media/damaged-zero-quantiser-motion.m2v"
for offset in 78 107; do
  printf '\040' | dd of="$media/damaged-zero-quantiser-motion.m2v" bs=1 seek="$offset" conv=notrunc 2>/dev/null
done

# --- Lengths and names that contradict the file ---------------------------------------------------
# FFmpeg reads past each of these without an error and shows fewer pictures than the file holds,
# or ends the reading without saying that the file ends early. Why:
# docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md.
# Prints a number as escapes of its bytes for printf's %b, the most significant byte first.
# Arguments: the number and how many bytes it takes.
big_endian() {
  local escapes='' byte
  for ((byte = $2 - 1; byte >= 0; byte--)); do
    escapes+=$(printf '\\0%03o' $(($1 >> 8 * byte & 255)))
  done
  printf '%s' "$escapes"
}
# The AVI file written to a pipe holds three Motion JPEG pictures, each in a chunk `00dc`.
# FFmpeg gives the offset of a chunk's data, after its 8 bytes of name and length.
piped_avi=unstated-length-written-to-a-pipe.avi
# Writes a copy of that file with bytes put in before the chunk whose data `packet` found.
# Arguments: the name of the copy and the bytes, as `printf %b` reads them.
avi_with_before_the_chunk() {
  log "$1"
  {
    head -c $((offset - 8)) "$media/$piped_avi"
    printf '%b' "$2"
    tail -c "+$((offset - 7))" "$media/$piped_avi"
  } >"$media/$1"
}
packet "$media/$piped_avi" 1
# The second chunk renamed `0Xdc`, a name of no stream. FFmpeg, which reads the chunks of a file
# without an index in the order they are stored, looks for the next chunk byte by byte.
avi_overwritten "$piped_avi" damaged-chunk-named-for-no-stream.avi $((offset - 8)) 0Xdc
# The second chunk inside a chunk `JUNK`, which FFmpeg passes over by its length.
avi_with_before_the_chunk damaged-junk-chunk-holding-a-picture.avi \
  "JUNK$(little_endian $((8 + size + size % 2)) 4)"
# The second chunk renamed `JUNK`, with a length that reaches past the end of the file.
avi_overwritten "$piped_avi" damaged-junk-chunk-reaching-past-the-end.avi $((offset - 8)) \
  "JUNK$(little_endian 1000000 4)"
# Cut in the middle of the data of the third chunk, and 3 bytes into its name.
packet "$media/$piped_avi" 2
truncated "$media/$piped_avi" $((offset + size / 2)) damaged-cut-inside-a-packet.avi
truncated "$media/$piped_avi" $((offset - 5)) damaged-cut-inside-a-chunk-header.avi
# The chunk named for no stream, and the cut in the third chunk: the packet FFmpeg marks as
# corrupt is the first damage the reading meets, and the cut is its reason.
truncated "$media/damaged-chunk-named-for-no-stream.avi" $((offset + size / 2)) \
  damaged-chunk-named-for-no-stream-and-cut-inside-a-packet.avi
# The list `movi`, whose length the writer to a pipe leaves as 0xFFFFFFFF, given 2,000 bytes,
# past the end of the file, and given a length that ends it 100 bytes into the third chunk. The
# length counts from the type `movi`.
movi=$(offsets_of "$media/$piped_avi" '6d 6f 76 69')
if [ "$(wc -l <<<"$movi")" != 1 ]; then
  log "$piped_avi does not hold the type movi once"
  exit 1
fi
avi_overwritten "$piped_avi" damaged-list-movi-reaching-past-the-end.avi $((movi - 4)) \
  "$(little_endian 2000 4)"
avi_overwritten "$piped_avi" damaged-chunk-reaching-past-the-list-movi.avi $((movi - 4)) \
  "$(little_endian $((offset - 8 + 100 - movi)) 4)"
# The second chunk inside a chunk `JUNK`, renamed `00wb`, the letters of audio, which FFmpeg
# would read as a chunk of stream 0, the video, or `00pc`, a change of the palette of stream 0.
packet "$media/$piped_avi" 1
for renamed in wb:chunk-named-as-audio pc:palette-change; do
  name=damaged-junk-chunk-holding-a-${renamed#*:}.avi
  log "$name"
  {
    head -c $((offset - 8)) "$media/$piped_avi"
    printf 'JUNK%b00%s' "$(little_endian $((8 + size + size % 2)) 4)" "${renamed%%:*}"
    tail -c "+$((offset - 3))" "$media/$piped_avi"
  } >"$media/$name"
done
# The second chunk inside a list `rec ` that states 100 bytes fewer than it holds. Before the
# third chunk, a list of 2 bytes with the type `rec `, a part `AVIX` of 3 bytes, and the chunk
# inside 17 lists `rec ` inside one another. FFmpeg passes over the 12 bytes of the header and
# type of a list or a part `AVIX` inside `movi` and reads the chunks after them.
avi_with_before_the_chunk damaged-chunk-reaching-past-its-list-rec.avi \
  "LIST$(little_endian $((4 + 8 + size - 100)) 4)rec "
packet "$media/$piped_avi" 2
avi_with_before_the_chunk damaged-list-shorter-than-its-type.avi "LIST$(little_endian 2 4)rec "
avi_with_before_the_chunk damaged-avix-part-shorter-than-its-type.avi \
  "RIFF$(little_endian 3 4)AVIX"
# The list `depth` lists out from the chunk holds its type, the 12 bytes of each list inside it
# and the chunk: 4 + 12 * (depth - 1) + 8 + size + size % 2 bytes.
lists=''
for ((depth = 17; depth >= 1; depth--)); do
  lists+="LIST$(little_endian $((12 * depth + size + size % 2)) 4)rec "
done
avi_with_before_the_chunk damaged-list-inside-16-others.avi "$lists"
# An MXF file written to a pipe holds three MPEG-2 pictures, and its header does not give where
# its footer is, at byte 8704, because the writer cannot seek back. FFmpeg gives the
# offset of an item's key, and its writer gives each length in 4 bytes: 0x83 and the number in
# 3 bytes. Cut in the middle of the data of the third item, and 7 bytes into its key.
piped mpeg2-written-to-a-pipe.mxf yuv420p 64x32 -c:v mpeg2video -q:v 2 -f mxf
piped_mxf="$media/mpeg2-written-to-a-pipe.mxf"
packet "$piped_mxf" 2
truncated "$piped_mxf" $((offset + 20 + size / 2)) damaged-cut-inside-a-packet.mxf
truncated "$piped_mxf" $((offset + 7)) damaged-cut-inside-a-key.mxf
# The fill item after the third picture, with 0x80 in place of its length, which FFmpeg reads as
# 0, and with 0x89, a length in 9 bytes, which FFmpeg does not read.
piped_fill=$((offset + 20 + size))
if [ "$(bytes_of "$piped_mxf" "$piped_fill" 17 | od -An -tx1 | tr -d ' \n')" != \
  060e2b34010101020301021001000000"83" ]; then
  log "the item after the third picture of $piped_mxf is not a fill item with a length in 4 bytes"
  exit 1
fi
for length in 80 89; do
  log "damaged-fill-item-with-the-length-byte-$length.mxf"
  cp "$piped_mxf" "$media/damaged-fill-item-with-the-length-byte-$length.mxf"
  written_over "damaged-fill-item-with-the-length-byte-$length.mxf" $((piped_fill + 16)) \
    "$(big_endian $((16#$length)) 1)"
done
# The 48 pictures with a stated footer, and the first fill item after the third picture given a
# length of 1,048,576, past the end of the file. FFmpeg passes over it and reads no more
# pictures, and the footer is still where the header says.
packet "$media/mpeg2-long.mxf" 2
fill_item=$(offsets_of "$media/mpeg2-long.mxf" '06 0e 2b 34 01 01 01 02 03 01 02 10 01 00 00 00' |
  awk -v after="$offset" '$1 > after && !found { print; found = 1 }')
if [ "$(bytes_of "$media/mpeg2-long.mxf" $((fill_item + 16)) 1 | od -An -tx1 | tr -d ' ')" != 83 ]; then
  log "the fill item after the third picture of mpeg2-long.mxf does not give its length in 4 bytes"
  exit 1
fi
log damaged-fill-item-reaching-past-the-end.mxf
cp "$media/mpeg2-long.mxf" "$media/damaged-fill-item-reaching-past-the-end.mxf"
written_over damaged-fill-item-reaching-past-the-end.mxf $((fill_item + 17)) "$(big_endian 1048576 3)"
# damaged-missing-frame.mp4 with a data partition A numbered 4 in front of frame 5, in the same
# sample: `42 E9` is nal_ref_idc 2, type 2, first macroblock 0, slice type 0, PPS 0 and the
# 4-bit frame number 4. FFmpeg does not decode data partitions and skips the unit with a
# warning, so frame 5 follows frame 3. A bare stream cannot hold it so: FFmpeg's parser makes
# the partition a packet of its own and logs an error for it. The sample and the box of the
# frame data grow by the six bytes of the unit and its length.
# Prints the number in bytes of a file, the most significant byte first. Arguments: file,
# offset, count.
big_endian_at() {
  od -An -tu1 -v -j"$2" -N"$3" "$1" | awk '{ for (i = 1; i <= NF; i++) n = n * 256 + $i } END { print n }'
}
# Writes a number over bytes of a file, the most significant byte first. Arguments: file,
# offset, count, number.
big_endian_written() {
  printf '%b' "$(big_endian "$4" "$3")" | dd of="$1" bs=1 seek="$2" conv=notrunc status=none
}
# Prints where the type of the last box of a type stands in an MP4 file, at or before an offset.
# Arguments: file, the type as hexadecimal pairs, offset.
box_at() {
  offsets_of "$1" "$2" | awk -v before="$3" '$1 <= before' | tail -n 1
}
original="$media/damaged-missing-frame.mp4"
end=$(stat -c %s "$original")
if [ "$(box_at "$original" "6d 64 61 74" "$end")" -gt "$(box_at "$original" "6d 6f 6f 76" "$end")" ] ||
  [ "$(big_endian_at "$original" $(($(box_at "$original" "73 74 63 6f" "$end") + 8)) 4)" != 1 ]; then
  log "damaged-missing-frame.mp4 does not hold its frames in one chunk before its index"
  exit 1
fi
with_partition="$media/damaged-missing-frame-after-a-data-partition.mp4"
log "${with_partition##*/}"
packet "$original" 4
{
  head -c "$offset" "$original"
  printf '\000\000\000\002\102\351'
  tail -c "+$((offset + 1))" "$original"
} >"$with_partition"
frame_data=$(box_at "$original" "6d 64 61 74" "$end")
big_endian_written "$with_partition" $((frame_data - 4)) 4 \
  $(($(big_endian_at "$original" $((frame_data - 4)) 4) + 6))
# The sizes follow the version, flags, a size for all and the count.
size_at=$(($(box_at "$with_partition" "73 74 73 7a" "$(stat -c %s "$with_partition")") + 16 + 4 * 4))
big_endian_written "$with_partition" "$size_at" 4 $(($(big_endian_at "$with_partition" "$size_at" 4) + 6))

# --- Macroblock syntax the standards forbid ------------------------------------------------
# Literal streams of 64 by 48 pixels at 25 fps, or 64 by 64 for the interlaced ones with dual
# prime: 4 macroblocks a row, one slice for each row, coded order I, P, B. Each damaged file
# holds one kind of forbidden macroblock syntax, and each mpeg1- or mpeg2- file is its control.
# README.md says what each file holds and which clause forbids it.
# Dual prime.
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\023\137\257\327\353\300\000\000\001\002\023\137\272\255\176\274\000\000\001\003\023\137\257\327\353\300\000\000\001\004\023\137\257\327\353\300\000\000\001\267' >"$media/damaged-dual-prime-in-a-b-picture-both.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\022\127\053\225\312\300\000\000\001\002\022\127\056\245\162\260\000\000\001\003\022\127\053\225\312\300\000\000\001\004\022\127\053\225\312\300\000\000\001\267' >"$media/damaged-dual-prime-in-a-b-picture-forward.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\022\256\256\256\254\000\000\001\002\022\256\272\253\253\000\000\001\003\022\256\256\256\254\000\000\001\004\022\256\256\256\254\000\000\001\267' >"$media/damaged-dual-prime-in-a-b-picture-backward.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\023\137\257\327\353\300\000\000\001\002\023\137\257\327\353\300\000\000\001\003\023\137\257\327\353\300\000\000\001\004\023\137\257\327\353\300\000\000\001\267' >"$media/mpeg2-frame-prediction-in-a-b-picture-both.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\022\127\053\225\312\300\000\000\001\002\022\127\053\225\312\300\000\000\001\003\022\127\053\225\312\300\000\000\001\004\022\127\053\225\312\300\000\000\001\267' >"$media/mpeg2-frame-prediction-in-a-b-picture-forward.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\077\327\051\176\137\244\105\037\364\075\057\215\322\042\217\364\272\136\136\221\024\175\364\272\224\210\200\000\000\001\002\022\077\264\245\361\272\104\121\376\227\113\313\322\042\217\276\227\122\221\024\177\045\113\352\024\210\200\000\000\001\003\022\076\312\136\136\221\024\175\364\272\224\210\243\371\052\137\120\244\105\037\342\324\277\106\122\042\000\000\001\004\022\077\016\227\122\221\024\177\045\113\352\024\210\243\374\132\227\350\312\104\121\377\055\122\375\221\110\210\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\022\256\256\256\254\000\000\001\002\022\256\256\256\254\000\000\001\003\022\256\256\256\254\000\000\001\004\022\256\256\256\254\000\000\001\267' >"$media/mpeg2-frame-prediction-in-a-b-picture-backward.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\156\156\156\154\000\000\001\002\022\156\172\233\233\000\000\001\003\022\156\156\156\154\000\000\001\004\022\156\156\156\154\000\000\001\267' >"$media/mpeg2-dual-prime-in-a-p-picture.m2v"
printf '%b' '\000\000\001\263\004\000\100\023\011\304\040\240\000\000\001\265\024\202\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\200\000\000\000\001\001\023\374\236\227\262\244\105\370\064\275\105\042\057\313\245\336\244\105\362\322\352\122\042\000\000\001\002\023\371\232\135\352\104\137\055\056\245\042\057\051\152\244\105\365\122\224\210\200\000\000\001\003\023\354\245\252\221\027\325\112\122\042\375\112\131\151\021\176\365\056\135\042\040\000\000\001\004\023\373\352\131\151\021\176\365\056\135\042\057\352\051\160\151\021\177\145\113\313\322\042\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\200\000\000\000\001\001\022\156\156\156\154\000\000\001\002\022\156\172\233\233\000\000\001\003\022\156\156\156\154\000\000\001\004\022\156\156\156\154\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\200\000\000\000\001\001\023\137\257\327\353\300\000\000\001\002\023\137\257\327\353\300\000\000\001\003\023\137\257\327\353\300\000\000\001\004\023\137\257\327\353\300\000\000\001\267' >"$media/mpeg2-dual-prime-in-a-p-picture-before-a-b-picture.m2v"
# Skipped macroblocks.
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\163\000\000\001\267' >"$media/damaged-picture-ends-in-skipped-macroblocks-p.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\101\200\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\171\200\000\000\001\267' >"$media/damaged-picture-ends-in-skipped-macroblocks-b.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\370\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\163\000\000\001\267' >"$media/damaged-picture-ends-in-skipped-macroblocks-p.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\370\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\370\210\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\171\200\000\000\001\267' >"$media/damaged-picture-ends-in-skipped-macroblocks-b.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\160\300\000\000\001\267' >"$media/damaged-skip-past-the-picture-end.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\370\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\160\300\000\000\001\267' >"$media/damaged-skip-past-the-picture-end.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\164\000\000\001\267' >"$media/damaged-skip-short-of-the-picture-end.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\163\070\000\000\001\002\022\171\347\234\000\000\001\003\022\171\347\234\000\000\001\267' >"$media/damaged-skip-over-a-row-end.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\236\160\000\000\001\002\022\171\347\234\000\000\001\003\022\171\347\234\000\000\001\267' >"$media/damaged-slice-over-a-row-end.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\101\200\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\022\071\112\122\042\127\200\000\000\001\267' >"$media/damaged-skip-after-an-intra-macroblock-in-a-b-picture.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\164\160\000\000\001\267' >"$media/mpeg2-skip-inside-a-row-p.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\101\200\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\172\274\000\000\001\267' >"$media/mpeg2-skip-inside-a-row-b.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\370\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\164\160\000\000\001\267' >"$media/mpeg1-skip-inside-a-row-p.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\370\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\370\210\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\172\274\000\000\001\267' >"$media/mpeg1-skip-inside-a-row-b.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\370\200\000\000\001\001\022\171\347\107\236\171\347\236\160\000\000\001\267' >"$media/mpeg1-skip-over-a-row-end.m1v"
# Macroblock stuffing.
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\160\037\074\363\200\000\000\001\267' >"$media/damaged-macroblock-stuffing-p.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\101\200\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\170\017\337\277\170\000\000\001\267' >"$media/damaged-macroblock-stuffing-b.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\171\347\234\000\000\001\267' >"$media/mpeg2-without-macroblock-stuffing-p.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\373\200\000\000\001\265\201\037\363\101\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\373\270\000\000\001\265\201\021\023\101\200\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\176\375\373\300\000\000\001\267' >"$media/mpeg2-without-macroblock-stuffing-b.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\127\377\370\200\000\000\001\001\022\171\347\234\000\000\001\002\022\171\347\234\000\000\001\003\022\160\037\074\363\200\000\000\001\267' >"$media/mpeg1-macroblock-stuffing-p.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\371\075\051\110\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\227\377\370\200\000\000\001\001\022\077\256\122\224\210\243\343\122\224\210\243\343\122\224\210\243\343\122\224\210\200\000\000\001\002\022\077\151\112\122\042\217\215\112\122\042\217\215\112\122\042\217\215\112\122\042\000\000\001\003\022\075\224\245\042\050\370\324\245\042\050\370\324\245\042\050\370\324\245\042\040\000\000\001\000\000\137\377\370\210\000\000\001\001\023\176\375\373\300\000\000\001\002\023\176\375\373\300\000\000\001\003\023\170\017\337\277\170\000\000\001\267' >"$media/mpeg1-macroblock-stuffing-b.m1v"
# Intra DC.
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\374\375\176\201\245\362\170\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/damaged-dc-below-zero.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\373\101\200\000\000\001\001\023\377\077\327\372\001\245\374\237\210\277\250\122\224\210\277\250\122\224\210\277\250\122\224\210\200\000\000\001\002\023\374\317\112\122\042\376\241\112\122\042\376\241\112\122\042\376\241\112\122\042\000\000\001\003\023\366\024\245\042\057\352\024\245\042\057\352\024\245\042\057\352\024\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\217\377\373\101\200\000\000\001\001\023\376\270\122\224\210\277\215\322\224\210\277\215\322\224\210\277\215\322\224\210\200\000\000\001\002\023\375\241\112\122\042\376\067\112\122\042\376\067\112\122\042\376\067\112\122\042\000\000\001\003\023\366\024\245\042\057\343\164\245\042\057\343\164\245\042\057\343\164\245\042\040\000\000\001\267' >"$media/damaged-dc-below-zero-at-10-bits.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\373\375\374\377\277\100\337\047\210\276\245\051\110\213\352\122\224\210\276\245\051\110\210\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/damaged-dc-size-9.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\373\375\374\377\277\100\337\047\210\276\245\051\110\213\352\122\224\210\276\245\051\110\210\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/damaged-dc-size-9.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\374\377\176\377\276\001\174\236\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\217\377\363\101\200\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/mpeg2-dc-edges.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\011\304\040\240\000\000\001\265\024\212\000\001\000\000\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\265\217\377\373\101\200\000\000\001\001\023\377\077\367\373\377\277\200\027\362\176\042\376\241\112\122\042\376\241\112\122\042\376\241\112\122\042\000\000\001\002\023\374\317\112\122\042\376\241\112\122\042\376\241\112\122\042\376\241\112\122\042\000\000\001\003\023\366\024\245\042\057\352\024\245\042\057\352\024\245\042\057\352\024\245\042\040\000\000\001\000\000\117\377\370\000\000\001\265\217\377\373\101\200\000\000\001\001\023\376\270\122\224\210\277\215\322\224\210\277\215\322\224\210\277\215\322\224\210\200\000\000\001\002\023\375\241\112\122\042\376\067\112\122\042\376\067\112\122\042\376\067\112\122\042\000\000\001\003\023\366\024\245\042\057\343\164\245\042\057\343\164\245\042\057\343\164\245\042\040\000\000\001\267' >"$media/mpeg2-dc-edges-at-10-bits.m2v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\374\377\176\377\276\001\174\236\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/mpeg1-dc-edges.m1v"
printf '%b' '\000\000\001\263\004\000\060\023\377\377\340\240\000\000\001\270\000\010\000\100\000\000\001\000\000\017\377\370\000\000\001\001\023\374\375\176\201\245\362\170\213\352\122\224\210\276\245\051\110\213\352\122\224\210\200\000\000\001\002\023\363\064\245\042\057\251\112\122\042\372\224\245\042\057\251\112\122\042\000\000\001\003\023\331\112\122\042\372\224\245\042\057\251\112\122\042\372\224\245\042\040\000\000\001\000\000\117\377\370\000\000\001\001\023\372\345\051\110\213\343\122\224\210\276\065\051\110\213\343\122\224\210\200\000\000\001\002\023\366\224\245\042\057\215\112\122\042\370\324\245\042\057\215\112\122\042\000\000\001\003\023\331\112\122\042\370\324\245\042\057\215\112\122\042\370\324\245\042\040\000\000\001\267' >"$media/mpeg1-dc-below-zero.m1v"

# --- MPEG-2 frames coded as two field pictures -------------------------------------------------
# FFmpeg's MPEG-2 encoder writes frame pictures only, so examples/fixture_sources.rs writes
# these streams bit by bit. tests/support/field_pictures.rs lists them, says what is wrong with
# each one that must be refused, and knows every sample of the sound ones. names.txt lists the
# streams of this run: the directory may hold files of an earlier one.
while read -r name; do
  log "$name.m2v"
  cp "$sources/field-pictures/$name.m2v" "$media/"
done <"$sources/field-pictures/names.txt"
# Two sequences joined with the sequence end code of the first between them. The first frame
# of the second is two I field pictures in the one file and an I field picture with a P field
# picture in the other.
log mpeg2-field-pictures-of-two-sequences.m2v
cat "$media/mpeg2-field-pictures-with-i-fields.m2v" \
  "$media/mpeg2-field-pictures-with-i-fields.m2v" \
  >"$media/mpeg2-field-pictures-of-two-sequences.m2v"
log unproven-p-field-picture-after-a-sequence-end-code.m2v
cat "$media/mpeg2-field-pictures-top-first.m2v" "$media/mpeg2-field-pictures-top-first.m2v" \
  >"$media/unproven-p-field-picture-after-a-sequence-end-code.m2v"
# The same packets in a program stream and in a transport stream. An elementary stream states
# no time for its I and P pictures, and FFmpeg works them out for the two containers.
field_pictures=(-map_metadata -1 -fflags +bitexact)
log mpeg2-field-pictures-top-first.mpg
ff -fflags +genpts -i "$media/mpeg2-field-pictures-top-first.m2v" -c copy "${field_pictures[@]}" \
  -f vob "$media/mpeg2-field-pictures-top-first.mpg"
log mpeg2-field-pictures-bottom-first.ts
ff -fflags +genpts -i "$media/mpeg2-field-pictures-bottom-first.m2v" -c copy \
  "${field_pictures[@]}" -f mpegts "$media/mpeg2-field-pictures-bottom-first.ts"
# The same packets in MXF and in MOV, whose containers time each frame. The field model admits
# MPEG-2 field pictures there as it does in a transport stream (ADR 0414).
for container in mxf mov; do
  log "mpeg2-field-pictures-top-first.$container"
  ff -fflags +genpts -i "$media/mpeg2-field-pictures-top-first.m2v" -c copy \
    "${field_pictures[@]}" "$media/mpeg2-field-pictures-top-first.$container"
done
# One-field flash fixtures coded as pairs of field pictures in both field orders, matching the
# 40%-area top-field white patch of mpeg2-field-patch-{tff,bff}.ts.
for order in tff bff; do
  log "mpeg2-field-pictures-field-patch-$order.ts"
  ff -fflags +genpts -i "$media/mpeg2-field-pictures-field-patch-$order.m2v" -c copy \
    "${field_pictures[@]}" -f mpegts "$media/mpeg2-field-pictures-field-patch-$order.ts"
done

# --- Turns that a stream states in its pictures --------------------------------------------------
# docs/adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md has
# the rule these files test. H.264 and HEVC can state the turn and mirror of the picture in a
# display orientation message, an SEI message of payload type 47, instead of the container.
# FFmpeg's h264_metadata filter puts one before each key frame, here only the first of three.
# The message turns the picture anticlockwise and mirrors it before the turn. Each file below turns or
# mirrors the test picture as the display matrix of one display-rotation file does.
for orientation in "90" "180" "270" "0 horizontal hflip" "90 horizontal hflip" \
  "0 vertical vflip" "90 vertical vflip"; do
  read -r rotation flip mirror <<<"$orientation"
  turned="display-orientation-$rotation${mirror:+-$mirror}"
  log "$turned.mp4"
  ff -i "$scratch/to-turn.mp4" -c copy -map_metadata -1 -fflags +bitexact \
    -bsf:v "h264_metadata=display_orientation=insert:rotate=$rotation${flip:+:flip=$flip}" \
    "$media/$turned.mp4"
done
# The message and the container's display matrix together: a turn by 90 degrees in both, and a
# turn by 90 degrees in the message against one by 270 in the container.
log display-orientation-as-the-container.mp4
ff -display_rotation 90 -i "$media/display-orientation-90.mp4" -c copy -map_metadata -1 \
  -fflags +bitexact "$media/display-orientation-as-the-container.mp4"
log unproven-display-orientation-against-the-container.mp4
ff -display_rotation 270 -i "$media/display-orientation-90.mp4" -c copy -map_metadata -1 \
  -fflags +bitexact "$media/unproven-display-orientation-against-the-container.mp4"
# Two parts of three frames joined, each starting with a key frame: a turn by 90 degrees, then
# one by 270; no message, then a turn by 90 degrees; and a turn by 90 degrees, then no message,
# which ends the turn in H.264 but not in the ffmpeg program.
joined "$media/display-orientation-90.mp4" "$media/display-orientation-270.mp4" \
  "$media/unproven-display-orientation-changes.mp4"
joined "$scratch/to-turn.mp4" "$media/display-orientation-90.mp4" \
  "$media/unproven-display-orientation-after-none.mp4"
joined "$media/display-orientation-90.mp4" "$scratch/to-turn.mp4" \
  "$media/unproven-no-display-orientation-after-one.mp4"
# No filter writes the message into HEVC, so it goes in by hand before the first picture of
# hevc-bare.hevc: a prefix SEI unit (type 39) with one message of payload type 47 and 3 bytes.
# Its bits say: not cancelled, no mirror either way, a turn of 16384/65536 of a full turn
# anticlockwise, which is 90 degrees, and that the turn persists, then the payload's own stop
# bit and the stop bit of the unit.
hex=$(hex_of "$media/hevc-bare.hevc")
before=${hex%%00000128*}
if [ "$before" = "$hex" ] || [ $((${#before} % 2)) -ne 0 ]; then
  log "hevc-bare.hevc has no first picture where the message goes"
  exit 1
fi
log display-orientation-90.hevc
{
  head -c "$((${#before} / 2))" "$media/hevc-bare.hevc"
  bytes_of_hex_pairs "00 00 01 4e 01 2f 03 08 00 18 80"
  tail -c "+$((${#before} / 2 + 1))" "$media/hevc-bare.hevc"
} >"$media/display-orientation-90.hevc"
# --- A JPEG 2000 track with two sample descriptions -----------------------------------------------
# The second one names Y'CbCr where the first names R'G'B'. FFmpeg hands over the first when it opens
# the file. The boxes around the descriptions grow by the added one, and the pictures stand before
# them, so their places stay. No sample uses the second one.
log jpeg2000-rgb-8-flash-with-two-descriptions.mj2
one="$media/jpeg2000-rgb-8-flash-gstreamer.mj2"
two="$media/jpeg2000-rgb-8-flash-with-two-descriptions.mj2"
descriptions=$(box_at "$one" "73 74 73 64" "$(stat -c %s "$one")")
end=$((descriptions - 4 + $(big_endian_at "$one" $((descriptions - 4)) 4)))
# The first description follows the type of the box, its version and flags, and the count.
first_description=$((descriptions + 12))
{
  head -c "$end" "$one"
  tail -c "+$((first_description + 1))" "$one" | head -c $((end - first_description))
  tail -c "+$((end + 1))" "$one"
} >"$two"
# The number of the colour space is the last field of the description's `colr` box.
colour=$(box_at "$two" "63 6f 6c 72" $((end + end - first_description)))
big_endian_written "$two" $((colour + 7)) 4 18
big_endian_written "$two" $((descriptions + 8)) 4 2
for box in "6d 6f 6f 76" "74 72 61 6b" "6d 64 69 61" "6d 69 6e 66" "73 74 62 6c" "73 74 73 64"; do
  size_at=$(($(box_at "$two" "$box" "$descriptions") - 4))
  big_endian_written "$two" "$size_at" 4 $(($(big_endian_at "$two" "$size_at" 4) + end - first_description))
done

# --- ICC profiles in the pictures of a video -------------------------------------------------------
# docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md has the rule these files
# test. They hold three pictures of the test picture and no colour tag. Each profile stands in a PNG
# chunk, in one stored zlib block between 13 bytes of headers and a checksum of 4 bytes.
for name in sRGB-v4 DisplayP3-v4 scRGB-v2; do
  tail -c +14 "/icc/$name.iccp" | head -c -4 >"$scratch/$name.icc"
done
encode "$scratch/plain-%d.jpg" yuv420p 64x32 3 -vf format=yuvj420p -c:v mjpeg -q:v 4 -f image2
encode "$scratch/plain-%d.jls" yuv420p 64x32 3 -pix_fmt rgb24 -c:v jpegls -f image2
encode "$scratch/plain-%d.tiff" yuv420p 64x32 3 -pix_fmt rgb24 -c:v tiff -f image2
encode "$scratch/plain-%d.jp2" yuv420p 64x32 3 -c:v jpeg2000 -format jp2 -pred 1 -f image2
# Prints a JPEG segment with a part of a profile. Arguments: the file with the part, the number of the
# part and the number of parts.
icc_segment() {
  printf '\377\342%b' "$(big_endian "$(($(stat -c %s "$1") + 16))" 2)"
  printf 'ICC_PROFILE\0%b%b' "$(big_endian "$2" 1)" "$(big_endian "$3" 1)"
  cat "$1"
}
# Copies picture $1 with the bytes of file $2 behind the start of the JPEG or JPEG-LS file. $3 is the copy.
jpeg_with() {
  local original="$scratch/plain-$1.${3##*.}"
  { head -c 2 "$original"; cat "$2"; tail -c +3 "$original"; } >"$3"
}
# Copies picture $1 with profile $2 in its colour specification box of 15 bytes, in place of the number of
# a colour space. $3 is the copy.
jp2_with() {
  local original="$scratch/plain-$1.jp2" profile="$scratch/$2.icc" header at size
  header=$(offset_of "$original" 6a703268)
  at=$(($(offset_of "$original" 636f6c72) - 4))
  size=$(($(stat -c %s "$profile") + 11))
  {
    head -c "$at" "$original"
    printf '%bcolr\002\0\0' "$(big_endian "$size" 4)"
    cat "$profile"
    tail -c "+$((at + 16))" "$original"
  } >"$3"
  big_endian_written "$3" "$((header - 4))" 4 \
    "$(($(big_endian_at "$original" "$((header - 4))" 4) + size - 15))"
}
# Copies picture $1 with profile $2 behind it, and behind that the list of its tags with one more: tag
# 34675 of 7, bytes without a type. $3 is the copy.
tiff_with() {
  local original="$scratch/plain-$1.tiff" profile="$scratch/$2.icc" tags count end size
  # od reads numbers in the order of this machine, which is the one the file has.
  tags=$(($(od -An -tu4 -j4 -N4 "$original")))
  count=$(($(od -An -tu2 -j"$tags" -N2 "$original")))
  end=$(stat -c %s "$original")
  size=$(stat -c %s "$profile")
  {
    head -c 4 "$original"
    printf '%b' "$(little_endian $((end + size)) 4)"
    tail -c +9 "$original"
    cat "$profile"
    printf '%b' "$(little_endian $((count + 1)) 2)"
    tail -c "+$((tags + 3))" "$original" | head -c "$((count * 12))"
    printf '\163\207\007\0%b%b\0\0\0\0' "$(little_endian "$size" 4)" "$(little_endian "$end" 4)"
  } >"$3"
}
# Puts the three pictures into a video. Arguments: the end of their names, the codec and the video.
video_of_pictures() {
  log "$3"
  ff -framerate 25 -f image2 -c:v "$2" -i "$scratch/$1" -c copy -map_metadata -1 \
    -fflags +bitexact "$media/$3"
}
# In each kind of file: the profile of each of the three pictures.
while read -r name first second third; do
  number=0
  for profile in "$first" "$second" "$third"; do
    number=$((number + 1))
    icc_segment "$scratch/$profile.icc" 1 1 >"$scratch/profile-segments"
    if [ "$name" = display-p3 ]; then
      # Two parts, the second one first.
      head -c 200 "$scratch/$profile.icc" >"$scratch/part-1"
      tail -c +201 "$scratch/$profile.icc" >"$scratch/part-2"
      { icc_segment "$scratch/part-2" 2 2; icc_segment "$scratch/part-1" 1 2; } >"$scratch/profile-segments"
    fi
    jpeg_with "$number" "$scratch/profile-segments" "$scratch/$name-$number.jpg"
    tiff_with "$number" "$profile" "$scratch/$name-$number.tiff"
    jp2_with "$number" "$profile" "$scratch/$name-$number.jp2"
  done
  video_of_pictures "$name-%d.jpg" mjpeg "mjpeg-icc-$name.avi"
  video_of_pictures "$name-%d.tiff" tiff "tiff-icc-$name.mov"
  video_of_pictures "$name-%d.jp2" jpeg2000 "jpeg2000-icc-$name.mov"
done <<'PROFILES'
display-p3 DisplayP3-v4 DisplayP3-v4 DisplayP3-v4
linear scRGB-v2 scRGB-v2 scRGB-v2
changes sRGB-v4 sRGB-v4 DisplayP3-v4
PROFILES
# Three WebP files after each other, each with a header that announces a profile (`VP8X`), the profile and
# the chunk with the picture.
encode "$scratch/plain-%d.webp" yuv420p 64x32 3 -pix_fmt bgra -c:v libwebp -lossless 1 -f image2
webp_chunk() {
  printf '%s%b' "$1" "$(little_endian "$(stat -c %s "$2")" 4)"
  cat "$2"
  # A chunk of an odd length ends in a byte of filling.
  head -c "$(($(stat -c %s "$2") % 2))" /dev/zero
}
printf '\040\0\0\0\077\0\0\037\0\0' >"$scratch/VP8X"
log webp-icc-linear.webp
for number in 1 2 3; do
  {
    printf 'WEBP'
    webp_chunk VP8X "$scratch/VP8X"
    webp_chunk ICCP "$scratch/scRGB-v2.icc"
    tail -c +13 "$scratch/plain-$number.webp"
  } >"$scratch/riff"
  printf 'RIFF%b' "$(little_endian "$(stat -c %s "$scratch/riff")" 4)"
  cat "$scratch/riff"
done >"$media/webp-icc-linear.webp"
# The first of two parts alone, and a profile in the first picture alone.
icc_segment "$scratch/part-1" 1 2 >"$scratch/profile-segments"
for number in 1 2 3; do
  jpeg_with "$number" "$scratch/profile-segments" "$scratch/part-missing-$number.jpg"
  jpeg_with "$number" "$scratch/profile-segments" "$scratch/part-missing-$number.jls"
  cp "$scratch/plain-$number.jpg" "$scratch/first-alone-$number.jpg"
done
cp "$scratch/display-p3-1.jpg" "$scratch/first-alone-1.jpg"
video_of_pictures part-missing-%d.jpg mjpeg mjpeg-icc-part-missing.avi
video_of_pictures part-missing-%d.jls jpegls jpegls-icc-part-missing.avi
video_of_pictures first-alone-%d.jpg mjpeg mjpeg-icc-in-the-first-picture-alone.avi
# The profile in the `jp2h` box of the sample entry, as a Motion JPEG 2000 file has it.
video_of_pictures plain-%d.jp2 jpeg2000 jpeg2000-without-a-profile.mov
jp2_with 1 DisplayP3-v4 "$scratch/with-a-header.jp2"
at=$(($(offset_of "$scratch/with-a-header.jp2" 6a703268) - 4))
size=$(big_endian_at "$scratch/with-a-header.jp2" "$at" 4)
with_a_box_in_the_sample_entry "$media/jpeg2000-without-a-profile.mov" \
  "$(od -An -v -tx1 -j"$at" -N"$size" "$scratch/with-a-header.jp2" | xargs)" \
  jpeg2000-icc-in-the-sample-entry.mov
# FFmpeg copies that box to the header of the stream.
for container in mkv mov; do
  ff -i "$media/jpeg2000-icc-in-the-sample-entry.mov" -c copy -map_metadata -1 -fflags +bitexact \
    "$media/jpeg2000-icc-in-the-stream-header.$container"
done
# Copies a video with profile $2 in the `colr` box of its sample entry. $1 is the video and $3 the copy.
with_a_profile_in_the_track() {
  {
    printf '%bcolrprof' "$(big_endian "$(($(stat -c %s "$scratch/$2.icc") + 12))" 4)"
    cat "$scratch/$2.icc"
  } >"$scratch/colr"
  with_a_box_in_the_sample_entry "$1" "$(od -An -v -tx1 "$scratch/colr" | xargs)" "$3"
}
with_a_profile_in_the_track "$media/jpeg2000-icc-display-p3.mov" sRGB-v4 jpeg2000-icc-beside-another-in-the-track.mov
with_a_profile_in_the_track "$media/jpeg2000-icc-in-the-stream-header.mov" sRGB-v4 \
  jpeg2000-icc-in-the-stream-header-beside-another-in-the-track.mov
# FFmpeg takes the content of a `glbl` box for the header of the stream. With a whole sample entry in that box, a
# copy in Matroska has the header that mkvmerge gives a track it has no name for (`V_QUICKTIME`).
# Writes the MOV file $1 to $3 with the sample entry of the MOV file $2 in the header of its stream, and copies it
# to Matroska.
with_a_sample_entry_in_the_header() {
  local at size
  # The entry comes behind the version, the flags and the count of the box `stsd`.
  at=$(($(offset_of "$2" 73747364) + 12))
  size=$(big_endian_at "$2" "$at" 4)
  {
    printf '%bglbl' "$(big_endian $((size + 8)) 4)"
    tail -c "+$((at + 1))" "$2" | head -c "$size"
  } >"$scratch/glbl"
  with_a_box_in_the_sample_entry "$1" "$(od -An -v -tx1 "$scratch/glbl" | xargs)" "$3.mov"
  ff -i "$media/$3.mov" -c copy -map_metadata -1 -fflags +bitexact "$media/$3.mkv"
}
ff -f lavfi -i "color=gray:s=16x8:r=25" -frames:v 3 -an -map_metadata -1 -fflags +bitexact -flags:v +bitexact \
  -pix_fmt rgb24 -c:v qtrle "$scratch/animation.mov"
while read -r name profile; do
  with_a_profile_in_the_track "$scratch/animation.mov" "$profile" "$name.mov"
  mv "$media/$name.mov" "$scratch/$name.mov"
  with_a_sample_entry_in_the_header "$scratch/animation.mov" "$scratch/$name.mov" "$name"
done <<'ANIMATIONS'
qtrle-icc-display-p3 DisplayP3-v4
qtrle-icc-linear scRGB-v2
ANIMATIONS
with_a_profile_in_the_track "$media/qtrle-icc-display-p3.mov" sRGB-v4 qtrle-icc-beside-another-in-the-track.mov
# The colour tags of BT.709 beside a profile of Display P3.
name=qtrle-icc-beside-other-tags
with_a_box_in_the_sample_entry "$scratch/qtrle-icc-display-p3.mov" \
  "00 00 00 12 63 6f 6c 72 6e 63 6c 63 00 01 00 01 00 01" "$name.mov"
mv "$media/$name.mov" "$scratch/$name.mov"
with_a_sample_entry_in_the_header "$scratch/animation.mov" "$scratch/$name.mov" "$name"
# The colour tags of Display P3 beside the `jp2h` box with the profile.
name="jpeg2000-icc-in-a-sample-entry-in-the-stream-header"
with_a_box_in_the_sample_entry "$media/jpeg2000-icc-in-the-sample-entry.mov" \
  "00 00 00 12 63 6f 6c 72 6e 63 6c 63 00 0c 00 0d 00 00" "$name.mov"
mv "$media/$name.mov" "$scratch/$name.mov"
with_a_sample_entry_in_the_header "$media/jpeg2000-without-a-profile.mov" "$scratch/$name.mov" "$name"
# MP4 has the header of such a stream in the box `esds`. FFmpeg reads it there and no longer writes it, so this adds
# a second `esds` box with the object type of JPEG 2000 (0x6E) and that entry.
# Writes the start of the descriptor with the tag $1 and $2 bytes.
descriptor() {
  printf '%b' "$(big_endian "$1" 1)$(big_endian $((128 + $2 / 128)) 1)$(big_endian $(($2 % 128)) 1)"
}
size=$(($(stat -c %s "$scratch/glbl") - 8))
{
  printf '%besds%b' "$(big_endian $((37 + size)) 4)" "$(big_endian 0 4)"
  descriptor 3 $((22 + size))
  printf '%b' "$(big_endian 0 3)"
  descriptor 4 $((16 + size))
  printf '%b' "$(big_endian $((0x6E11)) 2)$(big_endian 0 3)$(big_endian 0 4)$(big_endian 0 4)"
  descriptor 5 "$size"
  tail -c +9 "$scratch/glbl"
} >"$scratch/esds"
ff -i "$media/jpeg2000-without-a-profile.mov" -c copy -map_metadata -1 -fflags +bitexact "$scratch/$name.mp4"
with_a_box_in_the_sample_entry "$scratch/$name.mp4" "$(od -An -v -tx1 "$scratch/esds" | xargs)" "$name.mp4"
# The colour tags of BT.709 in such an entry beside pictures that hold a profile of Display P3.
name=mjpeg-icc-beside-tags-in-the-stream-header
ff -framerate 25 -f image2 -c:v mjpeg -i "$scratch/display-p3-%d.jpg" -c copy -map_metadata -1 \
  -fflags +bitexact "$scratch/display-p3.mov"
with_a_box_in_the_sample_entry "$scratch/display-p3.mov" \
  "00 00 00 12 63 6f 6c 72 6e 63 6c 63 00 01 00 01 00 01" "$name.mov"
mv "$media/$name.mov" "$scratch/$name.mov"
with_a_sample_entry_in_the_header "$scratch/display-p3.mov" "$scratch/$name.mov" "$name"
# H.264 without colour tags from 480 to 720 lines, where the height decides the matrix and the profile the rest.
ff -r 10 -i "$media/h264-untagged-picture-grows-to-hd.h264" -c copy -map_metadata -1 -fflags +bitexact \
  "$scratch/grows-to-hd.mov"
with_a_profile_in_the_track "$scratch/grows-to-hd.mov" DisplayP3-v4 h264-icc-display-p3-grows-to-hd.mov
# FFmpeg gives such a picture the profile of the track.
ff -framerate 25 -f image2 -c:v mjpeg -i "$scratch/part-missing-%d.jpg" -c copy -map_metadata -1 \
  -fflags +bitexact "$scratch/part-missing.mov"
with_a_profile_in_the_track "$scratch/part-missing.mov" sRGB-v4 mjpeg-icc-part-missing-beside-one-in-the-track.mov
# Two fields in each packet, of which the first holds a profile. The container states the height of both,
# which tells FFmpeg to weave them.
for number in 1 2 3; do
  cat "$scratch/display-p3-$number.jpg" "$scratch/plain-$number.jpg" >"$scratch/fields-$number.jpg"
done
name=mjpeg-icc-in-one-field-alone.avi
video_of_pictures fields-%d.jpg mjpeg "$name"
little_endian_height() {
  printf '%b' "$(little_endian 64 4)" | dd of="$media/$name" bs=1 seek="$1" conv=notrunc status=none
}
# The height in the main header (`avih`) and in the format of the stream (`strf`).
little_endian_height "$(($(offset_of "$media/$name" 61766968) + 44))"
little_endian_height "$(($(offset_of "$media/$name" 73747266) + 16))"

# Motion JPEG that codes each field of a frame as a picture of its own. The field coded first is lit in a
# patch of 40 % of the picture, and the other is dark. The container states the height of both, which tells
# FFmpeg to weave them.
jpeg=(-frames:v 1 -an -map_metadata -1 -fflags +bitexact -flags:v +bitexact -huffman default -q:v 2 -c:v mjpeg)
ff -f lavfi -i "color=black:s=100x32,format=gray,geq=lum='255*between(X,30,69)',format=yuvj422p" \
  "${jpeg[@]}" "$scratch/lit.jpg"
ff -f lavfi -i "color=black:s=100x32,format=yuvj422p" "${jpeg[@]}" "$scratch/dark.jpg"
# Copies standard input with the bytes $1 replaced by $2, both in hexadecimal as `od` writes them. The `sed` of
# Alpine finds no zero byte in a pattern, so it gets the digits.
with_bytes() {
  od -An -v -tx1 | tr -d '\n' | sed "s/$1/$2/g" | xxd -r -p
}
# Copies JPEG picture $1 to $2 as Motion JPEG format B has it: a header with offsets, and coded data without
# the zero byte that JPEG puts after 0xff. The offsets are those of the next field, or 0 where $3 is 0, and
# of the segments without their markers. The markers stay between them, where no reader looks.
format_b() {
  local header=40 scan data size marker
  scan=$(($(offset_of "$1" ffda) + 2))
  data=$((scan + 12))
  tail -c "+$((data + 1))" "$1" | head -c -2 | with_bytes ' ff 00' ' ff' >"$scratch/coded"
  size=$((header + data + $(stat -c %s "$scratch/coded")))
  {
    printf '%bmjpg' "$(big_endian 0 4)"
    printf '%b' "$(big_endian "$size" 4)$(big_endian "$size" 4)$(big_endian "$((size * $3))" 4)"
    for marker in ffdb ffc4 ffc0; do
      printf '%b' "$(big_endian "$((header + $(offset_of "$1" "$marker") + 2))" 4)"
    done
    printf '%b' "$(big_endian "$((header + scan))" 4)$(big_endian "$((header + data))" 4)"
    head -c "$data" "$1"
    cat "$scratch/coded"
  } >"$2"
}
format_b "$scratch/lit.jpg" "$scratch/lit-b" 1
format_b "$scratch/dark.jpg" "$scratch/dark-b" 0
# One picture with both fields, as Avid's codec tag `AVRn` has it: a restart marker stands between them.
{
  head -c -2 "$scratch/lit.jpg"
  printf '\377\321'
  tail -c "+$(($(offset_of "$scratch/dark.jpg" ffda) + 15))" "$scratch/dark.jpg"
} >"$scratch/both.jpg"
for number in $(seq 25); do
  cat "$scratch/lit.jpg" "$scratch/dark.jpg" >"$scratch/pair-$number.jpg"
  cat "$scratch/lit-b" "$scratch/dark-b" >"$scratch/pair-b-$number.jpg"
  cp "$scratch/both.jpg" "$scratch/both-$number.jpg"
done
# Copies the pictures $1 of codec $2, at $3 a second and of size $4, to $5. The rest are options of the input.
video_of_fields() {
  local pictures=$1 codec=$2 rate=$3 size=$4 name=$5
  shift 5
  log "$name"
  ff -f image2 -c:v "$codec" -framerate "$rate" -video_size "$size" "$@" -i "$scratch/$pictures" -c copy \
    -map_metadata -1 -fflags +bitexact "$media/$name"
}
# FFmpeg weaves the first picture into the bottom rows where an AVI file with the tag `MJPG` states no order.
video_of_fields pair-%d.jpg mjpeg 25 100x64 mjpeg-field-patch-bff.avi
video_of_fields pair-%d.jpg mjpeg 25 100x64 mjpeg-field-patch-tff.mov -field_order tt
video_of_fields pair-b-%d.jpg mjpegb 25 100x64 mjpeg-b-field-patch-tff.mov -field_order tt
video_of_fields both-%d.jpg mjpeg 25 100x64 mjpeg-avid-field-patch-tff.mov -tag:v AVRn
# A red field and a blue one with 4:2:0 chroma.
for colour in red blue; do
  ff -f lavfi -i "color=$colour:s=32x16,format=yuvj420p" "${jpeg[@]}" "$scratch/$colour.jpg"
done
# Copies the two pictures to $1-1.jpg and $1-2.jpg, each time in one packet and with comment $2 in both.
pairs_with_a_comment() {
  local colour
  for colour in red blue; do
    head -c 2 "$scratch/$colour.jpg"
    [ -z "$2" ] || printf '\377\376%b%b' "$(big_endian "$(($(printf '%b' "$2" | wc -c) + 2))" 2)" "$2"
    tail -c +3 "$scratch/$colour.jpg"
  done >"$scratch/$1-1.jpg"
  cp "$scratch/$1-1.jpg" "$scratch/$1-2.jpg"
}
pairs_with_a_comment colours ''
video_of_fields colours-%d.jpg mjpeg 25 32x32 mjpeg-field-colours-tff.mov
video_of_fields colours-%d.jpg mjpeg 25 32x32 mjpeg-field-colours-bff.avi
# Avid's comment for PAL, which makes FFmpeg weave the first picture into the top rows.
pairs_with_a_comment avid 'AVID\0\0\0\0\0\0\0\0\002'
video_of_fields avid-%d.jpg mjpeg 25 32x32 mjpeg-field-colours-avid-tff.avi
# A comment that makes FFmpeg turn the frame upside down.
pairs_with_a_comment upside-down 'Metasoft MJPEG Codec'
video_of_fields upside-down-%d.jpg mjpeg 25 32x32 mjpeg-field-colours-upside-down.avi
# The container states the height of one picture, and FFmpeg shows the first one alone.
video_of_fields colours-%d.jpg mjpeg 25 32x16 mjpeg-second-picture-not-shown.avi
# Format B with one field in a packet.
format_b "$scratch/red.jpg" "$scratch/alone-1.jpg" 0
format_b "$scratch/blue.jpg" "$scratch/alone-2.jpg" 0
video_of_fields alone-%d.jpg mjpegb 50 32x32 mjpeg-b-one-field-in-a-packet.mov

# Uncompressed Avid video, which stores the two fields of a frame one after the other and four bytes between
# them.
# Prints the samples of $1 pairs of pixels in UYVY: Cb is $2, Cr is $3 and Y is $4.
uyvy() {
  local pair
  pair=$(little_endian $(($2 | $4 << 8 | $3 << 16 | $4 << 24)) 4)
  printf "${pair//\\0/\\}%.0s" $(seq "$1")
}
# Prints 8 rows of 40 pixels that are black, with a white patch of 40 % of the picture where $1 is `lit`.
patch_field() {
  local luma=16
  [ "$1" != lit ] || luma=235
  for _ in $(seq 8); do
    uyvy 6 128 128 16
    uyvy 8 128 128 "$luma"
    uyvy 6 128 128 16
  done
}
{
  patch_field lit
  head -c 4 /dev/zero
  patch_field dark
} >"$scratch/avrn-patch"
# AVUI has 8 rows above each field, 5 in 525-line pictures, which FFmpeg leaves out.
{
  head -c 640 /dev/zero
  patch_field lit
  head -c 644 /dev/zero
  patch_field dark
  head -c 4 /dev/zero
} >"$scratch/avui-patch"
# A red field and a blue one of 16 pixels a row.
{
  uyvy 64 90 240 81
  head -c 4 /dev/zero
  uyvy 64 240 110 41
} >"$scratch/avrn-colours"
{
  head -c 160 /dev/zero
  uyvy $((8 * 243)) 90 240 81
  head -c 164 /dev/zero
  uyvy $((8 * 243)) 240 110 41
  head -c 4 /dev/zero
} >"$scratch/avui-colours"
for number in $(seq 25); do
  for pictures in avrn-patch avui-patch; do
    cp "$scratch/$pictures" "$scratch/$pictures-$number.raw"
  done
done
for number in 1 2; do
  for pictures in avrn-colours avui-colours; do
    cp "$scratch/$pictures" "$scratch/$pictures-$number.raw"
  done
done
# Writes the configuration of an `AVRn` stream behind the format in AVI file $1. It says that the pictures hold
# two fields, and $2 says which one is stored first. FFmpeg writes a chunk `JUNK` of 4,120 bytes there, which
# gets shorter.
avrn_configuration() {
  local format
  format=$(($(offset_of "$media/$1" 73747266) + 4))
  written_over "$1" "$format" "$(little_endian 104 4)$(little_endian 104 4)"
  written_over "$1" $((format + 44)) "$(little_endian 44 4)$(little_endian 24 4)$(little_endian 0 20)1:1($(
    little_endian 0 20
  )$(little_endian "$2" 4)$(little_endian 0 8)JUNK$(little_endian $((4120 - 64)) 4)"
}
video_of_fields avrn-patch-%d.raw avrn 25 40x16 avrn-field-patch-bff.avi
avrn_configuration avrn-field-patch-bff.avi 1
video_of_fields avrn-colours-%d.raw avrn 25 16x16 avrn-field-colours-bff.avi
avrn_configuration avrn-field-colours-bff.avi 1
video_of_fields avrn-colours-%d.raw avrn 25 16x16 avrn-field-colours-tff.avi
avrn_configuration avrn-field-colours-tff.avi 2
# Writes the boxes $2 into the sample entry of `AVUI` file $1 in place of what FFmpeg writes there. That is four
# bytes of 0 before the box `fiel` with the field order, and its reader stops at them.
avui_boxes() {
  written_over "$1" $(($(offset_of "$media/$1" 41565549) + 82)) "$2\0\0\0\0"
}
video_of_fields avui-patch-%d.raw avui 25 40x16 avui-field-patch-tff.mov -field_order tt
avui_boxes avui-field-patch-tff.mov '\0\0\0\012fiel\002\001'
video_of_fields avui-patch-%d.raw avui 25 40x16 avui-field-patch-tff.avi -tag:v AVUI
video_of_fields avui-colours-%d.raw avui 25 16x486 avui-field-colours-bff.mov -field_order bb
# A box of 24 bytes, for whose place the generator writes the atom `APRG` with 1. It says that the pictures are
# whole, and `fiel` says the same.
with_a_box_in_the_sample_entry "$media/avui-field-colours-bff.mov" \
  "00 00 00 18 66 72 65 65 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00" avui-of-whole-pictures.mov
avui_boxes avui-of-whole-pictures.mov \
  '\0\0\0\012fiel\001\0\0\0\0\030APRGAPRG0001\0\0\0\001\0\0\0\0'
avui_boxes avui-field-colours-bff.mov '\0\0\0\012fiel\002\006'

# Video whose pictures say that they hold two fields, in codecs whose decoders do not mark the frame.
# Prints escapes for printf's %b of the bytes that the bits $1 fill, with bits of 0 at the end.
bytes_of_bits() {
  local bits=$1 escapes='' at
  for ((at = 0; at < ${#1}; at += 8)); do
    bits="${1:at:8}0000000"
    escapes+=$(printf '\\0%03o' $((2#${bits:0:8})))
  done
  printf '%s' "$escapes"
}
# Prints a number as escapes for printf's %b, the most significant of its $2 bytes first.
big_endian() {
  local escapes='' byte
  for ((byte = $2 - 1; byte >= 0; byte--)); do
    escapes+=$(printf '\\0%03o' $(($1 >> 8 * byte & 255)))
  done
  printf '%s' "$escapes"
}
# Prints $2 copies of $1.
copies() {
  local printed='' number
  for ((number = 0; number < $2; number++)); do printed+=$1; done
  printf '%s' "$printed"
}

# FFmpeg's SpeedHQ encoder writes whole pictures. Behind the byte of the quality and the 3 bytes with the place
# of the second field stand the four parts of the picture. A picture of two fields holds two such pictures of
# half the height, and the place of the second one. The encoder leaves a part out below 64 rows.
for level in 235 16; do
  ff -f lavfi -i "color=s=64x64:r=25" -frames:v 1 -an -threads 1 -flags:v +bitexact \
    -vf "format=yuv422p,geq=lum=$level:cb=128:cr=128" -c:v speedhq -qscale:v 2 -f rawvideo "$scratch/speedhq-$level"
done
{
  head -c 1 "$scratch/speedhq-235"
  printf '%b' "$(little_endian "$(stat -c %s "$scratch/speedhq-235")" 3)"
  tail -c +5 "$scratch/speedhq-235"
  tail -c +5 "$scratch/speedhq-16"
} >"$scratch/speedhq-fields"

# FFmpeg has no encoder for Apple Intermediate Codec. The picture is grey: every number of its four parts is 0,
# which takes one bit, and each part starts with 5 bits that say how the numbers are coded. Byte 16 of the header
# says 3 for two fields and 1 for a whole picture.
parts=''
for numbers in 64 32 192 96; do parts+="00000$(copies 1 "$numbers")"; done
for fields in 3 1; do
  printf '%b' "\01\026$(big_endian 80 4)$(big_endian 16 2)$(big_endian 16 2)$(copies '\0' 5)\01\x${fields}0$(
    copies '\0' 7
  )$(little_endian 13 2)\0\0$(bytes_of_bits "$parts")\0" >"$scratch/aic-$fields"
done

# FFmpeg has no encoder for Canopus HQ either. The tag `INFO` before the picture says in its part `FIEL` which
# field is shown first: 0 for the top one, 1 for the bottom one, and 2 for a whole picture. A picture of 160 by
# 120 pixels has 8 slices of 10 macroblocks. A macroblock starts with 4 bits for the quantisation and 1 bit that
# gives its blocks alternate rows. A block is its mean in 9 bits, 2 bits for the quantisation and the end mark
# 0110. The top rows are at level 208 and the bottom ones at 48.
block_of() { copies "${1}000110" 2; }
macroblock="00001$(block_of 010100000)$(block_of 101100000)$(copies 000000000000110 4)"
slice=$(bytes_of_bits "$(copies "$macroblock" 10)")
# Its bits fill whole bytes only with bits of 0 at the end.
length=$(((10 * ${#macroblock} + 7) / 8))
for order in 0 1 2; do
  offsets=''
  for number in 0 1 2 3 4 5 6 7 8; do offsets+=$(big_endian $((31 + number * length)) 3); done
  printf '%b' "INFO$(little_endian 56 4)$(copies '\0' 8)$(little_endian 1 4)$(little_endian 1 4)RDRT$(
    little_endian 8 4
  )$(copies '\0' 8)FIEL$(little_endian 8 4)$(little_endian "$order" 4)$(copies '\0' 12)UVC\013$offsets$(
    copies "$slice" 8
  )" >"$scratch/canopus-$order"
done
for pictures in speedhq-fields aic-3 aic-1 canopus-0 canopus-1 canopus-2; do
  for number in $(seq 25); do cp "$scratch/$pictures" "$scratch/$pictures-$number.raw"; done
done
video_of_fields speedhq-fields-%d.raw speedhq 25 64x128 speedhq-two-fields.avi -tag:v SHQ2
video_of_fields aic-3-%d.raw aic 25 16x16 aic-two-fields.mov
video_of_fields aic-3-%d.raw aic 25 16x16 aic-two-fields-with-an-order.mov -field_order tt
video_of_fields aic-1-%d.raw aic 25 16x16 aic-of-whole-pictures.mov
video_of_fields canopus-0-%d.raw hq_hqa 25 160x120 canopus-hq-field-strobe-tff.avi
video_of_fields canopus-1-%d.raw hq_hqa 25 160x120 canopus-hq-field-strobe-bff.mov
video_of_fields canopus-2-%d.raw hq_hqa 25 160x120 canopus-hq-of-whole-pictures.avi
# FFmpeg writes no Canopus HQ to MXF. So its pictures are written over those of a ProRes file, which are larger,
# and its label over the one for ProRes. The label of the coding says ProRes too, and its last 8 bytes become 0.
name=canopus-hq-field-strobe-tff.mxf
log "$name"
ff -f lavfi -i "testsrc2=s=160x120:r=25,format=yuv422p10le,setfield=tff" -frames:v 25 -an -threads 1 \
  -c:v prores_ks -profile:v proxy -bits_per_mb 1000 -flags:v +ildct+bitexact -map_metadata -1 -fflags +bitexact \
  "$media/$name"
labels=$(offsets_of "$media/$name" "06 0e 2b 34 04 01 01 0d 0d 01 03 01 02 1c")
for at in $labels; do written_over "$name" "$((at + 7))" '\x0a\x0e\x0f\x03\x01\x02\x20\x01\x01'; done
label=$(offsets_of "$media/$name" "06 0e 2b 34 04 01 01 0d 04 01 02 02 03 06")
written_over "$name" "$((label + 8))" "$(copies '\0' 8)"
# A picture follows its key of 16 bytes and a length of 4 bytes.
pictures=$(offsets_of "$media/$name" "06 0e 2b 34 01 02 01 01 0d 01 03 01 15")
for at in $pictures; do
  dd if="$scratch/canopus-0" of="$media/$name" bs=1 seek="$((at + 20))" conv=notrunc status=none
done
# FFmpeg's MagicYUV encoder writes whole pictures. The second bit of byte 12 says that a picture holds two fields.
# A row is coded as the difference from the row above, and in a picture of two fields from the one two rows above.
# So the encoder gets 235 in the first row and 235 + 16 in all others, and the decoder makes of it 235 and 16 in
# turn. The other two planes come out as 128 in every row, where 128 + 128 starts again at 0.
log magicyuv-two-fields.avi
ff -f lavfi -i "color=s=16x16:r=25,format=yuv422p,geq=lum='if(Y,251,235)':cb='if(Y,0,128)':cr='if(Y,0,128)'" \
  -frames:v 3 -an -threads 1 -c:v magicyuv -pred left \
  -flags:v +bitexact -map_metadata -1 -fflags +bitexact "$media/magicyuv-two-fields.avi"
for place in $(offsets_of "$media/magicyuv-two-fields.avi" "4d 41 47 59 20 00 00 00"); do
  written_over magicyuv-two-fields.avi $((place + 12)) '\x02'
done

# Interlaced video whose pictures get larger or change their shape or colours, as in a recording of a
# channel that goes from 576i to 1080i, in transport streams with a time for each picture.
# The pictures a second and the field that comes first.
rate=25
order=tff
# Arguments: output file, size, fields, luma, Cb, Cr, tags.
interlaced_part() {
  ff -f lavfi -i "color=s=$2:r=2*$rate,format=yuv444p,geq=lum='$4':cb='$5':cr='$6'" \
    -frames:v "$(($3 / 2))" -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -vf "tinterlace=mode=interleave_top,setfield=$order,scale=interl=1,format=yuv420p,setsar=1/1,$7" \
    -c:v libx264 -preset medium -qp 0 -bf 0 -flags:v +ilme+ildct+bitexact -x264-params "$order=1" \
    -f h264 "$scratch/$1"
}
# The slot of the picture rate that picture N takes.
slot=N
# Joins parts to one stream. Arguments: output file, then the parts.
interlaced_parts() {
  local name=$1
  shift
  log "$name"
  (cd "$scratch" && cat "$@") >"$scratch/joined.h264"
  ff -f h264 -i "$scratch/joined.h264" -c copy -map_metadata -1 -fflags +bitexact \
    -bsf:v "setts=pts=$slot/($rate)/TB:dts=$slot/($rate)/TB:duration=1/($rate)/TB" "$media/$name"
}
# Each field of its own colour. A picture that mixes the fields has both.
two_colours=("$odd\\,60\\,100)" "$odd\\,150\\,110)" "$odd\\,110\\,150)")
interlaced_part colours-small 64x64 4 "${two_colours[@]}" "$bt601"
interlaced_part colours-large 96x96 4 "${two_colours[@]}" "$bt601"
interlaced_part colours-hd 96x96 4 "${two_colours[@]}" "$bt709"
interlaced_parts h264-interlaced-field-colours-grow.ts colours-small colours-large
interlaced_parts h264-interlaced-field-colours-shrink.ts colours-large colours-small
interlaced_parts h264-interlaced-field-colours-grow-to-bt709.ts colours-small colours-hd
order=bff
interlaced_part colours-bottom-first 64x64 4 "${two_colours[@]}" "$bt601"
order=tff
interlaced_parts h264-interlaced-field-order-changes.ts colours-small colours-bottom-first
# At this rate a picture lasts an odd number of ticks.
rate=30000/1001
interlaced_part colours-small-29.97 64x64 4 "${two_colours[@]}" "$bt601"
interlaced_part colours-hd-29.97 64x64 4 "${two_colours[@]}" "$bt709"
interlaced_parts h264-interlaced-colours-change-at-29.97.ts colours-small-29.97 colours-hd-29.97
# No picture for one period, where the pictures get larger and the colours change.
interlaced_part colours-small-29.97 64x64 12 "${two_colours[@]}" "$bt601"
interlaced_part colours-hd-29.97 96x96 12 "${two_colours[@]}" "$bt709"
slot="(N+gte(N\\,6))"
interlaced_parts h264-interlaced-gap-before-larger-pictures-at-29.97.ts colours-small-29.97 colours-hd-29.97
slot=N
rate=25
# Four fields that are grey and black in turn, at the end of a black part of 64 lines and at the start of one of
# 96 lines. Every rule set passes the changes of one part and fails those of both. The grey fills three quarters
# of the picture, as NHK/JBA counts a change of four fifths as a scene change too.
ending="if(gte(N\\,18)*not(mod(N\\,2))*lt(4*X\\,3*W)\\,150\\,16)"
starting="if(lt(N\\,4)*not(mod(N\\,2))*lt(4*X\\,3*W)\\,150\\,16)"
interlaced_part ending 64x64 22 "$ending" 128 128 "$bt601"
interlaced_part starting 96x96 22 "$starting" 128 128 "$bt709"
interlaced_parts h264-interlaced-flash-at-the-end-of-64-lines.ts ending
interlaced_parts h264-interlaced-flash-at-the-start-of-96-lines.ts starting
interlaced_parts h264-interlaced-flash-across-larger-pictures.ts ending starting
# A second of fields that are in turn in a red and in a colour of the same luminance, beside larger black
# pictures. The first red is saturated in the primaries of 525 lines only, the second in those of BT.709
# only for a picture converted from them.
red=("$odd\\,108\\,98)" "$odd\\,128\\,120)" "$odd\\,194\\,82)")
hd_red=("$odd\\,111\\,121)" "$odd\\,128\\,168)" "$odd\\,191\\,88)")
interlaced_part red 64x64 50 "${red[@]}" "$bt601"
interlaced_part hd-red 64x64 50 "${hd_red[@]}" "$bt709"
interlaced_part red-4-3 64x48 50 "${red[@]}" "$bt601"
interlaced_part still-bt709 64x64 76 16 128 128 "$bt709"
interlaced_part black-bt601 96x96 50 16 128 128 "$bt601"
interlaced_part black-bt709 96x96 50 16 128 128 "$bt709"
interlaced_part black-16-9 128x72 50 16 128 128 "$bt601"
ff -f lavfi -i "color=s=96x96:r=25" -frames:v 25 -an -threads 1 -map_metadata -1 -fflags +bitexact \
  -flags:v +bitexact -vf "format=yuv420p,geq=lum=16:cb=128:cr=128,setsar=1/1,$bt601" "${x264[@]}" -bf 0 \
  -f h264 "$scratch/black-progressive"
interlaced_parts h264-interlaced-red-fields.ts red
interlaced_parts h264-interlaced-red-fields-before-larger-pictures.ts red black-bt709
interlaced_parts h264-interlaced-red-fields-after-larger-pictures.ts black-bt709 red
interlaced_parts h264-interlaced-bt709-red-fields-before-larger-pictures.ts hd-red still-bt709 black-bt601
interlaced_parts h264-interlaced-red-fields-before-another-shape.ts red-4-3 black-16-9
interlaced_parts h264-interlaced-red-fields-before-progressive-pictures.ts red black-progressive
# MPEG-2 states of each picture whether it is progressive, and H.264 does not.
for flags in +ilme+ildct+bitexact +bitexact; do
  ff -f lavfi -i "color=gray:s=64x64:r=25" -frames:v 3 -an -threads 1 -map_metadata -1 -fflags +bitexact \
    -vf "setfield=tff,format=yuv420p,setsar=1/1,$bt709" -c:v mpeg2video -qscale:v 2 -bf 0 \
    -flags:v "$flags" -f mpeg2video "$scratch/mpeg2$flags"
done
log mpeg2-interlaced-before-progressive-pictures.ts
# FFmpeg marks the pictures progressive only in a progressive sequence. The bit that says so of the sequence is
# cleared.
with_bytes ' 00 00 01 b5 14 8a' ' 00 00 01 b5 14 82' <"$scratch/mpeg2+bitexact" |
  cat "$scratch/mpeg2+ilme+ildct+bitexact" - >"$scratch/joined.m2v"
ff -f mpegvideo -i "$scratch/joined.m2v" -c copy -map_metadata -1 -fflags +bitexact \
  -bsf:v "setts=pts=N/25/TB:dts=N/25/TB:duration=1/25/TB" \
  "$media/mpeg2-interlaced-before-progressive-pictures.ts"

rm -r "$scratch"
ls -l "$media" >&2

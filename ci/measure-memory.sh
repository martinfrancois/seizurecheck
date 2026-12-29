#!/usr/bin/env bash
# Measures the peaks behind the memory estimates in crates/seizurecheck-cli/src/memory.rs, on Linux.
# When to run it and why these clips: docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md.
#
# usage: ci/measure-memory.sh PROGRAM DIRECTORY GROUP...
#
#   PROGRAM    a release build of seizurecheck, best the one `cargo xtask dist` makes
#   DIRECTORY  holds the drawn clips and the reports, some 100 MB
#   GROUP      together, alone, shapes, lengths, rates, screens, hdr, few or real
#
# THREADS gives the numbers of threads, "4 24" by default. The group `real` reads the clips of
# docs/reference-set/real-footage.md from the directory that SEIZURECHECK_FOOTAGE names.
# It needs ffmpeg, ffprobe and GNU time. Every run holds what the estimate says, so check that the
# machine has as much memory to spare.
set -euo pipefail

if [ $# -lt 3 ]; then
  sed -n '5,14s/^# \{0,1\}//p' "$0" >&2
  exit 2
fi
program=$1
directory=$2
shift 2
mkdir -p "$directory"

# Stripes 4 pixels wide, each white, black and red in turn: `stripes WIDTH HEIGHT RATE SECONDS TIMES`.
# With the times `uneven` one frame comes early after one second, 10 ms after the one before. From there on
# ISO 9241-391 keeps a count of its own. From 65 frames a second on it does so with even times too. With
# `joints` the clip runs three times in a row, and the joints bring such frames.
stripes() {
  local width=$1 height=$2 rate=$3 seconds=$4 times=$5
  clip=$directory/stripes-${width}x$height-$rate-${seconds}s-$times.mkv
  [ -s "$clip" ] && return
  local early=0
  [ "$times" = uneven ] && early="if(eq(N,$rate),$((1000 / rate - 10)),0)"
  if [ "$times" = joints ]; then
    local joined=$clip
    stripes "$width" "$height" "$rate" "$seconds" even
    ffmpeg -v error -y -stream_loop 2 -i "$clip" -c copy "$joined.part.mkv"
    mv "$joined.part.mkv" "$joined"
    clip=$joined
    return
  fi
  local state='mod(floor(X/4)+N\,3)'
  ffmpeg -v error -y -f lavfi -i "color=black:s=${width}x$height:r=$rate,trim=end_frame=3,format=gbrp,\
geq=r='if($state-1\,255\,0)':g='if($state\,0\,255)':b='if($state\,0\,255)',format=yuv444p10le,\
loop=loop=-1:size=3,trim=end_frame=$((rate * seconds)),settb=1/1000,\
setpts='round(N*1000/$rate)-${early//,/\\,}'" \
    -fps_mode passthrough -enc_time_base 1/1000 -c:v ffv1 -g 1 "$clip.part.mkv"
  mv "$clip.part.mkv" "$clip"
}

# Runs one clip with the arguments after it, in one pass, and prints a line of a Markdown table.
peak() {
  local file=$1
  shift
  local pixels least threads kib status
  pixels=$(ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0:s=x "$file" |
    head -n 1 | awk -Fx '{ print $1 * $2 }')
  # The refusal states the lower estimate, rounded up to a tenth. With no more than that the command takes
  # one pass.
  least=$({ "$program" --no-html --json "$directory/report.json" --memory 1MB "$@" "$file" 2>&1 || true; } |
    sed -n 's/.*needs about \([0-9.]*\) GB.*/\1/p')
  for threads in ${THREADS:-4 24}; do
    status=0
    /usr/bin/time -o "$directory/peak" -f %M "$program" --threads "$threads" --no-html \
      --memory "${least}GB" \
      --json "$directory/report.json" "$@" "$file" >/dev/null 2>"$directory/messages" || status=$?
    if [ "$status" -gt 1 ]; then
      cat "$directory/messages" >&2
      exit "$status"
    fi
    kib=$(tail -n 1 "$directory/peak")
    awk -v kib="$kib" -v pixels="$pixels" -v clip="$(basename "$file")" -v arguments="${*:-all six}" -v threads="$threads" \
      'BEGIN { printf "| %s | %s | %d | %.2f GB | %d |\n", clip, arguments, threads, kib * 1024 / 1e9, (kib * 1024 - 160e6) / pixels }'
  done
}

echo '| Clip | Arguments | Threads | Peak | Bytes per pixel without 160 MB |'
echo '| --- | --- | ---: | ---: | ---: |'
for group; do
  case $group in
    together)
      for times in even uneven joints; do
        stripes 1920 1080 60 2 $times
        peak "$clip"
      done
      ;;
    alone)
      stripes 1920 1080 60 2 uneven
      for rule_set in itu-r-bt1702-3 ofcom-2017 wcag-2-2-sc-2-3-1 iso-9241-391-2016 trace-2024 nhk-jba-2020; do
        peak "$clip" --rule-set $rule_set
      done
      ;;
    shapes)
      for size in '640 360' '1280 720' '1080 1920' '2560 1440'; do
        # shellcheck disable=SC2086 # width and height
        stripes $size 60 2 uneven
        peak "$clip"
      done
      stripes 3840 2160 60 2 uneven
      peak "$clip" --rule-set iso-9241-391-2016
      peak "$clip" --rule-set nhk-jba-2020
      ;;
    lengths)
      for seconds in 2 6 15 60; do
        stripes 1280 720 60 $seconds uneven
        peak "$clip"
      done
      ;;
    rates)
      stripes 1280 720 30 2 uneven
      peak "$clip"
      for rate in 66 120 240; do
        stripes 1280 720 $rate 2 even
        peak "$clip"
      done
      ;;
    screens)
      stripes 1280 720 60 2 uneven
      for distance in 711mm 500mm..711mm; do
        peak "$clip" --screen 509x286mm --distance $distance
        peak "$clip" --screen 509x286mm --distance $distance --rule-set trace-2024
      done
      ;;
    hdr)
      # ISO 9241-391 and NHK/JBA hold more states in PQ video.
      stripes 1280 720 60 2 even
      pq=${clip%.mkv}-pq.mkv
      [ -s "$pq" ] || ffmpeg -v error -y -i "$clip" -vf setparams=color_trc=smpte2084:color_primaries=bt2020:colorspace=bt2020nc \
        -c:v ffv1 -g 1 "$pq"
      peak "$pq"
      ;;
    few)
      # Without Ofcom no rule set has a count that ISO 9241-391 can read on SDR video.
      stripes 1280 720 60 2 even
      peak "$clip" --rule-set wcag-2-2-sc-2-3-1 --rule-set iso-9241-391-2016 --rule-set itu-r-bt1702-3 --rule-set nhk-jba-2020
      ;;
    real)
      footage=${SEIZURECHECK_FOOTAGE:?names the directory with the real clips}
      for name in big-buck-bunny-meadow-1080p60 big-buck-bunny-fast-cuts-1080p30; do
        # The pictures stay as they are. Two copies in a row have one uneven pair of frame times.
        clip=$directory/$name-twice.mkv
        [ -s "$clip" ] || ffmpeg -v error -y -stream_loop 1 -i "$footage/$name.mp4" -map 0:v:0 -c copy "$clip"
        peak "$footage/$name.mp4"
        peak "$clip"
      done
      ;;
    *)
      echo "$0: no group $group" >&2
      exit 2
      ;;
  esac
done

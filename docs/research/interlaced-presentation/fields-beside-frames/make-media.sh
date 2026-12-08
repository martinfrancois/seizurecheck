#!/usr/bin/env bash
# The generated files of issue 578, point 1: 1080i25 MPEG-2 4:2:0 in MPEG-TS, the domain the field model admits.
set -euo pipefail
out=${1:?directory for the files}
font=${FONT:?a font file for drawtext}
mkdir -p "$out"
cd "$out"
enc() { # $1 order (tff|bff) $2 output, input filter on stdin args
  local top=1; [ "$1" = bff ] && top=0
  shift; local name=$1; shift
  ffmpeg -hide_banner -loglevel error -y "$@" -r 25 -c:v mpeg2video -pix_fmt yuv420p \
    -flags +ilme+ildct -top $top -b:v 40M -maxrate 50M -bufsize 20M -g 12 -bf 2 -f mpegts "$name"
}
for order in tff bff; do
  il=interleave_top; [ $order = bff ] && il=interleave_bottom
  # A: strobe of 24 flashes a second, 1 s to 5 s, filmed at 50 pictures a second, woven into 25i (#439).
  enc $order strobe24-1080i-$order.ts -f lavfi -i "color=c=black:s=1920x1080:r=50:d=6,format=yuv420p,geq=lum='if(between(T\,1\,5)*lt(mod(T*24\,1)\,0.5)\,235\,16)':cb=128:cr=128" \
    -vf "tinterlace=mode=$il,setfield=$order"
  # B: six camera flashes, each in one field (#439 comment of 2026-12-03).
  SEL="eq(N,55)+eq(N,62)+eq(N,71)+eq(N,78)+eq(N,87)+eq(N,94)"
  enc $order fieldflash-1080i-$order.ts -f lavfi -i "color=c=black:s=1920x1080:r=50:d=4,format=yuv420p,geq=lum='if(${SEL}\,235\,16)':cb=128:cr=128" \
    -vf "tinterlace=mode=$il,setfield=$order"
  # C1: static one-row white lines on every fourth row, whole frame.
  enc $order lines4-1080i-$order.ts -f lavfi -i "color=c=black:s=1920x1080:r=25:d=6,format=yuv420p,geq=lum='if(eq(mod(Y\,4)\,0)\,235\,16)':cb=128:cr=128" \
    -vf "setfield=$order"
  # C2: static lower third: dark bar, two one-row rules, a 36 px headline and 20 px small text.
  enc $order lowerthird-1080i-$order.ts -f lavfi -i "color=c=0x303840:s=1920x1080:r=25:d=6" \
    -vf "drawbox=x=0:y=820:w=1920:h=170:color=0x101010:t=fill,drawbox=x=0:y=830:w=1920:h=1:color=white:t=fill,drawbox=x=0:y=979:w=1920:h=1:color=white:t=fill,drawtext=fontfile=$font:text='Breaking news headline on a lower third':fontsize=36:fontcolor=white:x=60:y=850,drawtext=fontfile=$font:text='Small text of a ticker line, 20 pixels high, with digits 0123456789 and capitals':fontsize=20:fontcolor=white:x=60:y=920,format=yuv420p,setfield=$order"
  # C3: a full page of small white text on black, 18 px, as a static credits or teletext page.
  lines=""
  for i in $(seq 0 40); do lines="${lines}drawtext=fontfile=$font:text='Line $i of a page of small text in a typical credits roll, names and titles':fontsize=18:fontcolor=white:x=80:y=$((20 + i * 26)),"; done
  enc $order smalltext-1080i-$order.ts -f lavfi -i "color=c=black:s=1920x1080:r=25:d=6" \
    -vf "${lines}format=yuv420p,setfield=$order"
done
ls -la "$out"

#!/usr/bin/env bash
# clips.sh DIRECTORY: the clips of the gate, downloaded and checked, or drawn with ffmpeg.
set -euo pipefail
mkdir -p "$1/../whole"
cd "$1/../whole"
fetch() { # NAME SHA3 URL...
  local name=$1 digest=$2 url
  shift 2
  [ -s "$name" ] && return
  for url; do
    curl -fsSL --retry 4 --retry-all-errors -A seizurecheck-gate -o "$name.part" "$url" || continue
    if [ "$(openssl dgst -sha3-256 -r "$name.part" | awk '{ print $1 }')" = "$digest" ]; then mv "$name.part" "$name"; return; fi
    echo "wrong digest from $url" >&2
  done
  exit 1
}
media=https://raw.githubusercontent.com/martinfrancois/pse-reference-media/8f5c995de318c056ac6cce935b03034dd3fdb193
zenodo=https://zenodo.org/api/records/7049057/files
wikimedia=https://upload.wikimedia.org/wikipedia/commons/6/6f/Lightningblackout1.webm
fetch lightning.webm 9d9e7ac9c2839dc0fcd1b4aa8a090ab3eb9aba9b7b3985110af49cf1b8b3482a $wikimedia "https://web.archive.org/web/20250122071954id_/$wikimedia"
fetch luma-5.mp4 2011af948ad0a0e697eb637768ba494f5c225feabe37070406740f5d1f8ee01d $zenodo/test_case_5.mp4/content
fetch luma-7.mp4 ae307a3f4a55269d8ed0a551d0a59b6c05d44e174aadff3b77cff0cd4e87dfc9 $zenodo/test_case_7.mp4/content
fetch luma-10-red.mp4 b16ae2b1d451ebe56e868f36f382d9124652ae9ba4212233ee96fab275646290 $zenodo/test_case_10.mp4/content
curl -fsSL -A seizurecheck-gate -o manifest.part $media/manifest.json
[ "$(openssl dgst -sha3-256 -r manifest.part | awk '{ print $1 }')" = 5712f7d4d2ba6463a0d647ac242571f711614458e9a56e3fad6d385fc31b6c82 ]
for name in tears-of-steel-credits-crawl.mov big-buck-bunny-fast-cuts-1080p30.mp4; do
  fetch $name "$(jq -r --arg f clips/$name '.clips[] | select(.file == $f).sha3_256' manifest.part)" $media/clips/$name
done
rm -f manifest.part
# The first seconds of the longer clips, with the pictures as they are.
cd "../$(basename "$1")"
cut() { [ -s "$1" ] || ffmpeg -v error -y -i "../whole/$1" -t "$2" -map 0:v:0 -c copy "$1"; }
cut lightning.webm 3
cut tears-of-steel-credits-crawl.mov 2.5
cut big-buck-bunny-fast-cuts-1080p30.mp4 1
cp ../whole/luma-* .
# Stripes 4 pixels wide, each white, black and red in turn, in 10 bit, with one early frame.
[ -s stripes-red-10bit.mkv ] || ffmpeg -v error -y -f lavfi -i "color=black:s=640x360:r=30,trim=end_frame=3,format=gbrp,\
geq=r='if(mod(floor(X/4)+N\,3)-1\,255\,0)':g='if(mod(floor(X/4)+N\,3)\,0\,255)':b='if(mod(floor(X/4)+N\,3)\,0\,255)',format=yuv444p10le,\
loop=loop=-1:size=3,trim=end_frame=40,settb=1/1000,setpts='round(N*1000/30)-if(eq(N\,20)\,23\,0)'" \
  -fps_mode passthrough -enc_time_base 1/1000 -c:v ffv1 -g 1 stripes-red-10bit.mkv
[ -s stripes-pq-10bit.mkv ] || ffmpeg -v error -y -i stripes-red-10bit.mkv -t 1 \
  -vf setparams=color_trc=smpte2084:color_primaries=bt2020:colorspace=bt2020nc -c:v ffv1 -g 1 stripes-pq-10bit.mkv
sha256sum -- *

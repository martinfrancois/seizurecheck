#!/usr/bin/env bash
# run.sh <encoding|none> <want> <kind> <params...>
cd "$(dirname "$0")"; enc=$1 want=$2; shift 2; name=$(echo "$enc $*" | tr ' /' '__'); H=1080 N=${FRAMES:-30} FPS=15; case $enc in *@*) FPS=${enc#*@}; enc=${enc%@*};; esac
raw=(ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s 1920x$H -r $FPS -i -)
out=()
if [ "$enc" = none ]; then
  for b in base new; do out+=("$b: $(python3 gen.py $1 $H $N "${@:2}" | ./$b 1920 $H $FPS srgb)"); done
else
  # x264-18, x265-23, mpeg2-4 (quantiser)
  case $enc in x264-*) c=(-c:v libx264 -crf ${enc#*-});; x265-*) c=(-c:v libx265 -x265-params log-level=error -crf ${enc#*-});; mpeg2-*) c=(-c:v mpeg2video -q:v ${enc#*-});; prores-*) c=(-c:v prores_ks -profile:v ${enc#*-});; esac
  fmt=yuv420p; [[ $enc = prores* ]] && fmt=yuv422p10le
  python3 gen.py $1 $H $N "${@:2}" | "${raw[@]}" -vf scale=out_color_matrix=bt709:out_range=tv,format=$fmt "${c[@]}" -threads 1 -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709 $name.mov
  for b in base new; do out+=("$b: $(ffmpeg -v error -i $name.mov -vf scale=in_color_matrix=bt709:in_range=tv,format=rgb24 -f rawvideo -pix_fmt rgb24 - 2>/dev/null | ./$b 1920 $H $FPS video)"); done
  rm -f $name.mov
fi
new=${out[1]}; got=pass; grep -q Changing <<<"$new" && got=fail; mark=ok; [ $got = $want ] || mark=WRONG
printf '%-5s %-9s fps %-3s %-38s | %s | %s\n' "$mark" "$enc" "$FPS" "$*" "${out[0]#base: }" "${new#new: }"

# Training clips, public footage only. Tears of Steel (CC BY 3.0, mango.blender.org) and generated stripes.
set -euxo pipefail
mkdir -p pgo/clips; cd pgo/clips
curl -sSfL -o tos.zip https://download.blender.org/demo/movies/ToS/tears_of_steel_1080p.mov.zip
unzip -p tos.zip '*.mov' > tos.mov; rm tos.zip
curl -sSfL -o strobe.mp4 https://archive.org/download/armstroboscoperaumzeitpiraten/Arm-Stroboscope_RaumZeitPiraten.mp4
ff() { ffmpeg -nostdin -v error -y "$@"; }
tags=(-color_primaries bt709 -color_trc bt709 -colorspace bt709 -color_range tv)
ff -ss 60 -t 30 -i tos.mov -an -c copy film.mp4
ff -ss 5 -t 10 -i strobe.mp4 -an -c copy flashing.mp4
ff -ss 300 -t 8 -i tos.mov -an -vf scale=1920:-2,format=yuv420p10le -c:v libx265 -preset fast -x265-params log-level=error:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:range=limited hdr10.mp4
ff -f lavfi -i "color=c=gray:s=1920x1080:r=25:d=6" -vf "geq=lum='if(lt(mod(X+4*N\,40)\,20)\,40\,210)':cb=128:cr=128:enable='gte(t\,1)',format=yuv420p" -c:v libx264 -preset veryfast "${tags[@]}" stripes.mp4
rm tos.mov strobe.mp4; ls -la; for f in *; do ffprobe -v error -show_entries stream=codec_name,width,height,nb_frames,pix_fmt -of csv "$f"; done

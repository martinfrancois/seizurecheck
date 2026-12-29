# Recording what a web page draws

seizurecheck checks a file. A page that animates with CSS, a canvas, WebGL, SVG or a script has no
file that holds what it shows, so you record the screen and check the recording. A recording can
lose flashes and can change the light seizurecheck measures. This page says when to record, how to
record so that the recording keeps what the page showed, and how to check its colours. Then check
the recording at the size the page shows the content, as
[Checking content of a web page](reading-the-output.md#checking-content-of-a-web-page) says.

## Check the original file where there is one

| What the page shows | What to check |
| --- | --- |
| A GIF, an animated PNG or WebP, or an AVIF sequence | The file itself |
| A video element that plays a file | The video file |
| Animation drawn with CSS, a canvas, WebGL, SVG or a script | A recording |
| A file the page changes, with a CSS filter, a blend mode, a mask or changing opacity | A recording |
| A file shown over or next to other moving content of the page | A recording |

seizurecheck reads the frame times and the colour tags of the original file. A recording has the
recorder's instead: its frame rate, its compression and its colour conversion.

## Record so that nothing is lost

1. Record with the browser zoom at 100% and the page at the size its viewers see. `--shown-at`
   gives the size in CSS pixels of the whole recorded picture, so record only the animated area,
   or crop the recording to it, and state the size at which the page draws that area. A recording
   of a whole 1920 by 1080 CSS-pixel viewport is `--shown-at 1920x1080px` instead, and a small
   flashing area in it can then pass where it fails on its own. The recording can have more pixels
   than its CSS size, as on a screen with a device pixel ratio of 2: seizurecheck scales
   `--shown-at` to the pixels of the file. To crop 640 by 360 pixels at 100 and 50 pixels from the
   top left corner, without loss:

   ```sh
   ffmpeg -i recording.mkv -vf crop=640:360:100:50 -c:v ffv1 -pix_fmt + animated-area.mkv
   ```

   To check another zoom, state the size the page draws at that zoom, as
   [Checking content of a web page](reading-the-output.md#checking-content-of-a-web-page) says.
2. Record at a constant frame rate equal to the display's refresh rate, such as 60 frames per
   second on a 60 Hz display. A recording at a lower rate keeps only some of the pictures the
   display showed, and the ones it keeps can all look alike.
3. Make sure no frame was dropped. Read the recorder's count of skipped or dropped frames where it
   gives one. seizurecheck adds a line labelled "Note" to the summary when frames are missing
   from the grid of the recording's frame rate. A lost frame can be one that flashes, so record
   again rather than check a recording with gaps.
4. Record without loss and with full colour resolution: a lossless codec such as FFV1, or H.264
   at `-qp 0`, with 4:4:4 chroma (`yuv444p`) or as RGB. With 4:2:0 chroma, as most video is
   stored, each 2 by 2 block of pixels shares one colour, which spreads thin coloured detail over
   its neighbours.

The tests below show what each step prevents. Each recording was made from a source file with
FFmpeg, so that it differs from the source in one way only. [The test files](#the-test-files)
has the commands.

| Source | Recording | Result |
| --- | --- | --- |
| Black and white in turn every 20 ms, 50 changes a second | At 25 frames per second | Every frame shows the same picture, and every rule set passes |
| The same | At 30 frames per second | Every rule set fails, as for the source |
| The same | At 60 frames per second | Every rule set fails, as for the source |
| The same | At 60 frames per second, 2 frames left out | Every rule set fails, and the summary notes 2 empty slots of the frame grid |
| Every other column of pixels red, flashing with black 5 times a second | 4:4:4 chroma, in FFV1 or lossless H.264 | Luminance flashes and red flashes fail, and so do the stripes as patterns under ISO, ITU-R, Ofcom and NHK/JBA |
| The same | 4:2:0 chroma, in FFV1 | Only red flashes fail: the red spreads over the black columns, and the stripes and the luminance flashes are gone |

## Check the colours before you set the transfer tag

A browser treats the colours of a page as sRGB. A screen recorder usually copies those values into
the video, stores them as YUV and tags them as BT.709, or leaves the tags out. seizurecheck measures
such a video as television is shown: under WCAG 2.3.1 with a BT.1886 display, which makes mid-greys
darker than the sRGB curve does. So a flash can fail on the page and pass in its recording. An RGB
recording without tags, such as FFV1 in `bgr0`, already gets the sRGB curve. Check which curve the
report names before you change a tag.

Black and grey 90 (`#5A5A5A`) in turn over a whole 640 by 360 frame, 4.17 times a second, checked
with `seizurecheck --rule-set wcag-2-2-sc-2-3-1`. With the sRGB curve, grey 90 has a relative luminance
of 0.102, so a change from black to it is just over the change of 0.1 that WCAG 2.3.1 counts in
its definition of a general flash. With BT.1886 it has 0.082.

| File | Light measured with | WCAG 2.3.1 |
| --- | --- | --- |
| The GIF, as the page shows it | The sRGB curve, white at 200 cd/m2 | Fails |
| Recorded to H.264, tagged BT.709 | A BT.1886 display, white at 200 cd/m2 | Passes |
| Recorded to FFV1, without tags | A BT.1886 display, white at 200 cd/m2 | Passes |
| The H.264 recording with its transfer tag set to sRGB | The sRGB curve, white at 200 cd/m2 | Fails |
| The H.264 recording encoded again into FFV1 with the sRGB tag, every frame the same | The sRGB curve, white at 200 cd/m2 | Fails |

To get the page's verdict from a recording, tag it with the sRGB transfer once you have checked
that it holds the page's values:

1. Record a test page with patches of known colours, with the same recorder and settings: a grey
   such as `#5A5A5A` and a saturated red, `#FF0000`.
2. Read the colour of each patch from the recording. Give the matrix and range the recording is
   tagged with, and the place of a 16 by 16 block inside the patch, here at 160 and 90 pixels from
   the top left corner:

   ```sh
   ffmpeg -v error -i test-page.mp4 \
     -vf "crop=16:16:160:90,scale=1:1:flags=area:in_color_matrix=bt709:in_range=tv,format=rgb24" \
     -frames:v 1 -f rawvideo - | od -An -tu1
   ```

   The grey should come back within 2 or 3 of `90 90 90` and the red close to `255 0 0`. In the
   test, after H.264 at `-crf 18`, the grey read `87 89 88` and the red `253 0 0`: the recording
   holds the page's sRGB values. A grey far off means the recorder converted the light, and an sRGB
   tag would be wrong. A red that reads `255 24 0` comes from a recording made with the BT.601
   matrix and tagged BT.709: correct the matrix tag first.
3. Set the transfer tag. For H.264, without encoding again, rewrite the stream's headers and the
   container's tag together:

   ```sh
   ffmpeg -i recording.mp4 -c copy -bsf:v h264_metadata=transfer_characteristics=13 \
     -color_trc iec61966-2-1 recording-srgb.mp4
   ```

   Without `-color_trc`, the MP4 file keeps BT.709 in its `colr` box while the stream says sRGB.
   seizurecheck goes by the stream, and a player that goes by the box shows the video with the
   other curve. For any codec, encode again with the tag set, losslessly. `-pix_fmt +` keeps the
   recording's pixel format: FFmpeg stops with an error rather than convert the pixels into a
   format the encoder takes.

   ```sh
   ffmpeg -i recording.mp4 -vf setparams=color_trc=iec61966-2-1 -c:v ffv1 -pix_fmt + recording-srgb.mkv
   ```

   FFV1 takes YUV and RGB recordings. If FFmpeg stops, as it does for full-range YUV such as
   `yuvj444p` from Motion JPEG, use `-c:v libx264 -qp 0` in place of `-c:v ffv1`. `libx264` takes
   no RGB.

4. Check the file step 3 made, `recording-srgb.mp4` or `recording-srgb.mkv`, and confirm the
   light model in the report: the HTML report says "Light measured with the sRGB curve, white at
   200 cd/m2." under each rule set, and the JSON report gives `"curve": "srgb"` in each
   `photometric_model`.

   ```sh
   seizurecheck --shown-at 640x360px recording-srgb.mkv
   ```

## The test files

The test files were made with FFmpeg 8.1.2 and checked on 2026-12-20 with seizurecheck at analysis
version 3.

```sh
# 50 changes a second, then recordings at 25, 30 and 60 frames per second.
ffmpeg -f lavfi -i "color=c=black:s=320x180:r=50:d=4,format=rgb24,geq=r='255*mod(N,2)':g='255*mod(N,2)':b='255*mod(N,2)'" \
  -c:v ffv1 flash50fps.mkv
for rate in 25 30 60; do ffmpeg -i flash50fps.mkv -vf fps=$rate -c:v ffv1 capture$rate.mkv; done
# The 60 fps recording without frames 61 and 62, the times of the others kept.
ffmpeg -i capture60.mkv -vf "select='not(between(n,61,62))'" -fps_mode passthrough -c:v ffv1 capture60-dropped.mkv

# Red columns, then copies with 4:4:4 and 4:2:0 chroma, tagged as sRGB.
ffmpeg -f lavfi -i "color=c=black:s=640x360:r=30:d=4,format=rgb24,geq=r='255*mod(X,2)*lt(mod(N,6),3)':g=0:b=0" \
  -c:v ffv1 -pix_fmt gbrp red-columns.mkv
tags=setparams=color_primaries=bt709:color_trc=iec61966-2-1:colorspace=bt709:range=tv
ffmpeg -i red-columns.mkv -vf scale=out_color_matrix=bt709:out_range=tv,$tags -c:v ffv1 -pix_fmt yuv444p red-columns-444.mkv
ffmpeg -i red-columns.mkv -vf scale=out_color_matrix=bt709:out_range=tv,$tags -c:v libx264 -qp 0 -pix_fmt yuv444p red-columns-444.mp4
ffmpeg -i red-columns.mkv -vf scale=out_color_matrix=bt709:out_range=tv,$tags -c:v ffv1 -pix_fmt yuv420p red-columns-420.mkv

# Black and grey 90 as a GIF, recorded to H.264 tagged BT.709 and to FFV1 without tags.
ffmpeg -f lavfi -i "color=c=black:s=640x360:r=25/3:d=4,format=rgb24,geq=r='90*mod(N,2)':g='90*mod(N,2)':b='90*mod(N,2)'" \
  -vf "split[a][b];[a]palettegen=max_colors=4:reserve_transparent=0:stats_mode=full[p];[b][p]paletteuse=dither=none" \
  grey90.gif
ffmpeg -i grey90.gif -c:v libx264 -qp 0 -pix_fmt yuv420p \
  -vf scale=out_color_matrix=bt709:out_range=tv,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv \
  grey90-recording.mp4
ffmpeg -i grey90.gif -c:v ffv1 -pix_fmt yuv420p \
  -vf scale=out_color_matrix=bt709:out_range=tv,setparams=color_primaries=unknown:color_trc=unknown:colorspace=unknown:range=tv \
  grey90-untagged.mkv
ffmpeg -i grey90-recording.mp4 -c copy -bsf:v h264_metadata=transfer_characteristics=13 \
  -color_trc iec61966-2-1 grey90-srgb.mp4
ffmpeg -i grey90-recording.mp4 -vf setparams=color_trc=iec61966-2-1 -c:v ffv1 -pix_fmt + grey90-srgb.mkv

# Test pages: a grey and a red patch, recorded with the BT.709 matrix and with BT.601 tagged as BT.709.
patches="color=c=0x5A5A5A:s=320x180:d=1:r=30[g];color=c=0xFF0000:s=320x180:d=1:r=30[r];[g][r]hstack"
ffmpeg -f lavfi -i "$patches" -c:v libx264 -crf 18 -pix_fmt yuv420p \
  -vf scale=out_color_matrix=bt709:out_range=tv,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv \
  test-page.mp4
ffmpeg -f lavfi -i "$patches" -c:v libx264 -crf 18 -pix_fmt yuv420p \
  -vf scale=out_color_matrix=bt601:out_range=tv,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv \
  test-page-bt601.mp4
```

In `test-page.mp4` the grey patch is at 160, 90 and the red one at 480, 90.

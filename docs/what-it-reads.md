# What seizurecheck reads

seizurecheck decodes with FFmpeg 9.0.3, built into the program. It opens a file only when FFmpeg
picks one of the readers on the list below for it, and it decodes the video inside with any
decoder FFmpeg has ([ADR 0079](adr/0079-only-listed-containers-are-opened.md)). FFmpeg picks the
reader by what the file holds, so the file's name and extension do not matter.

This page separates three things: the containers seizurecheck opens, the codecs that tests and
checks by hand have read, and what it refuses on purpose. The facts about test files and clips
were checked on 2026-12-20 with seizurecheck at analysis version 3.

## Containers

Each reader on the list has a test file in the decoder's tests, and
`every_container_on_the_list_is_read` in `crates/seizurecheck-decode/tests/decode/facts.rs` reads
it to the last frame. The list itself is `CONTAINERS` in
`crates/seizurecheck-decode/src/ffi/mod.rs`.

| Container | Usual extensions | FFmpeg's reader | Test file |
| --- | --- | --- | --- |
| MP4, QuickTime, 3GP, AVIF | `.mp4`, `.mov`, `.qt`, `.m4v`, `.3gp`, `.3g2`, `.avif` | `mov` | `h264-420-8-bt709.mp4` |
| Matroska, WebM | `.mkv`, `.webm` | `matroska`, `webm` | `ffv1-gray-8.mkv` |
| AVI | `.avi` | `avi` | `mjpeg-420-full-range.avi` |
| MPEG transport stream | `.ts`, `.m2ts`, `.mts` | `mpegts` | `mpeg2-interlaced-tff.ts` |
| MPEG program stream | `.mpg`, `.mpeg`, `.vob` | `mpeg` | `mpeg2-program-stream.mpg` |
| Bare MPEG-1 or MPEG-2 video | `.m1v`, `.m2v` | `mpegvideo` | `field-order-changes.m2v` |
| Bare MPEG-4 Part 2 video | `.m4v` | `m4v` | `mpeg4-bare.m4v` |
| Bare H.264 | `.h264`, `.264` | `h264` | `h264-no-timestamps.h264` |
| Bare HEVC | `.hevc`, `.265` | `hevc` | `hevc-bare.hevc` |
| Bare AV1, low-overhead form | `.obu` | `obu` | `av1-bare.obu` |
| IVF | `.ivf` | `ivf` | `av1.ivf` |
| NUT | `.nut` | `nut` | `raw-yuv420p.nut` |
| Flash video | `.flv` | `flv` | `h264.flv` |
| ASF, Windows Media | `.asf`, `.wmv` | `asf` | `wmv2.asf` |
| MXF | `.mxf` | `mxf` | `mpeg2.mxf` |
| Raw DV | `.dv` | `dv` | `dv25-pal.dv`, `dv25-ntsc.dv` |
| Ogg | `.ogv`, `.ogg` | `ogg` | `theora.ogv` |
| GIF | `.gif` | `gif` | `gif-transparent.gif` |
| Animated PNG | `.apng`, `.png` | `apng` | `apng-rgb-8.apng` |
| WebP, animated or still | `.webp` | `webp_anim`, `webp_pipe` | `webp-rgba.webp`, `still.webp` |
| PNG still image | `.png` | `png_pipe` | `still.png` |
| JPEG still image | `.jpg`, `.jpeg` | `jpeg_pipe` | `still.jpg` |

A `.m4v` file from Apple's software is MP4, and FFmpeg reads it with `mov`. A still image opens,
but with one picture it has no flash to count, and seizurecheck gives no verdict with exit code 2.

## Picture sizes

The largest pictures tested from the file to the verdict are 7680 by 4320 pixels, 8K.
`crates/seizurecheck-cli/tests/eight_k.rs` analyses an animated PNG of that size under the Trace
proposal and checks that it gets the verdict and the failures of the same pictures at 3840 by
2160. HEVC at level 6 in MP4, lossy and lossless, got its verdicts under the Trace proposal and
WCAG 2.3.1 in a check by hand ([the figures](performance.md#7680-by-4320-pixels)).

A video whose picture size changes partway, as in the recording of a live stream that switches its
quality, is analysed at the size of its largest picture, and the others are enlarged to it
([ADR 0563](adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md)). Where the
shape of the picture changes too, as when a browser records a window that is resized, the frames get the shape
of the screen, and the analysis takes about twice the time under all rule sets
([ADR 0613](adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md)). The
video gets no verdict where something else changes with the size, or where the size cannot change alone:

- The shape of the picture changes and `--screen` gives the screen by its diagonal, which leaves its shape
  open.
- The shape of the picture changes, a pattern rule is selected, and `--screen` with `--distance` or a large
  `--shown-at` puts the limit for wide stripes so low that stretched stripes could pass it.
- The shape of the picture changes, and the frame that holds every picture would have more than 268,435,455 pixels.
- The pixel format changes, or the colours change in a way that the next paragraph names.
- The video is MPEG-1 or MPEG-2 video
  ([ADR 0185](adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md)).

Interlaced video can change in the same ways, as a recording of a channel that goes from 576i to 1080i does. Its
fields are measured on across the change, up to the first progressive picture
([ADR 0622](adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md)).

A video whose colour tags change partway, as where SD and HD programmes are joined, is analysed once in each of
its colour descriptions, so two of them take about twice the time. So is a video without colour tags that goes
from SD to HD, whose height decides its colours. The fields of an interlaced one are read as often as its frames
([ADR 0614](adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md)). There is no
verdict where the video changes between SDR and HDR, where the range changes, where one part states a colour value that another leaves out, where the primaries of an HDR video
change, or where the matrix changes to or from R'G'B', YCgCo or BT.2020 with constant luminance. The tags may change
in H.264, HEVC, AV1 and MPEG-4 Part 2, and only where the container states no colours, as in an MPEG transport stream.
An MP4, MOV or Matroska file that states the colours of its first part for the whole video gets no verdict.

The memory grows with the pixels. At 7680 by 4320 the command estimates about 3.5 GB under the
Trace proposal, 5.9 GB under WCAG 2.3.1 and 37.9 GB under all six rule sets when it writes a report,
and refuses an
analysis that does not fit
([How much memory the analysis takes](reading-the-output.md#how-much-memory-the-analysis-takes)).

## Codecs

Three levels of evidence, from the broadest to the narrowest.

**In the build.** The pinned FFmpeg build has all of FFmpeg's own decoders, and AV1 through dav1d,
as the [build's list of what it holds](https://github.com/martinfrancois/ffmpeg-decode-static/tree/v9.0.3-4#what-is-in-the-build)
says. A codec FFmpeg decodes is read in any container on the list, as long as its pictures are in
a form seizurecheck measures (see [Refused on purpose](#refused-on-purpose)).

**In the decoder's test files.** These codecs are in test files under
`crates/seizurecheck-decode/tests/fixtures/media/` that decode without a refusal. Test files that
hold one picture count here, since the decoder reads them; the command gives them no verdict.

| Codec | Containers of the test files |
| --- | --- |
| H.264, AVC-Intra included | MP4 and MOV, Matroska, MPEG-TS, MXF, AVI, ASF, FLV, bare |
| HEVC | MP4, Matroska, MPEG-TS, ASF, bare |
| VVC | MP4, MPEG-TS |
| AV1 | MP4 and AVIF, IVF, bare `.obu` |
| VP8, VP9 | WebM |
| ProRes, 4444 with alpha included | MOV, without alpha in MXF too |
| DNxHD, DNxHR, both without 4:4:4 chroma | MOV, MXF, DNxHD in OP-Atom included |
| DV, DVCPRO50, DVCPRO HD | AVI, MOV, raw DV |
| MPEG-2 | MPEG-TS, MPEG-PS, MXF, MP4 and MOV, Matroska, ASF, bare |
| MPEG-1 | MPEG-PS, AVI, bare |
| JPEG 2000 | MXF, as the video track file of an IMF package, MOV, MP4 and Motion JPEG 2000 (`.mj2`), Matroska |
| MPEG-4 Part 2 | MOV and 3GP, AVI, ASF, bare |
| Motion JPEG, format B included | AVI, MOV, JPEG still |
| FFV1 | Matroska, AVI, NUT |
| Uncompressed | AVI, NUT |
| Uncompressed Avid video, `AVRn` and `AVUI` | AVI, `AVUI` in MOV too |
| Canopus HQ | AVI, MOV, MXF |
| Apple Intermediate Codec | MOV |
| QuickTime Animation | MOV, Matroska |
| TIFF | MOV |
| SpeedHQ, MagicYUV | AVI |
| Theora | Ogg |
| WMV2 | ASF |
| Sorenson H.263 (FLV1) | FLV |
| GIF, animated PNG, WebP, PNG | their own files; PNG in Matroska too |

The DNxHD and DNxHR files cover DNxHD at 1280 by 720 with 8 bits and at 1920 by 1080 with 8 and 10
bits, and DNxHR LB, SQ and HQX with 8 or 10 bits, in BT.709 and one in BT.2020 PQ.
`crates/seizurecheck-cli/tests/dnxhr.rs` checks two of them from the file to the verdict. DNxHR of
12 bits has no test file, because FFmpeg's encoder writes none.

The JPEG 2000 files hold Y'CbCr 4:2:2 of 10 bits, and Y'CbCr 4:4:4 and R'G'B' of 12 bits, up to 3840
by 2160 and in BT.2020 PQ. The MXF track says whether the pictures are Y'CbCr or R'G'B'
([ADR 0482](adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md)). In MOV, MP4,
Matroska and AVI a JP2 header says it, as FFmpeg and GStreamer write it by default
([ADR 0561](adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md)).

**Checked by hand.** Clips made with FFmpeg 8.1.2 from its test pattern, each given a verdict:

| Codec | Container | Detail |
| --- | --- | --- |
| ProRes 422 HQ | MOV | 10 bit 4:2:2 |
| DNxHD | MOV | 1280 by 720, 4:2:2 |
| MPEG-2 | MXF, MOV | 4:2:2, interlaced |
| H.264 | MPEG-TS | interlaced, top field first |
| HEVC | MPEG-TS | |
| VP9 | WebM | |
| H.264 | Matroska | 29.97 and 23.976 frames a second |
| H.264 | MP4 | variable frame rate |
| HuffYUV | AVI | |
| Ut Video | Matroska | |
| CineForm | MOV | 10 bit 4:2:2 |
| DV | AVI, MOV | 720 by 576 |

## Frame rates

seizurecheck counts flashes by the time of each frame and sets no highest frame rate. These rates
above 60 frames a second have test files that run from the file to the verdict under every rule
set, in `crates/seizurecheck-cli/tests/frame_rates.rs`:

| Rate, frames a second | Codecs and containers of the test files |
| --- | --- |
| 100 | H.264 and HEVC in MP4 and Matroska, ProRes in MOV |
| 120,000/1,001 (119.88) | H.264 and HEVC in MP4 and Matroska, ProRes in MOV, H.264 in MXF |
| 120 | H.264 and HEVC in MP4 and Matroska, ProRes in MOV |

In Matroska at 59.94 or 119.88 frames a second, FFmpeg states a rate close to the true one, such as
29,011/242 for 119.88. seizurecheck takes the rate the codec states instead, which H.264 and HEVC
do where their headers carry timing information, as x264 and x265 write by default. A codec that
states none, such as ProRes or FFV1, keeps FFmpeg's rate there, and its frame
times drift from the true ones by a few nanoseconds a frame. In MOV and MP4 the rate is exact
([ADR 0446](adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md)).

A higher rate takes more memory:
[How much memory the analysis takes](reading-the-output.md#how-much-memory-the-analysis-takes).

## Refused on purpose

Each of these gets exit code 2 and no verdict. Whatever the way round, give the new file the frame
rate, frame size and colour description of what the viewer sees, and check that the report names
the light model you expect.

| Input | What seizurecheck does | Way round |
| --- | --- | --- |
| A playlist, such as HLS (`.m3u8`) | Refuses the format: a playlist names other files to open, and a file must not make seizurecheck open files nobody named | Join the parts by stream copy: `ffmpeg -i playlist.m3u8 -c copy joined.mkv` |
| An FFmpeg concat list | Refuses the format, for the same reason | `ffmpeg -f concat -i list.ffconcat -c copy joined.mkv` |
| An image sequence, such as numbered PNG, DPX or OpenEXR files | Reads one file at a time and never a sequence. DPX and OpenEXR files are refused as formats; a single PNG or JPEG opens as a still image and gets no verdict | Put the pictures into one video file at the sequence's frame rate, for PNG at 25 frames a second: `ffmpeg -framerate 25 -i frame%03d.png -c:v ffv1 sequence.mkv` |
| A digital cinema package (DCP) | Its composition playlist is XML, not video. Its picture track opens, but its JPEG 2000 pictures are in CIE XYZ, which seizurecheck does not measure | Export a video file from the mastering tool |
| An IMF package | Its composition playlist is XML that names other files, and seizurecheck opens none of them ([ADR 0481](adr/0481-a-composition-playlist-is-refused-by-name.md)). Its MXF video track files are read one by one | Export the whole composition as one video file, or check each video track file. A flash across the join of two track files is only checked in an export |
| JPEG 2000 with whole chroma, 4:4:4 or R'G'B', whose file does not say which of the two it is, such as bare code streams in MOV or AVI or a copy of them to MXF by FFmpeg, or in MXF with a component beside its colours. Also JPEG 2000 with a palette, with another order of the channels in its JP2 header, or in a MOV or MP4 track with two sample descriptions | Refuses it: read the wrong way, a flash can pass ([ADR 0482](adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md), [ADR 0561](adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md)) | Export the video in another format, such as ProRes in MOV, from the program that made it |
| JPEG 2000 with a picture for each field, as an interlaced MXF or MOV file can hold it | Refuses it where a packet holds two pictures or the MXF track says that each holds one field: FFmpeg decodes only the first of two, or shows the fields at half their rate ([ADR 0483](adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md)) | Export the video as a progressive file, or as interlaced video in another codec, such as ProRes |
| Motion JPEG in which FFmpeg loses a picture or a field without an error: more pictures in a packet than it shows, one field alone in format B, fields coded as JPEG-LS, or a change of the field order | Refuses it: the lost picture can hold a flash ([ADR 0623](adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md)) | Export the video in another format, such as ProRes in MOV, from the program that made it |
| A QuickTime reference movie | seizurecheck does not set FFmpeg's option to open the files a reference movie points to, so it reads none of their tracks. Not tested with a real reference movie | Export a self-contained movie |
| RealMedia, GXF | Refuses the format: neither is on the list ([issue 18](https://github.com/martinfrancois/seizurecheck/issues/18)) | Convert it to a listed container |
| AV1 in its Annex B form | Refuses the format: FFmpeg's reader for it is not on the list ([issue 18](https://github.com/martinfrancois/seizurecheck/issues/18)) | Put the stream in IVF, MP4 or Matroska |
| A still image | Opens it and gives no verdict: one picture holds no flash | Check the animation or video it comes from |
| A WebM or Matroska VP8 or VP9 video with transparency | Refuses it: FFmpeg's decoder leaves the transparency out, so a verdict would be about other pictures | Export it as animated WebP or APNG, which seizurecheck reads with their transparency |
| A DNxHD or DNxHR file that FFmpeg encoded from BT.2020 or BT.601 frames | Refuses it when the container states that matrix: up to version 9.1 FFmpeg's encoder writes BT.709 into the header of every frame, and players differ in which of the two they show ([ADR 0440](adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md)) | Encode the source it was made from as ProRes instead: `ffmpeg -i source -c:v prores_ks -profile:v hq output.mov`. A plain conversion of the DNxHD or DNxHR file takes over BT.709. Without the source, where you know that the container is right, set the matrix that the message names for the container again, such as `bt2020nc`, `smpte170m` or `bt470bg`. For `bt2020nc`: `ffmpeg -i input.mov -vf setparams=colorspace=bt2020nc -c:v prores_ks -profile:v hq output.mov`. With another matrix than the container's, a video that fails can pass |
| DNxHD or DNxHR with 4:4:4 chroma, such as DNxHR 444 | Refuses it: up to version 9.1 FFmpeg's decoder can take Y'CbCr for R'G'B' there and the reverse ([ADR 0485](adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md), [issue 896](https://github.com/martinfrancois/seizurecheck/issues/896)) | Export the video from the program that made it in another format, such as ProRes 4444. A conversion of the DNx file with FFmpeg up to version 9.1 can have the wrong colours |
| Pictures in the memory of a graphics device, or with floating-point samples, samples that are not whole bytes, a Bayer mosaic or CIE XYZ components | Refuses the pixel format by name | Export the video in a common pixel format, such as 8 or 10 bit YUV 4:2:0 |

## Telling a refusal from damage

Every refusal gets exit code 2 and no verdict. After `seizurecheck:` and the file's name, the first
words of the message say which kind it is. A refusal of a format says nothing about whether the file is sound; damage does.

| The message starts with | What it means | Example |
| --- | --- | --- |
| `cannot open the file: seizurecheck does not read this file format.` | The file's container is off the list. The file can be sound, and FFmpeg's text that follows names the reader, such as `hls`, `concat`, `rm`, `gxf`, `dpx_pipe` or `exr_pipe` | `playlist.m3u8` |
| `cannot open the file: no readable video header.` | No reader recognises the start of the file: it is no video, or its start is missing | A text file |
| `no video to analyse: the file is the composition playlist of` | The file lists the track files of an IMF package or a DCP. The message says what to check instead | `CPL_….xml` |
| `cannot open the file: the reader found no MP4 header describing the tracks` | An MP4 or MOV file without the header that lists its tracks, as a recording that stopped can leave | |
| `unsupported pixel format` | The codec is read, but its pictures are in a form seizurecheck does not measure | `xyz12le` of a DCP |
| `unsupported` and a colour property | A colour tag seizurecheck does not read | |
| `no decoder for the codec` | FFmpeg has no decoder for the video | |
| `seizurecheck does not read the layout of the video` | A layout that FFmpeg reads but that would give a verdict about other pictures than the viewer sees, with the reason. The file can be sound | VP9 with transparency |
| `the video uses a feature the decoder does not support` | A feature FFmpeg has not implemented | |
| `the file is damaged at frame` | Damage, with the frame and, where the container knows it, the byte of a packet at or shortly after the damage ([ADR 0317](adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)) | An MP4 with bytes zeroed in its picture data |
| `the file holds one picture` | A still image | `still.png` |
| Other words after `no video to analyse:` | The file has no video track, its video track holds no picture, or its only picture is a cover | A song with cover art |
| Any other words | Another reason, which the message names. Often the file leaves open what a viewer sees: the colours or the pixel format change partway, players disagree on a crop or the shape of the pixels, or the times of the frames repeat or are missing. Or the file asks for a turn or a stretch that seizurecheck doesn't follow. The file can be sound | An MP4 that asks a player to crop the picture |

[Reading the output](reading-the-output.md#exit-codes) lists every cause of a run without a verdict, and
[Damaged and cut files](reading-the-output.md#damaged-and-cut-files) says what a damaged or cut
file gets.

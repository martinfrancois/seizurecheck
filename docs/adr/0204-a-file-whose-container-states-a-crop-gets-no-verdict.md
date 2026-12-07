---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A file whose container states a crop gets no verdict

Narrowed by [ADR 0212](0212-the-crop-a-stream-states-is-applied-exactly.md): FFmpeg applies the
crop a stream states exactly also at the left edge, so the left crop of fewer than 64 pixels
below is applied.

## Context and Problem Statement

A container can ask a player to show only part of the stored picture: Matroska with its
`PixelCropTop`, `PixelCropBottom`, `PixelCropLeft` and `PixelCropRight` elements, MP4 and
QuickTime with a clean aperture box (`clap`). seizurecheck analysed the whole stored picture, and
[ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md) said that such a crop is
neither applied nor reported ([issue 17, report the cropping a container
states](https://github.com/martinfrancois/seizurecheck/issues/17)). Both sides are then possible: a
flash only in the hidden border fails although the cropped picture does not show it, and a flash
in the shown part covers a smaller share of the stored picture than of the shown one, so it can
pass the area limit of 25%.

In FFmpeg 9.0.2, the version seizurecheck links, two demuxers read such a crop and hand it on as the
stream's side data `AV_PKT_DATA_FRAME_CROPPING`, four numbers for the top, the bottom, the left
and the right: `libavformat/mov.c` reads the clean aperture (`mov_read_clap`, lines 1289 to
1396) and states no crop when all four are 0 (line 1366), and `libavformat/matroskadec.c` states
the `PixelCrop` elements when the cropped size differs from the stored one (lines 3029 to 3044).
No other demuxer sets it. libavcodec does not apply it: the side data it copies from the stream
to each frame leaves it out (`ff_sd_global_map` in `libavcodec/avcodec.c` lines 57 to 70). Its
own `apply_cropping` covers the crop a codec states, such as an H.264 stream's
`frame_cropping`, which ADR 0081 keeps.

The players do not agree:

| Player | Matroska `PixelCrop` | MP4 clean aperture |
| --- | --- | --- |
| The ffmpeg program | crops (`fftools/ffmpeg_demux.c` lines 1080 to 1092, on by default at line 1457) | crops |
| ffplay | shows the stored picture (`fftools/ffplay.c` reads no crop) | shows the stored picture |
| mpv 0.41.0 | crops, through its own Matroska demuxer (`demux/demux_mkv.c` lines 1712 to 1724, `filters/f_decoder_wrapper.c` lines 615 to 631) | shows the stored picture: its FFmpeg-based demuxer, which opens MP4, reads no crop (`demux/demux_lavf.c`) |

Measured on `container-crop-around-a-flash.mkv` and its MP4 copy, 64 by 32 with 16 columns to
crop on each side: the ffmpeg program 8.1.3 gives 32 by 32 frames from both, ffplay 8.1.3 64 by
32 from both, and mpv 0.41.0 crops the Matroska file to 32 by 32 and shows the MP4 file at 64 by
32.

Which picture does seizurecheck analyse when the container states a crop?

## Decision Drivers

* The analysis judges the picture a viewer sees, and where players differ, seizurecheck takes the
  strict choice ([ADR 0015](0015-four-step-procedure-for-interpretations.md)): it analyses what a
  player shows where the players agree, and refuses a file where they do not.
* A pass must never rest on pictures that a player shows otherwise
  ([ADR 0193](0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md)).
* `VideoInfo` reports what the file asks a player to do with the picture, as it does for the
  rotation and the pixel shape (ADR 0081).

## Considered Options

* No verdict for a file whose container states a crop, with the crop named
* Analyse the cropped picture
* Analyse the stored picture, and report the crop
* Analyse both pictures and give the stricter verdict per rule set

## Decision Outcome

Chosen option: "No verdict for a file whose container states a crop, with the crop named",
because ffplay shows the stored picture of every such file and mpv the cropped one of a Matroska
file, so no picture is the one players show, and neither picture gives the stricter verdict for
every file.

Measured with seizurecheck at 55fcf97 on the fixtures, the cropped picture made with the
ffmpeg program's `crop` filter into lossless FFV1:

| Fixture | Stored picture, 64 by 32 | Cropped picture, 32 by 32 |
| --- | --- | --- |
| `container-crop-over-a-flashing-border.mkv`: the 16 columns at each side flash, the middle is grey | fails all six rule sets | passes all six |
| `container-crop-around-a-flash.mkv`: 14 columns in the middle flash, 22% of the stored picture and 44% of the cropped one | passes ITU-R, Ofcom, ISO and NHK/JBA, fails WCAG and Trace | fails all six |

* `VideoInfo::container_crop` gives the four edges FFmpeg states, in pixels, and `None` for a
  file without a crop. The decoder yields the stored frames, as before.
* The command gives no verdict for a file whose container states a crop, and exits with 2. The
  message names the four edges and says that players differ on whether they crop the picture.
  As with every file that gets no verdict, no report is written, so the JSON schema stays as it
  is.
* No pass turns into a fail or a fail into a pass, so no analysis version changes. A file with a
  crop that got a verdict now gets none, as with the refusal of
  [ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md).
  No file of the real footage and no other fixture states a crop.

### Consequences

* Good, because no verdict rests on a picture that one of the two players does not show.
* Good, because a caller of the library can read the crop and decide for itself.
* Bad, because a file with a crop, such as an encode that hides a black border, gets no verdict
  at all. A copy written by the ffmpeg program, which crops by default, can be checked as the
  cropped picture.
* Bad, because the crop of a codec stays as ADR 0081 left it: FFmpeg applies it, and a left crop
  of fewer than 64 pixels is not applied
  ([issue 199, a left crop of fewer than 64 pixels that an H.264 or HEVC stream states is not
  applied](https://github.com/martinfrancois/seizurecheck/issues/199)).

### Confirmation

`the_crop_a_container_states_is_reported_and_the_frames_keep_their_size` in
`crates/seizurecheck-decode/tests/decode/facts.rs` reads the crop of
`container-crop-over-a-flashing-border.mkv`, `container-crop-around-a-flash.mkv` and
`container-crop-around-a-flash.mp4`, and none for `flashing-border.mkv`, the same packets without
a crop. `a_file_whose_container_states_a_crop_gets_no_verdict` in
`crates/seizurecheck-cli/tests/cli.rs` checks the message and the exit code of the three, and
`the_same_flashing_border_without_a_crop_fails` the verdict of the fourth.
`crates/seizurecheck-decode/tests/fixtures/generate.sh` writes the four fixtures, and
`tests/fixtures/digests.txt` pins them.

## Pros and Cons of the Options

### No verdict for a file whose container states a crop, with the crop named

The decoder reports the crop, and the command refuses the file with a message that names it.

* Good, because it holds for every player the table names.
* Bad, because such a file needs cropping before seizurecheck checks it.

### Analyse the cropped picture

The decoder would cut the frames to the crop, as the ffmpeg program does.

* Good, because it is the picture the ffmpeg program shows, and mpv for a Matroska file.
* Bad, because ffplay shows the whole stored picture of every such file, and mpv of an MP4 file,
  so a flash in the border passes although those players show it.

### Analyse the stored picture, and report the crop

The decoder reports the crop, and the analysis runs on the whole stored picture as before.

* Good, because it is what ffplay shows, and nothing in the analysis changes.
* Bad, because the ffmpeg program and mpv show a Matroska file cropped, so a flash in the shown
  part counts against the larger stored picture and can pass the area limit.

### Analyse both pictures and give the stricter verdict per rule set

The command would analyse the stored and the cropped picture and give each rule set the verdict
that is the stricter of the two.

* Good, because a verdict would hold for both pictures.
* Bad, because it doubles the analysis of such a file and the report would need to say which
  picture each failure is in, a new part of the report contract for a rare file.

## More Information

The FFmpeg source read is tag `n9.0.2`; the mpv source is tag `v0.41.0`. The players are the
Alpine 3.24.4 packages `ffmpeg` and `ffplay` 8.1.3 and `mpv` 0.41.0, with FFmpeg's `showinfo`
filter and mpv's verbose log printing the frame size. The table of verdicts used a cropped copy
that the ffmpeg program wrote with `-apply_cropping none -i <file> -vf crop=32:32:16:0 -c:v
ffv1`. VLC 3.0.21 crops a Matroska file (`modules/demux/mkv/matroska_segment_parse.cpp` lines
497 to 506) and reads no clean aperture in its MP4 demuxer, as mpv does.

Look at this again when FFmpeg's pinned version changes, when ffplay or mpv change how they
treat a crop, or when martinfrancois chooses another reading.

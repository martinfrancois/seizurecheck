# MPEG video samples of FFmpeg's test suite

What psecheck does with every MPEG-1 or MPEG-2 video sample of FFmpeg's test suite (FATE), before
and after
[ADR 0186](../adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-psecheck-reads-itself.md), and
why each sample without a verdict has none. The samples are not part of this repository.

## How the samples were chosen

The suite was listed and fetched with rsync from `fate-suite.ffmpeg.org` on 2026-11-15. `ffprobe`
of FFmpeg 8.1.3 read each of its 2,747 files. 23 files hold a stream that FFmpeg reads as MPEG-2
video, and none holds MPEG-1 video. `ffmpeg -c copy` wrote each video stream as an elementary
stream too, 21 in all, to see the stream apart from its container.

"Before" is `main` at 8f2ff49. "After" is the build of ADR 0186. Both link FFmpeg 9.0.2.

## The samples as they are

| Sample | Before | After | Why no verdict |
| --- | --- | --- | --- |
| `mpeg2/matrixbench_mpeg2.lq1.mpg` | pass | pass | |
| `mpeg2/xdcam8mp2-1s_small.ts` | pass | pass | |
| `mxf/omneon_8.3.0.0_xdcam_startc_footer.mxf` | pass | pass, with 2 B pictures decoded on the word of a closed group | |
| `mpeg2/tcela-6.bits` | refused: a sequence header differs from the first | pass | Before, the display extension of the first sequence header was missing from the decoder configuration, which FFmpeg cuts at the user data before it |
| `ac3/mp3ac325-4864-small.ts` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Zero stuffing in MPEG-2, [issue 98](https://github.com/martinfrancois/psecheck/issues/98) |
| `sub/Closedcaption_rollup.m2v` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Issue 98 |
| `sub/scte20.ts` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Issue 98 |
| `mpeg2/sony-ct3.bs` | damaged: end mismatch | not read: field picture | Field pictures, [issue 104](https://github.com/martinfrancois/psecheck/issues/104) |
| `mpeg2/t.mpg` | damaged: an audio frame header is missing | not read: field picture | Issue 104. The audio error of the Before column no longer ends the decoding, [issue 134](https://github.com/martinfrancois/psecheck/issues/134) and ADR 0191 |
| `mpeg2/mpeg2_field_encoding.ts` | damaged: invalid frame dimensions | not read: the stream starts in the middle of a picture | A recording cut out of a longer stream, [issue 133](https://github.com/martinfrancois/psecheck/issues/133). It has field pictures too |
| `pcm-dvd/coolitnow-partial.vob` | damaged: invalid frame dimensions | not read: the stream starts in the middle of a picture | Issue 133 |
| `probe-format/roundup997` | damaged: an audio frame header is missing | not read: the stream starts in the middle of a picture | Issue 133. The audio error no longer ends the decoding, issue 134 |
| `mpegts/pmtchange.ts` | damaged: invalid frame dimensions | not read: the stream starts before its first sequence header | Issue 133 |
| `probe-format/roundup1414` | damaged: the container marks a packet as corrupt | the same | The sample is cut inside its last picture |
| `mpeg2/hhi_burst_422_short.bits` | damaged: end mismatch | not read: an intra DC precision of 11 bits | Outside the set until a sample shows FFmpeg's pictures right, [issue 135](https://github.com/martinfrancois/psecheck/issues/135). It has zero stuffing too |
| `vcr2/VCR2test.avi` | damaged: end mismatch | not read: the container marks the video with the code VCR2 | ATI VCR2, which has no sequence header and is not MPEG-2 video. FFmpeg decodes it another way than the standards say |
| `mxf/Sony-00001.mxf` | damaged: FFmpeg's MXF reader cannot size the last packet | the same | The sample is the start of a longer file |
| `mpeg2/dvd_single_frame.vob`, `mpeg2/dvd_still_frame.vob` | no verdict: one picture | the same | A still image gets no verdict |
| `sub/dvbsubtest_filter.ts` | no verdict: the video stream holds no frame | the same | |
| `ea-mpc/THX_logo.mpc`, `pva/PVA_test-partial.pva`, `wtv/law-and-order-partial.wtv` | cannot open | the same | psecheck does not read these containers |

4 of the 23 files get a verdict, one more than before. Of the 19 others, 3 wait for issue 98, 2
for issue 104 and 4 for issue 133, 1 has a header value outside the set, 1 is not MPEG-2 video, 2
are cut or partial samples that FFmpeg's demuxers report, 3 have no pictures to compare, and 3
are in containers psecheck does not read.

## The elementary streams

The elementary streams give the same results where the container plays no part, and these others:

| Stream of | After | Why |
| --- | --- | --- |
| `mxf/Sony-00001.mxf` | pass | The MXF reader's error is gone. Sony IMX, 4:2:2, `low_delay`, one slice for each macroblock |
| `probe-format/roundup1414` | damaged: the last macroblock row of a picture has no slice | The sample is cut inside its last picture |
| `probe-format/roundup997`, `pva/PVA_test-partial.pva` | not read: zero bytes not shown to be stuffing | Issue 98 |
| `ea-mpc/THX_logo.mpc`, `pcm-dvd/coolitnow-partial.vob`, `wtv/law-and-order-partial.wtv` | damaged: end mismatch with 14 to 22 zero bits left | 1 or 2 zero bytes of stuffing, fewer than psecheck judges itself, and FFmpeg refuses them. Issue 98 |
| `vcr2/VCR2test.avi` | cannot open | No sequence header |

## The pictures against a second decoder

For each stream with a verdict, the luma psecheck decoded was compared with the luma of
libmpeg2 0.5.1 (`mpeg2dec -o pgmpipe`), frame by frame in the order they are shown. The two
decoders use different inverse transforms, so a pair of frames differs by a rounding step in
some pixels. The difference is the mean absolute difference of a frame pair, of 255. `mpeg2dec`
does not write the last two frames of a stream that has no sequence end code.

| Stream | Frames of psecheck | Pairs compared | Mean difference | Largest of any pair |
| --- | --- | --- | --- | --- |
| `mpeg2/matrixbench_mpeg2.lq1.mpg` | 25 | 23 | 0.024 | 0.044 |
| `mpeg2/tcela-6.bits` | 4 | 4 | 0.031 | 0.040 |
| `mpeg2/xdcam8mp2-1s_small.ts` | 18 | 16 | 0.047 | 0.089 |
| `mxf/omneon_8.3.0.0_xdcam_startc_footer.mxf` | 18 | 16 | 0.026 | 0.041 |
| `mxf/Sony-00001.mxf` | 4 | 3 | 0.016 | 0.017 |

The first two frames of the `omneon` stream are the B pictures decoded on the word of a closed
group. They differ from libmpeg2's by 0.02 each, like the frames after them, so the mark is true
in this sample.

`mpeg2/tcela-6.bits` is a conformance stream with concealment motion vectors and one slice for
each macroblock.

## With the stuffing rule of ADR 0183

[ADR 0183](../adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)
takes zero bytes after the last slice of a picture for stuffing where the pictures shown around
them are numbered without a gap, and no longer runs FFmpeg with the error detection `bitstream`.
Measured on 2026-11-16 against `main` at 237da41, the build of ADR 0186. 5 of the 23 files get a
verdict now. These rows changed:

| Sample | With ADR 0186 | With ADR 0183 | Why |
| --- | --- | --- | --- |
| `sub/scte20.ts` | not read: zero bytes not shown to be stuffing | pass | Its pictures end in up to 3 zero bytes, fewer than an element of a stream has |
| `ac3/mp3ac325-4864-small.ts` | not read: zero bytes not shown to be stuffing | damaged at frame 11: the picture is cut short | The sample stops inside its last picture |
| `sub/Closedcaption_rollup.m2v` | not read: zero bytes not shown to be stuffing, at frame 1 | the same, at frame 134 | Its pictures end in up to 183 zero bytes, which are read as stuffing now. The recording stops after the first B picture of its last group and ends in 36 zero bytes, so the picture numbers end with a gap. [Issue 133](https://github.com/martinfrancois/psecheck/issues/133) |

The elementary streams:

| Stream of | With ADR 0186 | With ADR 0183 | Why |
| --- | --- | --- | --- |
| `probe-format/roundup997` | not read: zero bytes not shown to be stuffing | not read: 4 or more zero bytes follow a picture coding extension | 6 zero bytes follow each of its 5 picture coding extensions. [Issue 151](https://github.com/martinfrancois/psecheck/issues/151) |
| `pva/PVA_test-partial.pva` | not read: zero bytes not shown to be stuffing | damaged at frame 36: the picture is cut short | A partial sample |
| `pcm-dvd/coolitnow-partial.vob`, `wtv/law-and-order-partial.wtv` | damaged: end mismatch | damaged at frames 16 and 39: the picture is cut short | Partial samples. Their 1 or 2 zero bytes of stuffing are read now |
| `ea-mpc/THX_logo.mpc` | damaged: end mismatch | no verdict: unsupported matrix fcc | Its stuffing is read now. The stream names the FCC colour matrix, which psecheck does not convert |

psecheck decodes 202 frames of `sub/scte20.ts`. Against libmpeg2 0.5.1, 200 frame pairs differ
by 0.053 of 255 on average and by 0.095 at most. The stream starts with an open group, and
FFmpeg leaves out the two B pictures before its first I picture, which libmpeg2 writes.

No sample goes through the proof whole: the pictures of `sub/scte20.ts` end in too few zero
bytes to need it. `sub/Closedcaption_rollup.m2v` goes through it once its last group is taken
off, in which the recording stops: its first 1,544,797 bytes, 9 groups with drop-frame time
codes, pass every rule set with the zero bytes after 134 pictures read as stuffing. psecheck
decodes 133 frames of them, and 131 frame pairs differ from libmpeg2's by 0.030 of 255 on
average and by 0.065 at most.

Three samples have 4 or more zero bytes between two slices of a picture: `mpeg2/sony-ct3.bs` in
runs of up to 11 bytes, `wtv/law-and-order-partial.wtv` up to 7 and `vcr2/VCR2test.avi` up
to 4. All are fewer than the 17 bytes the headers of an MPEG-2 picture take, so ADR 0183 reads
them as stuffing. None of the three gets a verdict, for the reasons in the tables above. No
sample has 4 or more zero bytes after user data.

Of the 18 files without a verdict, 5 wait for issue 133 (4 start inside a sequence and 1 stops
between two pictures), 2 for issue 104, 1 has a header value outside the set, 1 is not MPEG-2
video, 3 are cut or partial samples, 3 have no pictures to compare, and 3 are in containers
psecheck does not read.

# MPEG video samples of FFmpeg's test suite

What seizurecheck does with every MPEG-1 or MPEG-2 video sample of FFmpeg's test suite (FATE), before
and after
[ADR 0186](../adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md), and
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
| `ac3/mp3ac325-4864-small.ts` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Zero stuffing in MPEG-2, [issue 98](https://github.com/martinfrancois/seizurecheck/issues/98) |
| `sub/Closedcaption_rollup.m2v` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Issue 98 |
| `sub/scte20.ts` | damaged: end mismatch | not read: zero bytes not shown to be stuffing | Issue 98 |
| `mpeg2/sony-ct3.bs` | damaged: end mismatch | not read: field picture | Field pictures, [issue 104](https://github.com/martinfrancois/seizurecheck/issues/104) |
| `mpeg2/t.mpg` | damaged: an audio frame header is missing | not read: field picture | Issue 104. The audio error of the Before column no longer ends the decoding, [issue 134](https://github.com/martinfrancois/seizurecheck/issues/134) and ADR 0191 |
| `mpeg2/mpeg2_field_encoding.ts` | damaged: invalid frame dimensions | not read: the stream starts in the middle of a picture | A recording cut out of a longer stream, [issue 133](https://github.com/martinfrancois/seizurecheck/issues/133). It has field pictures too |
| `pcm-dvd/coolitnow-partial.vob` | damaged: invalid frame dimensions | not read: the stream starts in the middle of a picture | Issue 133 |
| `probe-format/roundup997` | damaged: an audio frame header is missing | not read: the stream starts in the middle of a picture | Issue 133. The audio error no longer ends the decoding, issue 134 |
| `mpegts/pmtchange.ts` | damaged: invalid frame dimensions | not read: the stream starts before its first sequence header | Issue 133 |
| `probe-format/roundup1414` | damaged: the container marks a packet as corrupt | the same | The sample is cut inside its last picture |
| `mpeg2/hhi_burst_422_short.bits` | damaged: end mismatch | not read: an intra DC precision of 11 bits | Outside the set until a sample shows FFmpeg's pictures right, [issue 135](https://github.com/martinfrancois/seizurecheck/issues/135). It has zero stuffing too |
| `vcr2/VCR2test.avi` | damaged: end mismatch | not read: the container marks the video with the code VCR2 | ATI VCR2, which has no sequence header and is not MPEG-2 video. FFmpeg decodes it another way than the standards say |
| `mxf/Sony-00001.mxf` | damaged: FFmpeg's MXF reader cannot size the last packet | the same | The sample is the start of a longer file |
| `mpeg2/dvd_single_frame.vob`, `mpeg2/dvd_still_frame.vob` | no verdict: one picture | the same | A still image gets no verdict |
| `sub/dvbsubtest_filter.ts` | no verdict: the video stream holds no frame | the same | |
| `ea-mpc/THX_logo.mpc`, `pva/PVA_test-partial.pva`, `wtv/law-and-order-partial.wtv` | cannot open | the same | seizurecheck does not read these containers |

4 of the 23 files get a verdict, one more than before. Of the 19 others, 3 wait for issue 98, 2
for issue 104 and 4 for issue 133, 1 has a header value outside the set, 1 is not MPEG-2 video, 2
are cut samples that FFmpeg's demuxers report, 3 have no pictures to compare, and 3
are in containers seizurecheck does not read.

## The elementary streams

The elementary streams give the same results where the container plays no part, and these others:

| Stream of | After | Why |
| --- | --- | --- |
| `mxf/Sony-00001.mxf` | pass | The MXF reader's error is gone. Sony IMX, 4:2:2, `low_delay`, one slice for each macroblock |
| `probe-format/roundup1414` | damaged: the last macroblock row of a picture has no slice | The sample is cut inside its last picture |
| `probe-format/roundup997`, `pva/PVA_test-partial.pva` | not read: zero bytes not shown to be stuffing | Issue 98 |
| `ea-mpc/THX_logo.mpc`, `pcm-dvd/coolitnow-partial.vob`, `wtv/law-and-order-partial.wtv` | damaged: end mismatch with 14 to 22 zero bits left | 1 or 2 zero bytes of stuffing, fewer than seizurecheck judges itself, and FFmpeg refuses them. Issue 98 |
| `vcr2/VCR2test.avi` | cannot open | No sequence header |

## The pictures against a second decoder

For each stream with a verdict, the luma seizurecheck decoded was compared with the luma of
libmpeg2 0.5.1 (`mpeg2dec -o pgmpipe`), frame by frame in the order they are shown. The two
decoders use different inverse transforms, so a pair of frames differs by a rounding step in
some pixels. The difference is the mean absolute difference of a frame pair, of 255. `mpeg2dec`
does not write the last two frames of a stream that has no sequence end code.

| Stream | Frames of seizurecheck | Pairs compared | Mean difference | Largest of any pair |
| --- | --- | --- | --- | --- |
| `mpeg2/matrixbench_mpeg2.lq1.mpg` | 25 | 23 | 0.024 | 0.044 |
| `mpeg2/tcela-6.bits` | 4 | 4 | 0.031 | 0.040 |
| `mpeg2/xdcam8mp2-1s_small.ts` | 18 | 16 | 0.047 | 0.089 |
| `mxf/omneon_8.3.0.0_xdcam_startc_footer.mxf` | 18 | 16 | 0.026 | 0.041 |
| `mxf/Sony-00001.mxf` | 4 | 3 | 0.016 | 0.017 |

The first two frames of the `omneon` stream are the B pictures decoded on the word of a closed
group. They differ from libmpeg2's by 0.02 each, like the frames after them, so the mark is true
in this sample. Since
[ADR 0299](../adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md)
seizurecheck checks the mark itself: on 2026-11-30 FFmpeg exported no motion vector from the picture
before for either B picture, and the sample passed under every rule set with no interpretation
about the mark.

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
| `sub/Closedcaption_rollup.m2v` | not read: zero bytes not shown to be stuffing, at frame 1 | the same, at frame 134 | Its pictures end in up to 183 zero bytes, which are read as stuffing now. The recording stops after the first B picture of its last group and ends in 36 zero bytes, so the picture numbers end with a gap. [Issue 133](https://github.com/martinfrancois/seizurecheck/issues/133) |

The elementary streams:

| Stream of | With ADR 0186 | With ADR 0183 | Why |
| --- | --- | --- | --- |
| `probe-format/roundup997` | not read: zero bytes not shown to be stuffing | not read: 4 or more zero bytes follow a picture coding extension | 6 zero bytes follow each of its 5 picture coding extensions. [Issue 151](https://github.com/martinfrancois/seizurecheck/issues/151) |
| `pva/PVA_test-partial.pva` | not read: zero bytes not shown to be stuffing | damaged at frame 36: the picture is cut short | A cut sample |
| `pcm-dvd/coolitnow-partial.vob`, `wtv/law-and-order-partial.wtv` | damaged: end mismatch | damaged at frames 16 and 39: the picture is cut short | Cut samples. Their 1 or 2 zero bytes of stuffing are read now |
| `ea-mpc/THX_logo.mpc` | damaged: end mismatch | no verdict: unsupported matrix fcc | Its stuffing is read now. The stream names the FCC colour matrix, which seizurecheck does not convert |

seizurecheck decodes 202 frames of `sub/scte20.ts`. Against libmpeg2 0.5.1, 200 frame pairs differ
by 0.053 of 255 on average and by 0.095 at most. The stream starts with an open group, and
FFmpeg leaves out the two B pictures before its first I picture, which libmpeg2 writes.

No sample goes through the proof whole: the pictures of `sub/scte20.ts` end in too few zero
bytes to need it. `sub/Closedcaption_rollup.m2v` goes through it once its last group is taken
off, in which the recording stops: its first 1,544,797 bytes, 9 groups with drop-frame time
codes, pass every rule set with the zero bytes after 134 pictures read as stuffing. seizurecheck
decodes 133 frames of them, and 131 frame pairs differ from libmpeg2's by 0.030 of 255 on
average and by 0.065 at most.

Three samples have 4 or more zero bytes between two slices of a picture: `mpeg2/sony-ct3.bs` in
runs of up to 11 bytes, `wtv/law-and-order-partial.wtv` up to 7 and `vcr2/VCR2test.avi` up
to 4. All are fewer than the 17 bytes the headers of an MPEG-2 picture take, so ADR 0183 reads
them as stuffing. None of the three gets a verdict, for the reasons in the tables above. No
sample has 4 or more zero bytes after user data.

Of the 18 files without a verdict, 5 wait for issue 133 (4 start inside a sequence and 1 stops
between two pictures), 2 for issue 104, 1 has a header value outside the set, 1 is not MPEG-2
video, 3 are cut samples, 3 have no pictures to compare, and 3 are in containers
seizurecheck does not read.

## With the cut recordings of ADR 0198

[ADR 0198](../adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md)
reads a stream that starts inside a sequence from its first sequence header on, leaves out a
last picture that stops before its last macroblock row, and takes the zero bytes of a stream's
last packet for its end. Measured on 2026-11-16 against `main` at 85cde20, the build of
ADR 0183. 8 of the 23 files get a verdict now. These rows changed:

| Sample | With ADR 0183 | With ADR 0198 | Why |
| --- | --- | --- | --- |
| `pcm-dvd/coolitnow-partial.vob` | not read: the stream starts in the middle of a picture | pass | The 10 packets before its first sequence header and its last picture are left out |
| `ac3/mp3ac325-4864-small.ts` | damaged at frame 11: the picture is cut short | pass | Its last picture is left out. FFmpeg leaves out the 2 B pictures before its first I picture, which the report now counts |
| `sub/Closedcaption_rollup.m2v` | not read: zero bytes not shown to be stuffing, at frame 134 | pass | The recording stops between two pictures of its last group, after zero bytes. The report counts 2 B pictures left out at the start |
| `sub/scte20.ts` | pass | pass, with 2 B pictures counted as left out | It starts with an open group |
| `mpeg2/mpeg2_field_encoding.ts` | not read: the stream starts in the middle of a picture | not read: field picture, at byte 184804 | The start is read now. Field pictures, [issue 104](https://github.com/martinfrancois/seizurecheck/issues/104) |
| `probe-format/roundup997` | not read: the stream starts in the middle of a picture | not read: 4 or more zero bytes follow a picture coding extension, at byte 1206 | The start is read now. [Issue 151](https://github.com/martinfrancois/seizurecheck/issues/151) |

Two samples that are cut keep their message. The video of `mpegts/pmtchange.ts` has 3 packets
and no sequence header at all, so nothing in it can be decoded. `probe-format/roundup1414` stops
inside a packet of its elementary stream that states its length. FFmpeg's reader marks the
picture before the cut one as corrupt, and seizurecheck refuses the file for the mark.
[Issue 175](https://github.com/martinfrancois/seizurecheck/issues/175) has the case.

And of the elementary streams:

| Stream of | With ADR 0183 | With ADR 0198 | Why |
| --- | --- | --- | --- |
| `probe-format/roundup1414` | damaged at frame 78: the picture is cut short | pass | Its last picture is left out. The stream has no corrupt mark outside its container |
| `pva/PVA_test-partial.pva`, `pcm-dvd/coolitnow-partial.vob`, `wtv/law-and-order-partial.wtv` | damaged at frames 36, 16 and 39: the picture is cut short | pass | The last picture of each is left out |
| `ac3/mp3ac325-4864-small.ts`, `sub/Closedcaption_rollup.m2v` | as their files | pass | As their files |

The frames seizurecheck analyses of each stream that gained a verdict, against libmpeg2 0.5.1 as in
"The pictures against a second decoder". libmpeg2 starts at the first sequence header too. It
writes the B pictures before the first I picture, which FFmpeg leaves out, so seizurecheck's first
frame is compared with libmpeg2's third where the report counts 2 such pictures.

| Stream | Frames of seizurecheck | Pairs compared | Mean difference | Largest of any pair |
| --- | --- | --- | --- | --- |
| `pcm-dvd/coolitnow-partial.vob` | 16 | 15 | 0.039 | 0.061 |
| `ac3/mp3ac325-4864-small.ts` | 12 | 11 | 0.022 | 0.028 |
| `sub/Closedcaption_rollup.m2v` | 135 | 133 | 0.030 | 0.065 |
| `probe-format/roundup1414`, elementary stream | 78 | 77 | 0.011 | 0.042 |
| `pva/PVA_test-partial.pva`, elementary stream | 36 | 35 | 0.047 | 0.075 |
| `wtv/law-and-order-partial.wtv`, elementary stream | 40 | 39 | 0.033 | 0.054 |

Of the 15 files without a verdict, 3 wait for issue 104 and 1 for issue 151, 1 has a header
value outside the set, 1 is not MPEG-2 video, 3 are cut samples (issue 175 has one of
them), 3 have no pictures to compare, and 3 are in containers seizurecheck does not read.

## With the field pictures of ADR 0307

[ADR 0307](../adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md)
reads a frame coded as two field pictures when one packet holds both. Measured on 2026-11-30
against `main` at c1997d1, with the FFmpeg build that follows the macroblocks of field pictures.
Four samples have field pictures. One gets a verdict now, and each of the other three has
another reason:

| Sample | Before | With ADR 0307 | Why |
| --- | --- | --- | --- |
| `mpeg2/sony-ct3.bs` | not read: field picture | pass | 7 frames: 3 of two field pictures between 4 frame pictures |
| `mpeg2/t.mpg` | not read: field picture | not read: a packet holds one field picture of a frame, at frame 352 | 351 frames of two field pictures are read. A sequence end code stands between the two field pictures of the last frame, so FFmpeg's parser puts each in a packet of its own |
| `mpeg2/mpeg2_field_encoding.ts` | not read: field picture, at byte 184804 | not read: 4 or more zero bytes follow a picture header, at byte 184804 | 7 zero bytes stand between the picture header and the picture coding extension of 59 of its 62 pictures. ADR 0183 puts them outside the set |
| `mpeg2/hhi_burst_422_short.bits` | not read: an intra DC precision of 11 bits | the same | [Issue 135](https://github.com/martinfrancois/seizurecheck/issues/135) |

The frames seizurecheck analyses, against the `ffmpeg` program 8.1.3, libmpeg2 0.5.1 and the decoder
of the MPEG Software Simulation Group, as the mean difference of a frame of 255:

| Stream | Frames of seizurecheck | FFmpeg 8.1.3 | libmpeg2, largest of any frame | Reference decoder, largest of any frame |
| --- | --- | --- | --- | --- |
| `mpeg2/sony-ct3.bs` | 7 | every sample equal | 0.029 | 0.009 |
| `mpeg2/t.mpg`, its first 351 frames | 351 | every sample equal | 0.069 | 0.013 |

The decoders do not agree on the last frame of `mpeg2/t.mpg`: FFmpeg shows 353 frames, libmpeg2
352 and the reference decoder 351. seizurecheck refuses the file there.

Of the 14 files without a verdict, 1 has a sequence end code between two field pictures, 2 have
4 or more zero bytes after a header or an extension (issue 151 has one of them), 1 has a header
value outside the set, 1 is not MPEG-2 video, 3 are cut samples (issue 175 has one of them), 3
have no pictures to compare, and 3 are in containers seizurecheck does not read.


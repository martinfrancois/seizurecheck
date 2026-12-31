# Decoder fixtures

`media/` holds the small files that the tests of `seizurecheck-decode` decode: 16 by 8 or 64 by 32
pixels for most, three or nine frames, a few kilobytes each. `digests.txt` pins what each one
decodes to.

## Where the files come from

`apng-cicp-and-gama.apng` and `apng-display-p3-and-gama.apng` add a colour description to
`apng-gama-of-1-over-2.2.apng`. All three frames keep the sRGB curve and the primaries
from the header, BT.709 for `cICP` and Display P3 for `iCCP`. The latter profile bears
the name sRGB, as does the linear profile in `unproven-scrgb-and-gama.apng`. The decoder
refuses the linear profile. It also refuses `unproven-short-cicp-and-profile.apng`, which
omits the range byte of the `cICP` chunk before the Display P3 profile.

`damaged-missing-frame-after-unused-pps.h264` adds PPS 1 before packet 4 of the
existing missing-frame fixture. No slice names it. The original 3-to-5 gap must still be
refused after four decoded frames. `h264-unused-pps.h264` adds the same complete PPS to
`h264-no-timestamps.h264`; every frame and timestamp must equal the original nine-frame file.
The generator states the exact nine inserted bytes. All original bytes remain unchanged.

`damaged-missing-frame-before-number-0.h264` and `damaged-missing-frame-before-number-1.h264` are
streams of 20 and 36 frames whose numbers start again at 0 after 15. The first lacks the frame with the
number 15, the second the one with the number 0 after it. The second has B pictures, so its order counts
are stated.

`mpeg2-long.mxf` repeats the generated source to make 48 frames. Its copy
`damaged-mxf-cut-in-fill.mxf` ends in padding after the ninth item, before the stated footer.
`mxf-unstated-footer.mxf` clears only the header's footer offset in the three-frame MXF.
These fixtures check the independent footer bound and the unstated-length note.

`unproven-dolby-vision-profile-5.mp4` and `dolby-vision-profile-8-hdr10.mp4` are lossless streams
of x265 with a Dolby Vision configuration box put into the sample entry: `dvcC` with profile 5
and a base layer compatible with nothing, and `dvvC` with profile 8 and a base layer that is
HDR10. The encoders write no Dolby Vision, so the pictures are the test picture and the streams
carry no Dolby Vision metadata. The two `.mkv` files are copies by the ffmpeg program, which
states the configuration in a block addition mapping. Three more MP4 files are refused each for
another reason: profile 8 with a base layer compatible with nothing, profile 5 with an HDR10
base layer, and profile 8 without a base layer in the stream.

`unproven-dolby-vision-profile-5.hevc` and `dolby-vision-profile-8-hdr10.hevc` keep the
lossless pictures of the two MP4 files in bare HEVC. The first states full range. Only the
last picture of each carries a synthetic Dolby Vision unit, written by `generate.sh` under
the same Apache-2.0 licence as the pictures. The two headers give FFmpeg the profile and
full-range fields 0 and 1 for profile 5, 1 and 0 for profile 8. A check of only the first
picture would miss the profile 5 refusal.

`two-video-streams-the-larger-one-flashes.mov` holds two Motion JPEG streams of the default disposition: a
black and white flash of 128 by 64 pixels and gray pictures of 64 by 32. FFmpeg picks the first for its
bit rate, which it knows only after it read ahead. `cover-art-larger-than-the-video.mp4` has a video of 64
by 32 pixels and an attached PNG picture of 256 by 128. `vc2.mkv` and `vc2.ts` hold the same three
VC-2 pictures of 128 by 64, whose decoder in FFmpeg does not name a size that is above its limit. The
transport stream does not state the size either. `h264-grows-to-4096-by-2176.h264` has 15 gray pictures of
128 by 68 pixels before 15 larger ones.

`dolby-vision-profile-7-in-two-tracks.mp4` has two video tracks: the first states a base layer
and holds the test picture, the second states an enhancement layer alone and holds a grey one.
Two Matroska files hold the same two pictures. The track of the grey one has a configuration
that states an enhancement layer and a base layer in the stream, as enhancement layer tracks in
Matroska files often do, and the other track has none: the track with the configuration comes
first in `unproven-dolby-vision-enhancement-layer-track-first.mkv`, which is refused, and second
in `dolby-vision-profile-7-base-layer-track-first.mkv`. `dolby-vision-profile-7-in-one-track.mkv`
has that configuration on its one track. In
`unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer.mkv` the first track
states no base layer, and the file is refused for that. No track holds a coded enhancement layer.

`ffv1-unsupported-primaries.mkv` retains its original name and bytes. It now decodes with
P3-D65 primaries, SDR video transfer, BT.709 matrix and narrow range. Its literal
photometry assertions and source-sample comparison check the former refusal.

The original `ffv1-unsupported-matrix.mkv` keeps its historical name and bytes but now decodes
as equal-depth YCgCo with BT.709 primaries and SDR transfer in narrow range. The generated
`ffv1-ycgco-full.mkv` uses P3-D65 primaries and sRGB transfer in full range. Both preserve their
raw source samples. `ffv1-ycgco-video.mkv` supplies three frames for command report coverage. `ffv1-ycgco-no-primaries.mkv` remains refused for absent primaries, and the
separate `ffv1-unsupported-ictcp.mkv` keeps coverage of unsupported matrix tags. ADR 0275 records
the equal-depth conversion and metadata requirements.

The three `ffv1-dci-p3-` files encode three 16-by-8 pictures at 25 Hz with SMPTE431
cinema-white P3 primaries and the BT.709 matrix. `sdr` uses 8-bit 4:2:0 SDR video
in narrow range; `pq` uses 8-bit 4:4:4 PQ in full range; `hlg` uses 8-bit 4:2:0 HLG
in narrow range. They use the same generated pattern and Apache-2.0 licence below.
The decoder preserves every source sample and all four tags, including HLG.
Analysis accepts SDR and PQ but refuses the cinema-white P3/HLG display combination.
The command tests require that refusal to leave no verdict or fresh JSON/HTML report.

Their digest rows serialize the generated raw samples, expected frame descriptions,
and timestamps 0, 40 and 80 with time base 1/1000. An independent calculation first
reproduced the two FCC control digests and the three-frame YCgCo control digest.
The literal RGB expectations use the BT.709 inverse with exact rational arithmetic,
scaling narrow-range chroma by 219/224 and rounding the final components once.
Decoded SDR and PQ luminance literals use a separate 60-digit Decimal evaluation of
BT.1886 at 200 cd/m2 and ST 2084 at 10000 cd/m2, with the independently derived
native-white weights [13729,47291,4516]/65536. These checks cover the stated display
models, metadata and sample conversion, not a cinema projector's rendering or an
HLG display model.

The three `ffv1-fcc-` files use the same generated source with FCC matrix code 4.
`narrow` states BT.470BG primaries and transfer, `full` states P3-D65 primaries and sRGB
transfer, and `no-primaries` omits primaries and must be refused. The accepted files check
independent colour tags, literal RGB and luminance, and source-sample preservation.

Every file is generated by [generate.sh](generate.sh), from a picture sequence that this
repository's own code renders, `tests/support/pattern.rs`, or, where a test needs motion, a size
after compression or a plain colour, from a source filter of the fixed FFmpeg (`testsrc`,
`testsrc2`, `color`, `sine`, `anullsrc`), such as `apng-frames-of-two-chunks.apng`, whose frames
must not fit one data chunk, or as bytes written by hand in the script. No file contains
footage, or a picture or sound from anywhere else.

- Licence: Apache-2.0, like the rest of seizurecheck. The copyright is the one in `NOTICE` at the
  repository root. The embedded Display P3 and scRGB profiles are CC0 1.0 Universal. The
  [CLI fixtures](../../../seizurecheck-cli/tests/support/icc/README.md) give their source,
  licence and digests.
- The H.264 files carry a line of text that the x264 encoder writes into every stream it makes,
  with its version and settings. It describes the encoder and is not content. The HEVC files
  leave out the same text of the x265 encoder (`info=0`), because it also names the processor
  features of the machine that ran the script, which would make the bytes differ between
  machines. The Xvid file carries the encoder's name and build number, `XviD0069`.

The script turns off the worker pool of x265, except for the ASF files, which use a pool of one
worker. A pool changes which B pictures x265 chooses, and Docker and Podman differ in whether x265
starts one ([ADR 0480](../../../../docs/adr/0480-x265-encodes-the-fixtures-without-a-worker-pool.md)).
It also names the instructions that x264 may use, because x264 can write other bytes when it uses others
([ADR 0627](../../../../docs/adr/0627-x264-encodes-the-fixtures-with-the-same-instructions-everywhere.md)). The script
therefore needs a processor with AVX2.

`hevc-b-pictures.hevc` holds 24 pictures. The 20 packets that
`cut-after-a-picture-shown-later.hevc` keeps of it include picture 21 but not pictures 18 and
20, counting from zero. That is the gap of two pictures its test expects.

The script is the record of how each file was made: it holds every FFmpeg command line. It runs a
fixed FFmpeg in a container, because the FFmpeg that seizurecheck links has no encoder, and a fixed
GStreamer for `asfmux-packet-length-without-its-padding.asf` and
`flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv`, files of its ASF and FLV writers.
Alpine's FFmpeg has no VVC encoder, so the VVC stream comes from the pinned image of
[static-ffmpeg](https://github.com/wader/static-ffmpeg).
The script pins the Alpine Linux image by digest and installs exact revisions of Bash, FFmpeg,
GStreamer and libfaketime from Alpine's `main` and `community` repositories. Alpine supplies their
dependencies. The decoder example also needs seizurecheck's own FFmpeg libraries, which
`cargo xtask fetch-ffmpeg` downloads and verifies before the example builds.

The script works in three steps.

1. `examples/fixture_sources.rs` renders the picture sequence to raw files, one per pixel format
   of the table in `tests/support/rawformat.rs`.
2. FFmpeg encodes them: raw video in NUT for each pixel format, the lossless codecs, the lossy
   codecs, one file for every other container the decoder opens, the colour tag, timing,
   geometry and stream cases, the animated images and the single pictures.
3. The script damages copies of some files, by cutting them off, changing one byte, removing a
   transport packet or a frame or emptying a packet, and adds files that are no video at all.
   The two files whose names start with `unnoticed-` are damaged in a way the decoder cannot
   notice, and their tests pin that. The six `damaged-cut-at-a-frame-boundary` files are
   complete AVI, IVF, FLV, ASF, Ogg and NUT files cut where the packet with the third frame
   starts, and their containers show the cut. `wmv2-small-packets.asf` is encoded as `wmv2.asf`
   and stored in ASF packets of 200 bytes. The five `unstated-length-written-to-a-pipe` files
   are what FFmpeg writes to a pipe, which states no length. `damaged-data-av1.ivf` is `av1.ivf`
   with one byte of its second frame inverted, which dav1d decodes to another picture and finds
   only in strict mode. `asfmux-packet-length-without-its-padding.asf` is undamaged: GStreamer's
   `asfmux` writes the length of its one data packet without the padding, and FFmpeg reads 2 of
   its 3 frames. Its random file ID and its creation date are zeroed.
   `flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv` is undamaged: GStreamer's
   `flvmux` pads its metadata with a string of 2,236 spaces, longer than FFmpeg's reader takes,
   and states the size of the file. `flvmux` writes its creation date as text, which is one byte
   shorter on days 1 to 9 of a month, so the script runs it with the clock set to 18 November
   2026 through libfaketime, then zeroes the date.
   `damaged-flvmux-cut-at-a-frame-boundary.flv` is that file cut where the tag of the third frame
   starts. `written-without-an-index.nut` is undamaged and written with `-write_index 0`, which
   leaves it the same as a NUT file cut at a packet boundary, and it is refused.
   `written-to-a-pipe-and-cut-in-the-second-frame.asf` is what FFmpeg writes to a pipe in packets of
   200 bytes, cut before its last packet, in its second frame, of which the file holds the start.
   `damaged-gif-without-its-trailer.gif` is `gif-transparent.gif` without its last byte, the
   trailer; the two `damaged-gif-cut-` files are cut before the graphic control extension of
   its last image and halfway through that image. `apng-frames-of-two-chunks.apng` holds three
   frames whose data FFmpeg's encoder splits into two chunks each. The four `damaged-apng-cut-`
   files are that file cut before the `fcTL` chunk of its last frame, before the second data
   chunk of that frame, 100 bytes into that chunk, and 1 byte before its end, inside the CRC of
   its `IEND` chunk. `damaged-apng-with-a-data-chunk-named-iend.apng` is that file with
   the type of the second data chunk of its last frame changed to `IEND`, and
   `damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng` is that file with an
   empty chunk named `IEND`, whose CRC is four zero bytes, before the `fcTL` chunk of its last
   frame.
   `damaged-apng-without-its-end.apng` is `apng-delays-of-a-thirtieth.apng` without its `IEND`
   chunk. `damaged-webp-cut-between-two-frames.webp` is `untagged-flash-lossless.webp` cut after
   the second of its 20 frames, at byte 152. `damaged-webp-frames-after-its-stated-end.webp` is
   the whole file with a header that states 152 bytes, and `webp-text-after-its-stated-end.webp`
   the whole file with a line of text after it, which is undamaged.
   `damaged-webp-bytes-after-its-stated-end.webp` has 16 bytes of the value 255 after it.
   `fragmented.mp4` holds three fragments of three frames, with audio after the video in each.
   Its cuts after one or two complete fragments still decode and get the unstated-length note.
   The cut in the second fragment's audio and the two wrong sizes of its media data box get a
   damage error, as do copies whose movie box extends past EOF or whose movie extends box
   exceeds its parent. The other copies exercise an EOF-sized box and a movie with a 440 ms
   total duration and an extended-size box. The latter and its cut after the second fragment
   have the same movie duration and both get the unstated-length note.
   `h264-starts-without-idr.h264` is undamaged: it is the second half of a stream, and it must
   decode although its first picture is no IDR picture.
   The files whose names start with `times-` have frame times that repeat, step back or jump,
   rewritten with FFmpeg's `setts` bitstream filter or made by joining segments.
   `times-step-back-after-key-frames.mp4`, `times-repeat-at-a-key-frame.mp4` and
   `times-near-repeat-before-a-key-frame.mp4` come from one file with different faults, and all
   three pin its digest: the decoder gives each frame its time back.
   `times-early-frame-after-a-near-repeat.mp4` has the near repeat without the step back, and the
   key frame after it carries a time one frame early; it pins the same digest.
   `times-early-frame-after-a-near-repeat-at-the-end.mp4` is that file cut after the key frame.
   `times-early-frames-after-near-repeats-at-the-start-and-later.mp4` has the same shape at three
   key frames in a row, at frames 0 and 9 of its own encoding.
   `times-flash-before-a-repeat.mp4` and `times-flash-before-a-near-repeat.mp4` have the faults of
   `times-repeat-at-a-key-frame.mp4` and `times-near-repeat-before-a-key-frame.mp4` in pictures
   that FFmpeg's `geq` filter turns black or white by frame number.
   Five of the files whose names start with `edit-list-` come from one MP4 file of 18 frames with
   B-frames, whose even frames before frame 8 are white and all others black, with edit list
   entries written over the ones FFmpeg wrote. `edit-list-starting-and-ending-inside-a-frame.mp4`
   has one edit from halfway through the first frame to three quarters through the last.
   `edit-list-holding-a-frame-still.mp4` plays the whole media at the rate 0.
   `edit-list-with-a-second-edit-starting-inside-a-frame.mp4` shows the first two frames and then
   200 ms from halfway through the sixth. `edit-list-in-a-fragmented-file.mp4` is the file in
   fragments with an edit list box put in after its track header, one edit of no length from
   halfway through the first frame, and without its random access index.
   `edit-list-in-a-fragmented-file-with-negative-composition-offsets.mp4` is made the same way
   from fragments that FFmpeg's writer gives negative composition offsets.
   `edit-list-with-zero-bytes-after-the-last-box.mp4` and `edit-list-with-text-after-the-last-box.mp4`
   are the first of them with 4 zero bytes and a line of text after the last box, and
   `damaged-edit-list-in-a-fragmented-file-with-text-after-the-last-box.mp4` is the one in fragments
   with that line. The four `damaged-cut-` files that name an edit list are `fragmented.mp4` without
   fragments and with its movie box first, cut before or in its last picture or in the sound after it.
   `damaged-cut-in-a-fragment-header-with-an-edit-list.mp4` is `edit-list-in-a-fragmented-file.mp4`
   cut in the `moof` box of its second fragment, before what the box holds on the video.
   The files whose names hold `growing-offsets`, `equal-offsets` or `negative-offsets-in-a-sample-table`
   show the same 150 frames at 25 frames per second, whose grey changes every 4 frames from frame 1 to
   frame 25. They differ in where the key frames are, which decides the negative composition offsets
   of each fragment, in the index of the fragments, and in whether the movie box holds the first
   pictures itself. `negative-offsets-in-a-sample-table-with-an-edit-list.mp4` shows the whole video.
   The files with a longer name that starts the same show it after 0.5 s, from inside frame 5, or
   without 0.2 s in the middle. `growing-offsets-without-fragments.mp4` is the plain MP4 file.
   `growing-offsets-with-the-mark-of-a-packager.mp4` has a `free` box with the mark of the Anevia packager,
   after which FFmpeg reads its third fragment as overlapping the second and leaves out a picture.
   `growing-offsets-beside-audio-and-a-second-video.mp4` adds sound and a video of 10 frames per second.
   The files whose names end in `with-a-late-edit-list.mp4` or
   `with-an-edit-list-stating-2-edits-and-holding-1.mp4` come from one video of 2 s that is grey but
   for 17 frames from 1 s on, which switch between white and black, and an edit list that starts at
   1 s. All four are cut in the sound after the last picture, with and without fragments and each with
   its edit list box whole or stating one edit too many. In
   `track-outside-the-movie-box-with-a-late-edit-list.mp4`, which is not cut, and
   `damaged-cut-with-the-track-outside-the-movie-box.mp4`, which is, the `moov` box states only the
   size of its header.
   The four `mpeg1-zero-stuffing-` files are undamaged: they are `mpeg1.m1v` with 324 zero bytes
   after its first group of pictures, after a picture in the middle of its second, before the
   last packet of its last group or at its end, which MPEG-1 allows, and all five pin one
   digest. The two `mpeg2-zero-stuffing-` files are the first two of them made of `mpeg2.m2v`,
   and pin its digest. `mpeg2-constant-bit-rate.m2v` is what FFmpeg's encoder writes at a
   constant bit rate: 8 of its 9 pictures end in some hundred zero bytes.
   `cut-in-the-last-picture-at-a-constant-bit-rate.m2v` is that file cut in the first slice
   of its last picture. The three `damaged-` files with `after-the-last-slice` in their names
   hold 324 other bytes there. FFmpeg decodes the one with `bit-late` without an error: its one
   set bit comes after 100 zero bytes. The `damaged-zeros-for-` files have zeros in place of
   pictures, a group, a sequence header or a slice. `accepted-zeros-for-the-last-picture.m1v`
   has them in place of the last picture of the stream, which leaves a stream that stops one
   picture earlier.
   `damaged-zeros-and-a-matching-time-code-before-a-b-picture.m1v` also has the next group's
   time code set to count without the picture, which the order of the pictures left still shows.
   `mpeg1-joined.m1v` joins two encodings whose time codes count on. The two `accepted-zeros-for-`
   files are that join with zeros in place of a clip between them or of a sequence end code, and
   all three pin one digest. `accepted-zeros-and-a-matching-time-code-for-the-last-picture.m1v`
   is the first of those encodings with zeros in place of the last picture of its first group and
   the next time code set to match, a stream of five pictures with stuffing.
   `mpeg2.m2v` has the groups, pictures and slices of `mpeg1.m1v`, and `mpeg2-joined.m2v` is the
   join of `mpeg1-joined.m1v` in MPEG-2. The `-ending-with-a-sequence-end-code` and
   `-joined-with-a-sequence-end-code` files are these with the code `00 00 01 B7` at the end or
   between the two joined sequences, as the standards allow, and each pins the digest of the file
   without it. The two `unproven-sequence-end-code-before-an-open-group` files have the code
   before the second group, whose B picture predicts from the picture before the code. The other
   `unproven-sequence-end-code-` files join two sequences with other parameters with the code: a
   sequence with `low_delay` after `mpeg2.m2v` and before it, interlaced after progressive
   frames, and an MPEG-1 sequence after `mpeg2.m2v`. The `damaged-` files with
   `sequence-end-code` in their names have a set bit before the code at the end, the last slice
   cut short before it, the code written into a slice, or the last row of a picture missing
   before the code and zero bytes after it.
   The `unproven-` files that name user data, a sequence error code, the start of a packet or a
   packet of its own put the code where FFmpeg reads past it, between six MPEG-2 frames that use
   another coding of coefficients (`intra_dc_precision`, the non-linear quantiser scale, the
   alternate scan and the other table of intra coefficients) and the last part of
   `mpeg1-joined.m1v`. The two Matroska files among them are written by `generate.sh` itself,
   one simple block per packet, as FFmpeg's muxers cannot store the code that way. The
   `-without-an-end-code` files join the same MPEG-2 and MPEG-1 parts, and `mpeg2.m2v` and a
   sequence with `low_delay`, with no code.
   `unproven-user-data-and-a-sequence-end-code-at-the-end` is `mpeg2.m2v` with user data and the
   code after its last slice, where the syntax has no user data, and
   `mpeg2-joined-with-other-quantiser-matrices` joins two sequences whose second header loads a
   flat intra matrix, as a repeated header may.
   `size-changes`, `pixel-format-changes` and `colour-changes` exist as MPEG-2 joins, which the
   decoder refuses at the second sequence header, and as H.264 joins. The frames of the first two
   show the change. `colour-changes.h264` goes from BT.709 to BT.601, each stated by its own sequence
   parameter set, and `colour-changes.hevc`, with pictures decoded in another order than shown,
   `colour-changes.obu` and `colour-changes.avi`, an MPEG-4 Part 2 stream, do the same in their headers.
   `colour-changes-under-container-colours.mkv` holds the same stream, and its container
   states BT.709. `colour-changes.mov`, a ProRes join, is refused at the first picture with other
   tags. The `unproven-` files that
   name a colour description join two H.264, HEVC or AV1 streams, or two MPEG-4 Part 2 streams
   in AVI, whose headers describe the colours in different ways: none and BT.709 in both
   orders, and none and a full range alone. The MPEG-4 parts with BT.709 and BT.601 have their visual object
   header rewritten, as FFmpeg's encoder writes none with colours. The `unproven-` files that
   name colour chunks join two PNG streams in Matroska, one with a `gAMA` and a `cICP` chunk and
   one without, in both orders. The files that name a `gAMA` chunk are `apng-rgb-8.apng` and
   `still.png` with such a chunk put in. `apng-gama-of-1-over-1.8.apng`,
   `apng-gama-of-1-over-1.8-after-the-first-fctl-chunk.apng` and `png-gama-of-1-over-1.8.png`
   state 55,556, which is 1 / 1.8 and a value FFmpeg names no transfer function for: after
   `IHDR` in an animated and in a still picture, and after the first `fcTL` chunk. Their frames
   carry that gamma. `unproven-two-gama-chunks.apng` states 55,556 and then 45,455.
   `apng-gama-of-1-over-2.2.apng` states 45,455, which FFmpeg turns into transfer code 4, and
   `apng-gama-of-zero.apng` states 0, which states nothing, so its digest is the one of
   `apng-rgb-8.apng`. The `gAMA` chunk of `unproven-gama-chunk-of-five-bytes.apng`
   holds 45,455 and one byte more. Three `damaged-` files state 55,556 and have a colour chunk
   FFmpeg does not take: `damaged-profile-that-is-no-zlib-stream.apng` has an `iCCP` chunk
   whose profile does not decompress, `damaged-check-value-of-a-profile.apng` an `iCCP` chunk
   with a wrong check value, and `damaged-check-value-of-a-gama-chunk.apng` has the wrong check
   value on the `gAMA` chunk itself. `unproven-colour-chunk-after-the-picture-data.mkv` has the
   pictures of `colour-chunks-twice.mkv`, the last with its `gAMA` chunk moved behind its `IDAT`
   chunk. FFmpeg copied the pictures into the file, so the check value of its Matroska cluster
   fits. `unproven-colour-description-after-no-header.avi` joins an
   MPEG-4 part whose visual object headers are taken out to the part with BT.709. The
   `unproven-` files that name a range comment join a narrow-range Motion JPEG stream, whose
   pictures carry the comment `CS=ITU601`, and a full-range one, in both orders. The
   `colour-description-twice` files, `colour-chunks-twice.mkv` and `range-comment-twice.avi` join
   two streams whose headers describe the colours alike. `still-written-twice.png` is
   `still.png` written twice into one file, so a second PNG starts at byte 134, the first
   file's length.
   The files named `h264-in-mxf-` and `avc-intra-`, the two `h264-long-gop` files and the
   `unproven-` files of this paragraph test the sequence parameter set FFmpeg makes up for an H.264 stream in MXF
   or MOV that is 1920, 1440, 1280 or
   960 pixels wide, which states the full range and BT.709. The six `h264-in-mxf-` files are
   lossless streams of the test picture at 32 lines, one for each made-up set, with sets of
   their own that state the narrow range. `h264-long-gop.mxf` has P and B frames at 1920 by 1080,
   and `h264-long-gop-copied-from-mxf.mp4` is its copy by the ffmpeg program, which writes the
   made-up set into the configuration record. `avc-intra-100.mxf` and `avc-intra-50.mov` are
   AVC-Intra of x264 without the filler data that brings every frame to the size its class
   fixes; their own sets describe no colours. `avc-intra-50-without-parameter-sets.mov` has no
   sets of its own either, so FFmpeg decodes it with the made-up ones, to the same samples. The
   three MXF files named after it hold the same slices, with the units of the sets marked as filler
   data: one container states no range, one the levels of the narrow range and one those of the full
   range. `unproven-avc-intra-50-without-parameter-sets-copied.mp4` is a copy of the MOV file by the
   ffmpeg program, which writes the made-up set and its full range into the copy. The files named
   `avc-intra-50-full-range`, but for the three below whose sets or sizes change, are the stream of
   `avc-intra-50.mov` with the full range flag set in its own sets, in MOV and in MXF containers that state no range, the narrow range and the full
   range, whose label is written over with that of AVC-Intra class 50.
   `h264-high-10-intra-full-range.mxf` keeps the label of the High 10 Intra profile.
   `avc-intra-50-with-the-set-of-the-table.ts` carries FFmpeg's made-up sets in the stream itself.
   `avc-intra-50-full-range-colour-changes.mov` has three frames whose own sets state the full range and
   BT.709, then three whose sets state the full range and BT.601 with 525 lines.
   `avc-intra-50-full-range-with-smaller-pictures.mov` states the full range and BT.709 throughout and has
   three frames of 960 by 720 pixels, then three of 480 by 360.
   `unproven-avc-intra-50-full-range-from-the-fourth-frame.mov` states BT.709 throughout, with the
   narrow range for three frames and the full range for the next three. The containers of the three state
   no colours.
   `unproven-colour-description-after-none.mxf` joins a stream without a colour description to
   one with BT.709. `unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov` is the
   first frame of the stream of `avc-intra-50.mov` without its two sets, then the whole stream,
   so the first of its four frames is decoded with the made-up sets and the second brings the
   stream's own.
   `unproven-colour-description-of-a-configuration-set-ffmpeg-did-not-make-up.mp4` is the MP4
   copy with level 4 in place of 4.1 in the set of its configuration record. The files that
   name an HLG message or a
   transfer message carry the alternative transfer characteristics message of HLG with sets that
   state BT.2020, as HLG broadcasts do. `hevc-hlg-message-every-sequence.mp4`, from x265 with a
   key frame every third frame, has it before each key frame, and
   `h264-hlg-message-every-packet.mkv`, from x264 where every frame is a key frame, before each
   frame. `h264-hlg-message-in-key-frames.mkv`, from x264 with a key frame every third frame, has
   it on key frames alone, and `h264-hlg-message-in-key-frames-of-two-slices.mkv` too, with two
   slices to a picture. All four are read as HLG. The `.hevc` joins put a stream with the
   message beside one without it, in both orders, beside one with the message of PQ, and beside
   itself in `transfer-message-twice.hevc`. The `.h264` joins do the same with x264 streams with
   a key frame every third frame, and
   `unproven-h264-unspecified-transfer-message-after-hlg.h264` puts the HLG stream before a copy
   whose message says 2, unspecified, as
   `unproven-unspecified-transfer-message-after-hlg.hevc` does with an x265 stream.
   `unproven-hlg-in-the-parameter-sets-under-a-bt2020-container.mp4` is a copy of
   `hevc-hlg-message-every-sequence.mp4` whose sets state HLG like the message, as x265 writes
   them for HLG, under a `colr` box that still states BT.2020; it is not read. The stream copies
   of `h264-420-8-bt709.mp4` named `unproven-srgb-in-the-stream-only`,
   `unproven-srgb-in-the-container-only` and `unproven-full-range-in-the-stream-only` change one
   colour tag in the stream or in the container, and are not read either.
   `smpte170m-transfer-in-the-stream-only.mp4` changes the stream's transfer function to that of
   SMPTE 170M, which seizurecheck reads like BT.709, and is read. `mpeg2-gamma28.mxf` holds MPEG-2
   that states gamma 2.8 in MXF, whose one label for gamma 2.2 and 2.8 FFmpeg reads as gamma 2.2,
   and is read.
   Four more Matroska files come from `generate.sh`. Two cut what FFmpeg reads one packet at a time:
   `unproven-start-code-cut-between-two-packets` cuts the last sequence header of
   `mpeg1-joined.m1v` after its prefix, and `unproven-picture-cut-before-its-first-slice`
   cuts the second picture of `mpeg2-joined.m2v` before its first slice. The third,
   `unproven-mpeg-2-configuration-for-an-mpeg-1-stream`, keeps the packets of the last part of
   `mpeg1-joined.m1v` as they are and stores the sequence header and sequence extension of
   `mpeg2-joined.m2v` as their decoder configuration. The fourth,
   `unproven-two-frames-in-one-packet`, puts the last two pictures of `mpeg1-joined.m1v` in one
   packet. `generate.sh` also writes `unproven-encoder-mark-in-user-data.m1v`, a bare stream:
   `mpeg1.m1v` with user data that holds the mark of the TMPGEnc encoder after its first sequence
   header.
   The `unproven-` and `damaged-` files of the section "MPEG-1 and MPEG-2 video outside the set
   seizurecheck reads" each have one thing the decoder refuses: by its own reading of the stream,
   but for the two at the end, which it refuses for the container's code and for what FFmpeg
   logs.
   FFmpeg decodes each of the `unproven-` ones without an error, but for the field picture.
   `generate.sh` makes most of them from `mpeg2.m2v`, `mpeg1.m1v`, `mpeg2-joined.m2v` and a stream
   of three macroblock rows by moving bytes. `unproven-slice-written-twice.m2v` has the slice of the
   second row of its last picture in place of the slice of the last row, and
   `damaged-last-slice-missing.m1v` lacks the last slice of an MPEG-1 picture, which FFmpeg finds.
   `unproven-group-that-starts-with-a-p-picture.m2v` is a group without its I picture. The `cut-`
   files are recordings cut out of a longer stream, which the decoder reads between the cuts.
   `cut-at-the-start.m2v` starts at the second picture of `mpeg2.m2v`, a P picture, two pictures
   before the next sequence header. `cut-in-the-last-picture.m2v` stops inside the first slice of
   the last picture of `mpeg2.m2v`, and `cut-before-the-last-row.m2v` lacks the slice of the last
   row of its last picture. `cut-at-both-ends.m2v` is `mpeg2.m2v` from the middle of its second
   picture to the first slice of its last, and `cut-at-both-ends.ts` is a transport stream of
   pictures with 36 macroblock rows without the transport packets up to the start of its second
   picture and without its last two. `cut-before-a-group-header.m2v` starts with a group whose
   sequence header, which loads a flat intra matrix, is gone, and `cut-before-a-group-header.mkv`
   has its packets in a Matroska track without a decoder configuration: FFmpeg takes the next
   sequence header, with the default matrices, for the configuration.
   `mpeg2-first-sequence-header-only-in-the-container.mkv` has the same packets in a track that
   stores the lost header, and decodes whole.
   `unproven-colours-only-in-a-later-sequence-header.mkv` has the first group of that track
   before a sequence that states BT.709, where the stored header states no colours: decoding
   ends where FFmpeg's tags change. `unproven-cut-recording-without-an-i-picture.m2v` has
   a P picture after its only sequence header, so the decoder finds no place to start and refuses
   it. `unproven-cut-recording-with-a-sequence-header-before-a-p-picture.m2v` goes on with the
   whole of `mpeg2.m2v` and is refused all the same: FFmpeg takes the decoder configuration and
   the frame rate from the first sequence header of a file.
   `unproven-cut-recording-with-a-display-extension-before-the-first-sequence-header.m2v` has a
   sequence display extension that states BT.2020 and PQ and a P picture before the whole of
   `mpeg2.m2v`: FFmpeg takes the colours of the stream from that extension, so the packet is
   not left out.
   `unproven-zeros-for-a-b-picture-before-a-cut-last-picture.m2v` is
   `mpeg2-constant-bit-rate.m2v` with zeros in place of its seventh picture and cut inside the
   picture after it: the picture missing there is shown before one that is left.
   `unproven-sequence-extension-after-a-group-header.m2v`,
   `unproven-extension-start-code-in-mpeg-1.m1v` and `unproven-reserved-start-code.m2v` put a start
   code where the syntax has none, and `unproven-field-picture.m2v` marks a picture of the
   progressive sequence as a top field. `unproven-codec-tag-vcr2.avi` is `mpeg2.m2v` in an AVI file under the code `VCR2`,
   for which FFmpeg swaps the chroma planes. `unproven-start-code-in-the-data-of-a-slice.m2v`
   is two pictures, and the slice of the first is written by hand: a coefficient escape with
   the level 0 forms a slice start code that unpatched FFmpeg reads as coefficients.
   Strict coefficient validation now refuses the zero escape as damage before the start-code
   comparison. The fixture keeps its original name and bytes. The four `mpeg2-`
   files of the section decode.
   `mpeg2-zero-bytes-before-the-first-start-code.m2v` and
   `mpeg2-zero-bytes-before-the-first-group-header.m2v` pin the digest of `mpeg2.m2v`. The
   second has two zero bytes more at the end of the decoder configuration FFmpeg hands on, which
   then ends in four, and FFmpeg logs those as a start code with the number 0.
   `mpeg2-starting-with-an-open-group.m2v` starts at the second group of `mpeg2.m2v`, and FFmpeg
   leaves out the B picture that predicts from the group before.
   `damaged-b-picture-first-in-a-group-marked-closed.m2v` is that file with `closed_gop` set by
   hand, so FFmpeg decodes the B picture with a grey frame in place of the picture before. The
   mark is false: 5 of its 8 macroblocks predict from that picture, and the file is refused.
   `closed_group` makes seven more streams of 64 by 32 pixels from FFmpeg's `testsrc2` source, not
   the workspace's test picture, because a scene change has to fall between chosen pictures:
   `loop` holds one picture still and `negate` inverts the chosen ones. They come in groups of 6
   pictures with at most 2 B pictures in a row, cut at the second group so that they start
   I6 B4 B5, with the mark set. A scene change between pictures 3 and 4 makes the mark true in
   `mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v` and
   `mpeg2-b-pictures-predicting-backward-in-a-closed-group.m2v`, which decode. One between
   pictures 5 and 6 makes it false in `damaged-b-pictures-predicting-forward-in-a-closed-group.m1v`
   and `damaged-b-pictures-predicting-forward-in-a-closed-group.m2v`, which are refused. B4 and B5
   have two skipped macroblocks each, which copy the prediction of the macroblock before.
   `mpeg2-field-predicted-b-pictures-predicting-backward-in-a-closed-group.m2v` and
   `damaged-field-predicted-b-pictures-predicting-forward-in-a-closed-group.m2v` are the same
   with interlaced frames whose fields come from different times, so B4 and B5 have macroblocks
   with field prediction.
   `damaged-b-picture-predicting-forward-after-one-predicting-backward-in-a-closed-group.m2v` has
   scene changes at pictures 4, 5 and 6, so B4 predicts from I6 and is yielded, and B5 predicts
   from the picture before the group and is refused.
   `unproven-b-picture-of-intra-macroblocks-first-in-a-closed-group.m1v` is the MPEG-1 stream
   with a true mark with the two slices of B4 written by hand as 8 intra macroblocks, because
   FFmpeg's encoder codes none in a B picture. FFmpeg gives B4 no motion vectors, and the file is
   refused as not read.
   `edited_mp4` makes three MPEG-2 files in MP4 from the same source whose edit list starts after
   the first picture in the order they are shown, as a copy cut with `-ss` writes it; FFmpeg hands
   the pictures before the start to its decoder and does not return them.
   `mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4` stores I0 P3 B1 B2 and
   starts at B1, which predicts from I0: it decodes.
   `mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4` and
   `damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4` store the
   second group of the true-mark and the false-mark MPEG-2 stream, I6 B4 B5, marked closed, and
   start at I6. The decoder checks those B pictures although FFmpeg does not return them, so the
   first decodes and the second is refused at B4.
   The files of the section "MPEG-1 video in elementary streams" pin frame times: FFmpeg's own
   times for the MPEG-1 elementary streams hold one frame for two frame periods.
   `mpeg1-without-b-pictures.m1v` has the pictures of `mpeg1.m1v` without B pictures, and
   `mpeg1-starting-with-an-open-group.m1v` starts at the second group of `mpeg1.m1v`.
   `mpeg1-at-24000-over-1001.m1v` and `mpeg2-at-24000-over-1001.m2v` state 24,000/1,001 frames
   per second in their sequence header, where FFmpeg states 25 for every elementary stream.
   `mpeg1-at-30-cut-before-a-long-group.m1v` is 180 black pictures at 30 frames per second in
   groups of 150, without its first packet, so FFmpeg finds no sequence header when it opens the
   stream. `mpeg1-program-stream.mpg` stores the times of its pictures, and
   `mpeg2-without-b-pictures.m2v` is MPEG-2 that FFmpeg times right; the decoder keeps their
   times.
   The files of the section "MPEG-1 video in AVI" pin the frame times of MPEG-1 video in an AVI
   file, which FFmpeg holds at the first frame for two periods or more. `mpeg1-in-avi.avi` and
   `mpeg1-in-avi-without-b-pictures.avi` are encoded into AVI at 25 frames per second, a step of
   one tick. `mpeg1-in-avi-starting-with-an-open-group.avi` and
   `mpeg1-in-avi-copied-from-a-program-stream.avi` are copies of
   `mpeg1-starting-with-an-open-group.m1v` and `mpeg1-program-stream.mpg`, which the ffmpeg
   program gives a time base of 1/600 s and a step of 24 ticks.
   `mpeg1-in-avi-without-an-index.avi` is `mpeg1-in-avi.avi` with its index tagged as junk.
   The decoder refuses the other seven. `mpeg1-in-avi-at-24000-over-1001-in-ticks-of-1-600.avi`
   is a copy of `mpeg1-at-24000-over-1001.m1v` that steps by 25 ticks, where a period is 25.025.
   `mpeg1-in-avi-at-another-rate-than-its-sequence-header.avi` holds the pictures of
   `mpeg1-without-b-pictures.m1v` at 30 frames per second.
   `mpeg1-in-avi-leaving-out-a-frame.avi` has an empty seventh chunk, which leaves a frame out.
   `mpeg1-in-avi-leaving-a-chunk-out-of-its-index.avi` and
   `mpeg1-in-avi-leaving-its-last-chunk-out-of-its-index.avi` are `mpeg1-in-avi.avi` with the
   fifth or the last entry of its index marked as one of stream 99,
   `mpeg1-in-avi-indexing-a-chunk-twice.avi` is `mpeg1-in-avi.avi` with the last entry of its
   index at the seventh chunk, and `mpeg1-in-avi-indexing-a-chunk-it-does-not-store.avi` is
   `mpeg1-in-avi.avi` with its last stored chunk tagged as junk.
   The files of the section "The two indexes of an AVI file" hold the nine frames of the source
   as raw video, whose chunks all have the same length. `raw-in-avi.avi` has only `idx1`, with
   offsets from the tag `movi`. `raw-in-avi-with-two-indexes.avi` adds an OpenDML index that
   lists the same chunks: a part `indx` over the space FFmpeg keeps in the stream's header, and
   a part `ix00` appended to the file. `raw-in-avi-read-by-its-index.avi` sets the flag
   `AVIF_MUSTUSEINDEX`, and `raw-in-avi-whose-idx1-offsets-count-from-the-start-of-the-file.avi`
   counts the offsets of `idx1` from the start of the file, and `raw-in-avi-after-audio.avi`
   holds the video as the second stream, after PCM audio. The decoder decodes these five,
   `raw-in-avi-without-an-index-whose-riff-size-is-0.avi` and
   `raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-8-bytes.avi` to the source and
   refuses the other fourteen. `raw-in-avi-leaving-a-chunk-out-of-its-index.avi` marks
   the fifth entry of `idx1` as one of stream 99,
   `raw-in-avi-whose-index-gives-a-chunk-another-length.avi` gives it the length of two chunks
   and a header, and `raw-in-avi-whose-index-lists-a-chunk-twice-in-a-row.avi` gives it the
   start of the fourth chunk.
   `raw-in-avi-whose-idx1-lists-another-chunk-than-its-opendml-index.avi` and
   `raw-in-avi-whose-idx1-leaves-out-a-chunk-its-opendml-index-lists.avi` are the file with two
   indexes with the fifth entry of `idx1` given the seventh chunk or marked as one of stream 99.
   `raw-in-avi-whose-idx1-starts-at-its-second-chunk.avi` is
   `raw-in-avi-read-by-its-index.avi` without the first entry of `idx1`, and
   `raw-in-avi-read-by-its-index-storing-a-chunk-after-it.avi` is that file with a copy of its
   first chunk stored after `idx1`, where no index lists it.
   `raw-in-avi-read-by-its-index-listing-two-chunks-in-another-order.avi` is that file with the
   fourth entry of `idx1` given the fifth chunk and the fifth entry the fourth, and
   `raw-in-avi-read-by-its-index-storing-a-chunk-of-an-unknown-name.avi` and
   `raw-in-avi-read-by-its-index-storing-a-chunk-of-a-stream-it-does-not-have.avi` are that file
   with the name of its last stored chunk written over with `ABCD` or with `99dc`.
   `raw-in-avi-after-audio-that-vlc-leaves-out.avi` is the file with audio whose audio header
   gives a scale of 9,000 to its rate of 8,000, and
   `raw-in-avi-after-audio-whose-idx1-lists-the-audio-alone.avi` marks every entry of `idx1` for
   the video as one of stream 99.
   `raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-8-bytes.avi`,
   `raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-9-bytes.avi` and
   `raw-in-avi-without-an-index-whose-riff-size-is-0.avi` are `raw-in-avi.avi` with the tag
   `idx1` written over with `JUNK`, so they have no index, and with the size in the header
   `RIFF` written over with the length of a chunk of the video less 8 or 9 bytes, or with 0.
   `raw-in-avi-without-an-index-whose-fifth-chunk-holds-the-sixth.avi` is the first of these
   with the fifth chunk given the length of two chunks and a header, so that it holds the
   sixth.
   The two `audio-starts-inside-a-frame` files hold MPEG-2 video and MPEG audio, in a transport
   and a program stream, with 0x55 bytes in place of the data of the first audio packet, as in a
   recording whose audio starts inside an audio frame. The tone comes from FFmpeg's `sine`
   source. `damaged-audio-and-video.ts` is the transport stream with the data of a video packet
   overwritten the same way.
   `damaged-data-ffv1-at-frame-21.mkv` has fifty FFV1 frames, the nine of the source over and
   over, with the data of the 21st damaged, 0.8 s in, for a time range that ends before it.
   `unproven-theora-header-in-the-packets.ogv` is `theora.ogv` with a second Theora stream,
   tagged BT.601 625-line, chained after it in the same Ogg file, so that FFmpeg hands the
   second stream's headers to the decoder among the packets.
   `flashing-border.mkv` holds 25 grey MPEG-2 pictures of 64 by 32 whose 16 columns at each side
   turn black and white every frame. `container-crop-over-a-flashing-border.mkv` is the same
   packets with Matroska `PixelCrop` elements that crop those columns. In
   `container-crop-around-a-flash.mkv` 14 columns in the middle flash under the same crop, and
   `container-crop-around-a-flash.mp4` is that file copied to MP4 by the ffmpeg program, which
   writes the crop as a clean aperture box.

## BT.2020 constant-luminance vectors

The eleven `ffv1-bt2020-cl-` files are project-generated Apache-2.0 test inputs.
Each holds three identical progressive 16-by-8 FFV1 v3 pictures at 25 Hz, with 4:4:4 planes,
BT.2020 primaries and matrix code 10. Each column holds one colour; all eight rows
repeat it. Three pictures exercise video reports without triggering the still-image
refusal. `10-tv` uses 10-bit narrow range; `12-pc` uses 12-bit full range.
Transfer aliases 1 and 14 use the narrow fixture, and aliases 6 and 15 use the full
fixture. This covers every accepted alias and both scaling paths without storing
all eight combinations. Seven additional narrow fixtures isolate missing transfer
and codes 4, 5, 7, 13, 16 and 18. Code 2 leaves transfer unstated in Matroska.
The last three named curves are sRGB, PQ and HLG. These refusals test the decoder's
supported reconstruction curve, not a claim that every such tuple is invalid in H.273.

`examples/fixture_sources.rs` writes independently calculated YcCbcCrc literals.
They are genuine forward CL samples, not the existing NCL pattern with new tags.
The linear RGB inputs, in column order, are black, white, red, green, blue, cyan,
magenta, yellow, six neutrals at 0.01, 0.018, 0.02, 0.18, 0.5 and 0.75,
then [0.0625, 0.5, 0.9375] and neutral 1.1. The last input preserves headroom
in narrow range and clips to the stored maximum in full range.

The independent calculation uses H.273 V4 section 8.3, equations 66–75, with
Kr = 0.2627, Kb = 0.0593 and Kg = 0.6780. Its forward curve is 4.5*x below beta
and alpha*x^0.45 - alpha + 1 above it. Solve beta^0.55 - 0.55*beta - 0.1 = 0
for the small root in [0, 0.1], then set alpha = 1 + 5.5*beta.
Apply the curve to weighted linear luminance and to red and blue before forming
the two sign-dependent chroma differences. Quantize half up once. Narrow scaling
uses luma offset/span 64/876 and chroma midpoint/span 512/896. Full scaling uses
luma offset/span 0/4095 and chroma midpoint/span 2048/4095. Clip stored samples
to the component depth. Separate Python Decimal evaluations at 80 and 100 digits
agree on every stored sample and expected RGB integer.

The literal RGB expectations in `decode/constant_luminance.rs` invert the quantized
triples using the same independently specified continuous equations. Negative curve
inputs become zero; values above one continue along the power branch. Recover green
before rounding RGB, then clip only the final codes. The narrow green primary
reconstructs to [65, 941, 65], so clipping intermediate values to nominal white
changes the expected result. The RGB literals also distinguish CL from NCL.

The generation block only tags and losslessly encodes these planes with the pinned
FFmpeg. FFprobe checks the stored metadata, and FFmpeg raw decoding
reproduces every independent source byte. New digest rows independently serialize
the expected frame description, timestamps 0, 40 and 80, time base 1/1000, and planar little-endian
u16 samples. The serialization first reproduces the existing narrow/full FCC digests.
No digest writer flag or production decoder supplies these expected values.
Existing fixture bytes and digest rows remain unchanged.

## ASF coded-picture completeness

The `asf-h264`, `asf-hevc`, `asf-mpeg4` and `asf-mpeg2` fixtures each hold 50 black frames,
made with the same pinned encoder as the other fixtures. Their `overstated-padding` copies
add 1,200 to the last data packet's padding field, located from the ASF header. All payload
bytes stay intact. FFmpeg 9.0.2 reads 15, 15, 7 and 28 pictures respectively without an error;
the independent count requires 50 and refuses the file. The decoder yields 27 MPEG-2 frames
before the error because its last picture awaits flushing.

Their `split-objects` controls use 200-byte data packets. Their `header-object` controls insert
an object before the first picture, holding an H.264 or HEVC access-unit delimiter, MPEG-4
user data or MPEG-2 zero stuffing. Each still yields 50 frames. The `multiple-slices` controls
hold three pictures with two slices each. `asf-h264-after-audio.asf` puts audio before the
selected video stream, which still yields 50 frames. All pixels and audio are generated.

The two MPEG-2 timing fixtures use the same generated black frames at 25 frames per second.
`asf-mpeg2-missing-frame.asf` drops the sixth of nine I pictures after encoding, leaving
200 ms empty. `asf-mpeg2-b-pictures.asf` holds nine pictures in coding order I P B B P B B P B.
Its object times rise by 40 ms even where the B pictures precede the P picture on screen.
`asf-mpeg2-cut-in-an-open-group.asf` and `asf-mpeg2-cut-with-uneven-times.asf` are cuts that FFmpeg
made without encoding again. Each holds 12 pictures, and the decoder leaves out the two B pictures
after the first, which predict from a picture before the cut. The pictures of the first are 40 ms
apart. Those of the second are at 0, 1, 2, 20, 60 ms and so on. FFmpeg gives its last frame no time,
so it gets no verdict.

## Additional chroma layouts

`unsupported-yuv411p.nut`, `unsupported-yuv410p.nut` and `unsupported-yuv440p.nut` keep their
historical names and original bytes, but now decode. Their tests compare literal chroma
planes extracted from the fixture packets with FFmpeg 8.1.3 stream copy. The expected samples
do not come from seizurecheck or its chroma-position functions.

`chroma-yuv411p-odd.nut`, `chroma-yuv410p-odd.nut` and `chroma-yuv440p-odd.nut` each hold one
5-by-5 picture. The generator writes literal planes with 25 luma samples of 63 and respectively
10, 4 or 15 samples in each chroma plane. The tests compare every stored sample and explicit
pixel coordinates across block edges. Raw NUT leaves the matrix unstated, so these small
pictures use the existing BT.601 fallback. Their narrow-range red sample converts to
R'G'B' 217, 0, 18 and their neutral sample to 63, 63, 63.

`unsupported-packed-uyyvyy411.nut` holds literal six-byte groups with four luma samples each.
Their alternating byte steps cannot be read through the constant-step descriptor, so this
packing keeps its refusal while planar 4:1:1 becomes readable.

## Invalid MPEG motion codes

`damaged-invalid-motion-code.m1v` and `damaged-invalid-motion-code.m2v` come from the
existing nine-picture `mpeg1.m1v` and `mpeg2.m2v` controls. The generator finds the
third start of slice 2 and zeros the preceding byte, the last byte of slice 1 in
the first B picture. It checks the original byte before changing it. The changes
are byte 543 from 248 to 0 and byte 599 from 128 to 0 respectively; lengths,
headers and all other bytes stay unchanged.

The all-zero motion VLC is invalid. Unpatched FFmpeg 9.0.2 accepts both files,
while the motion-code correction returns invalid data. The public decoder tests
require damage rather than a successful decode, and the command test requires
exit code 2, empty standard output and no fresh JSON or HTML report. The existing
control fixtures retain their decoded-frame digests.

These fixtures cover frame-coded MPEG-1/2 B pictures, the motion-code subset of
[issue 166](https://github.com/martinfrancois/seizurecheck/issues/166). They do not test
every field, 16x8, dual-prime or concealment-vector path, or complete the issue's
inventory of other unchecked macroblock values.

## H.264 crops at a sequence boundary

The right half of `h264-crop-full.h264` flashes five times a second for two seconds. Its left
half stays black. The other two files start with a copy cropped to the left half, then repeat
the pictures with the original sequence parameter set. `h264-crop-resent.h264` repeats the
picture parameter set too. `h264-crop-old.h264` leaves it out. The two readers in
[ADR 0460](../../../../docs/adr/0460-refuse-conflicting-h264-crops.md) disagree on whether
the flashing half is visible in the second sequence of that file.

## What the tests do with them

- The lossless files are compared sample for sample with the frames `seizurecheck-testgen` and the
  table render. A difference means the decoder read a sample wrongly. The lossless files from
  `testsrc2`, such as `apng-frames-of-two-chunks.apng`, have no rendered frames to compare with;
  their digests below pin their frames.
- `digests.txt` has one line per file: the SHA3-256 digest of all its decoded frames, or
  `refused` for a file that must not decode to its end. The test
  `every_fixture_decodes_to_its_pinned_digest` compares them on every platform, which is how a
  decoder that rounds differently on one platform is found.
- The tests under `tests/decode/` state for single files what the decoder must report or refuse.

## Regenerating

The [Decoder fixtures workflow](../../../../.github/workflows/decoder-fixtures.yml) runs on a
fresh Linux runner every Tuesday and on manual dispatch. It fails if a package disappears or
regeneration adds, removes or changes a file in `media/`. Alpine replaces package revisions,
so check the file changes and decoded digests before updating a pin
([ADR 0420](../../../../docs/adr/0420-regenerate-the-decoder-fixtures-every-week.md)).

To add or change a fixture, run the following commands.

```sh
crates/seizurecheck-decode/tests/fixtures/generate.sh
ci/run cargo test -p seizurecheck-decode --test decode -- --ignored --nocapture print_digests
```

The first command needs podman or docker and replaces everything in `media/`. The second prints
the new table for `digests.txt`. Before you replace the table, read `git diff --stat` for
`media/`: a file you did not mean to change must be byte for byte the same, and its digest too.
A digest that changes without its file changing means the decoder changed, and that needs its
own explanation in the pull request.

## DV, DVCPRO50 and DVCPRO HD

The eight `dv*` files hold one frame each of the test picture, scaled up to the sizes DV allows:
DV25 PAL at 720 by 576 in 4:2:0 as raw DV and in MOV and AVI, DV25 NTSC at 720 by 480 in 4:1:1
as raw DV, DVCPRO50 at 720 by 576 in 4:2:2, and DVCPRO HD at 1280 by 1080 in 4:2:2, each in MOV
and AVI. A DV frame has a fixed size for its format, so they are 120 to 486 kB.

## DNxHD, DNxHR, 3GP and M2TS

`dnxhd-720.mov` holds one DNxHD frame at 1280 by 720, and `dnxhr-lb.mov` three DNxHR LB frames
at 256 by 120, the smallest size DNxHR takes. `mpeg4.3gp`
holds MPEG-4 Part 2 in a 3GP file, and `h264.m2ts` H.264 in a transport stream of 192-byte
packets, as Blu-ray and AVCHD write. `every_format_and_codec_under_what_it_reads_is_read` decodes them
with one fixture for each format and codec the README names.

`dnxhd-1080-8` and `dnxhd-1080-10` are DNxHD at 1920 by 1080 with 8 and 10 bits, two frames and
one. `dnxhr-sq`, `dnxhr-hqx` and `dnxhr-444` hold three frames each of DNxHR at 256 by 120, with 8
bits and 4:2:2, 10 bits and 4:2:2, and 10 bits and 4:4:4. Each comes in MOV and MXF.
`dnxhd-1080-8-op-atom.mxf` is DNxHD in OP-Atom, the MXF form with one track in a file that Avid's
editing systems write. A DNxHD frame has a fixed size in bytes for its profile, so those files are
378 to 925 kB, padding included. All state BT.709. No file has 12 bits: FFmpeg's encoder writes
none. The two `dnxhr-444` files are refused, as every DNxHD or DNxHR file with 4:4:4 chroma is. So is
`dnxhr-444-rgb.mov`, whose macroblocks and frame headers all say R'G'B'. FFmpeg logs an error for its
first picture while it opens the file.

In `dnxhr-lb-flash.mxf` and `dnxhr-hqx-flash-bt2020-pq.mov` the whole picture changes between two
levels seven times within 0.96 s, for the verdicts of the command. The header of each frame in the
second names the BT.2020 matrix, as its container does. Up to version 9.1 FFmpeg's encoder always
writes BT.709 there, so the generator changes the bits.
`dnxhr-hqx-bt2020-pq-with-a-bt709-header.mov` keeps them as FFmpeg writes them and is refused.

## JPEG 2000 and composition playlists

An IMF package holds its video as JPEG 2000 in MXF. `jpeg2000-422-10.mxf` is Y'CbCr 4:2:2 of 10 bits
in BT.709, and `jpeg2000-444-12.mxf` Y'CbCr 4:4:4 of 12 bits in BT.2020 PQ, whose three components have
one size, as those of R'G'B' have. `jpeg2000-rgb-12-full.mxf` and `jpeg2000-rgb-12-narrow.mxf` hold
R'G'B' of 12 bits under an RGBA descriptor, with the reference levels of the two ranges, 0 to 4095 and
256 to 3760. FFmpeg's writer has only the descriptor of Y'CbCr, so the generator turns its bytes into
an RGBA one. `jpeg2000-rgb-12-filler.mxf` and `jpeg2000-rgb-12-unnamed.mxf` are the narrow one with the
component names as bmx writes them, with filler after them, and as asdcplib did up to version 2.13.0,
without any. `jpeg2000-xyz-12.mxf` has the component names of X'Y'Z' in that descriptor,
`jpeg2000-bgr-12.mxf` those of B'G'R', and `jpeg2000-rgba-8.mxf` holds a fourth component. All three are
refused.

FFmpeg gives the descriptor of Y'CbCr to R'G'B' too. `jpeg2000-rgb-8-tagged.mxf` states the matrix of
R'G'B' beside it. `jpeg2000-rgb-8-copied.mxf`, a copy of the bare code streams, states none and is
refused. `jpeg2000-444-12-copied.mxf` is a copy that states 16 bits for its 12, and
`jpeg2000-444-12-copied.mov` is refused, because MOV has only the matrix. `jpeg2000-cinema-12.mxf` has
the profile of digital cinema in its code stream, so FFmpeg decodes X'Y'Z'. `jpeg2000-422-11.mxf` states
11 bits, for which FFmpeg has no format. Both are refused.

In `jpeg2000-1080-422-10-flash.mxf` and `jpeg2000-2160-444-12-flash-bt2020-pq.mxf` the whole picture
changes between two levels in each of 8 frames, for the verdicts of the command. Each packet of
`jpeg2000-two-fields-in-a-packet.mxf` holds two code streams, a grey one and one that is black and
white in turn. `jpeg2000-one-field-in-a-packet.mxf` is `jpeg2000-422-10.mxf` with the label of a track
that holds one field in each packet. Both are refused.

The files whose names start with `jpeg2000-444-8` and `jpeg2000-rgb-8-flash` hold three components of
one size outside MXF, and the whole picture changes between two levels. `jpeg2000-444-8-flash.mov` and
`jpeg2000-rgb-8-flash.mov` have a JP2 header in each packet, as FFmpeg writes it, and the two that end in
`-gstreamer.mj2` one for the track. The files with `without-a-header` in their names are bare code
streams. Of these only the R'G'B' one in Matroska says what it holds, by its matrix, and the others are
refused. The first three packets of `jpeg2000-444-8-after-rgb-8.mov` name R'G'B' and the others Y'CbCr, so
it is refused at the fourth.
`jpeg2000-palette-flash.mov` holds the same R'G'B' as places in a palette, and is refused.
`jpeg2000-rgb-8-flash-with-two-descriptions.mj2` is the file of GStreamer with a second sample description
that names Y'CbCr, so nothing says which of the two a picture goes by, and it is refused.

`composition-playlist-of-an-imf-package.xml` and `composition-playlist-of-a-cinema-package.xml` hold no
more than the first elements of the XML files that name the track files of such a package.

## Same-length FLV damage

`damaged-flvmux-same-length-final-tag.flv` replaces the final frame tag tail with the
236 literal synthetic bytes of issue 250, keeping the original 3461-byte file length.
`damaged-ffmpeg-same-length-final-tag.flv` applies those bytes, repeated to fill the tail,
to `h264.flv`. Both have malformed tag bounds; their metadata size still matches.
The intact originals and their shortened copies remain controls.

## Interlaced files measured as frames and as fields

`ffv1-field-patch-tff.avi` and `ffv1-field-patch-bff.avi` encode 25 identical
100-by-64 RGB pictures at 25 Hz. Columns 30 through 69 are white on even rows and black
on odd rows. WCAG passes on the frames as decoded and fails on the 50 alternating fields that
`spatial-bob-repeat` reconstructs. These fixtures state a field order and an AVI chunk cadence;
they do not identify a player's reconstruction.

`ffv1-field-stripes-tff.avi` holds equal fields with vertical black and white stripes,
five pixels per stripe. Its stated 100-by-64 mm display at 1000 mm viewing distance places
the pattern inside the supported frequency band. It checks source mappings for stationary
pattern failures, independently of the field-flash control.

`mpeg2-field-patch-tff.ts` and `mpeg2-field-patch-bff.ts` encode the same field patch as
MPEG-2 frame pictures in transport streams. `mpeg2-field-patch-b-pictures.ts` adds reordered
B pictures. Explicit PES timestamps and the sequence frame rate establish 25 consecutive
picture intervals; each interval produces two field samples.
`mpeg2-field-patch-tff-with-wide-pixels.ts` is `mpeg2-field-patch-tff.ts` with a sequence
header that states a picture of 16:9, so its pixels are 256:225 and each field is stretched to
114 columns. The two missing-PTS variants
remove the timestamp flags of one video PES and fill the existing timestamp bytes with
stuffing, without changing its payload or length: `mpeg2-field-patch-missing-pts.ts` those of
the second PES, `mpeg2-field-patch-missing-a-late-pts.ts` those of the twentieth, which hold
pictures 1 and 19 counted from 0. The frames decode as usual, while the field model refuses
to synthesize the missing time. The interval of the picture before the untimed one ends at that
missing time, so the model measures no field of the first copy and the 36 fields of pictures
0 to 17 of the second, after the field flash has started. `mpeg2-field-patch-at-50-frames.ts`
holds the same 25 pictures at 50 frames a second, so its fields come 100 times a second and
their analysis needs more memory than that of the frames.

Four MPEG-2 program streams use a 90 kHz clock. Their sequence headers state 25 frames a
second, or 1,800 ticks per field. Each video PES packet gives a time to the first picture
that starts in it, except where the test removes that time.

- `mpeg2-strobe-576i25.mpg` weaves a 24 Hz strobe into 27 top-field-first frames. Eleven
  pictures have a PES time. ITU-R and Ofcom find patterns in the frames and a luminance flash
  in the 54 fields.
- `mpeg2-field-patch-b-pictures.mpg` holds the 25 pictures of the transport stream of the
  same name in one PES packet. Only the first picture has a time, 48,600 ticks.
- `mpeg2-field-patch-four-packets.mpg` holds the same pictures in four 512-byte packs.
  Pictures 0, 2, 15 and 22 in display order have times of 48,600, 55,800, 102,600 and
  127,800 ticks. The second and fourth times belong to B pictures.
- `mpeg2-field-patch-timed-reference.mpg` puts the P6 timestamp in the second 550-byte pack.
  Changing that time by one tick leaves the flash at 0.14 seconds before P6.
- `mpeg2-field-patch-missing-first-pts.mpg` replaces the first packet's PTS and DTS with
  stuffing. The frames still decode, but the field model lacks the first picture's time.

These MPEG-2 fixtures have neutral chroma. They establish packet association, timing and the
field-flash discriminator; the core's literal non-neutral chroma test checks same-field chroma
row selection independently.

The same field patch in the containers of broadcast deliveries: `mpeg2-field-patch-tff.mxf`,
MPEG-2 4:2:2 with B pictures in MXF, timed by the edit rate of its track; `prores-field-patch-tff.mxf`, ProRes 422 Proxy in MXF, for which
FFmpeg gives no average frame rate; `prores-field-patch-tff.mov` and `prores-field-patch-bff.mov`, ProRes 422 Proxy in MOV, and
`h264-field-patch-tff.mp4`, interlaced H.264 in MP4, timed by sample tables that give every
picture 512 ticks of 1/12800 s. FFmpeg's MOV writer states the opposite field order in the
ProRes files' `fiel` atom; the decoder's order of each picture holds. The field model refuses
`mpeg4-field-patch-tff.mov`, a codec whose fields it does not read,
`prores-field-patch-two-durations.mov`, whose sample table gives picture 12 twice the duration
of the others, `h264-field-patch-fragmented.mp4`, written in fragments, and
`h264-field-patch-tff-with-a-display-orientation.mp4`, the H.264 file with a turn by 90 degrees in
a display orientation message, each with the condition the file does not meet. `h264-field-colours-tff.mp4` holds two 64-by-32 pictures coded
without loss, red in the top field and blue in the bottom one, so the chroma rows of interlaced
4:2:0 H.264 show which field they belong to. `h264-strobe-1080i25.mxf` and
`h264-strobe-1080i25.mov` hold a strobe of 24 flashes a second sampled as a 1080i25 camera takes
its fields, 50 times a second: most frames weave a lit field with a dark one, so the woven frames
pass and the fields fail. `mpeg2-field-patch-edit-rate-30.mxf` holds the packets of
`mpeg2-field-patch-tff.mxf` in edit units of 1/30 s, while their sequence header states 25
frames a second, so the field model refuses it. `damaged-sample-table-timing-24-of-25-pictures.mov` is
`prores-field-patch-tff.mov` with the time-to-sample box timing 24 pictures where the sample
size box holds 25, which no tool writes; seizurecheck refuses the file.

Four files state the timecode of their first frame, each 4 s of MPEG-2 at 64 by 36 pixels whose
whole frame flashes 4 times a second from 1 s to 3 s. `timecode-10h-flash.mxf` states
10:00:00:00 at 25 frames a second for its material package, which FFmpeg reads as the file's
timecode tag, and `timecode-10h-flash.mov` in a timecode track. `timecode-drop-frame-flash.mov`
runs at 29.97 frames a second and states 00:00:59;00 in drop frame, so its count passes a minute
in which two labels are left out. `timecode-gop-flash.ts` states 10:00:00:00 only in the group of
pictures headers of its MPEG-2 video, which the decoder hands out as a tag of the first frame.
The H.264 transport streams keep the pictures of two of those files.
`h264-strobe-1080i25.ts` copies the 27 pictures of the MOV strobe.
`h264-field-gamma-4.mp4` and `h264-field-gamma-5.mp4` each store fifteen identical
32 by 8 pictures at five frames per second. The generator writes alternating full-range
grey rows with neutral chroma and encodes them without loss. Transfer code 4 uses 232
and 255, code 5 uses 235 and 255. Each frame has only four stripe pairs. The tests can
therefore distinguish a flash between fields from a stationary pattern in the frame.

`h264-field-patch-tff.ts` copies the 25 pictures of the MP4 patch, with B pictures
that put the PES times out of display order. In display order the times step by
3600 ticks of the 90 kHz clock, in agreement with the 25 frames a second in the
sequence parameter set. In `h264-strobe-vui-30.ts` the VUI timing states 30 frames
a second and the PES times still step by 3600 ticks. In `h264-strobe-missing-pts.ts`
and `h264-strobe-missing-a-late-pts.ts` stuffing replaces the times of the second
and twentieth PES respectively. The field model stops when it loses the timing
evidence. It keeps the flash it found before the twentieth PES.
In `h264-field-patch-missing-pts.ts` the 21st PES has no time. The decoder still
holds an earlier picture when it reads that packet. Its two fields complete the
38 fields before the gap. In `h264-field-patch-bad-marker.ts` a flipped bit clears
the last marker of the same timestamp. FFmpeg gives the packet its original time,
but the field model stops at the same picture as for a missing time.

`h264-strobe-pts-wrap.ts` copies the 27 pictures of the transport stream strobe
with the first timestamp 68400 ticks before the 33-bit clock wraps. The twentieth
picture starts at zero. The frame clock corrects the wrap and the field pass
keeps the first 38 fields.

`h264-hrd.ts` holds ten interlaced frames at 25 Hz. Its hypothetical reference decoder
timing lets FFmpeg recover the sixth picture's time of 144000 ticks from the H.264
picture timing message. In `h264-hrd-missing-pts.ts` stuffing replaces that PES time.
Both copies decode to the same frames. The field model measures all 20 fields of the
original and stops after 10 fields of the copy.

Five files lay out their sample tables as cameras, phones, editors and DASH packagers do, and
must open past seizurecheck's reading of those tables: `sample-table-beside-timecode-and-audio.mov`,
H.264 with a timecode track and two PCM audio tracks; `sample-table-variable-rate-turned-with-audio.mp4`,
59 pictures lasting 2970 and 3030 ticks of 1/90000 s in turn up to the last one, which lasts 3000
ticks, AAC audio and a turn by 90 degrees; `sample-table-of-two-video-tracks.mp4`, 25 and 10
pictures in two video tracks; `sample-table-in-dash-fragments.mp4`, fragments with an empty sample
table in the moov box; and `sample-table-before-fragments.mp4`, whose moov box times its first 10
pictures and whose fragments hold the other 40.

Three copies contradict their sample tables, which no tool writes, and seizurecheck refuses them
when it reads the damaged track. In
`damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4` the table in the moov box of
`sample-table-before-fragments.mp4` times 9 of the 10 pictures it holds. In
`damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4` the table of the second
video track of `sample-table-of-two-video-tracks.mp4` times 9 of its 10 pictures; the first track
is intact. In `damaged-sample-table-sizes-26-stated-25-held.mp4` the sample size box of the first
track of that file states 26 sizes and holds 25.

## MPEG coefficient error categories

Four fixtures replace the first slice of the canonical `mpeg2.m2v`, retaining all headers
and the remaining slices and pictures. The replacement holds four intra macroblocks with
the default matrix, linear quantization and a first luma DC difference of +8. All other
blocks have zero DC difference and end-of-block. `generate.sh` stores the short slice
payloads as octal bytes; it does not parse macroblocks or copy external media.

| Fixture | First block's AC escape pairs | Quantizer code | Expected result |
| --- | --- | --- | --- |
| `not-read-coefficient-saturation.m2v` | run 5, level 2047 | 2 | Not read: reconstruction needs saturation of 11258 |
| `not-read-idct-arithmetic.m2v` | run 0, level 511; run 3, level 430 | 2 | Not read: in-range coefficients exceed the selected IDCT's arithmetic |
| `damaged-coefficient-escape.m2v` | run 0, level 0 | 2 | Damaged: the escape representation forbids zero |
| `mpeg2-coefficient-boundary.m2v` | run 4, level 862 | 1 | Nine decoded frames: coefficient 2047 is supported |

Encoded zero is distinct from legal zero coefficients represented by runs or end-of-block.
The not-read cases require the helper's typed `AVERROR_PATCHWELCOME`; malformed escapes
return `AVERROR_INVALIDDATA`. The tests of the decoder and of the command preserve that distinction.

## MPEG macroblock quantiser updates

The six `*-quantiser-{intra,zero-mv,motion}.m2v` fixtures are deterministic literal
streams written by `generate.sh`, under this repository's licence. They contain
three 32x16 MPEG-2 pictures at 25 fps, one slice per picture, with linear
quantisation, default matrices and the normal scan. They cover the three
macroblock quantiser-update branches in FFmpeg's `mpeg_decode_mb`, separately
from the slice quantiser check. [Issue 166](https://github.com/martinfrancois/seizurecheck/issues/166)
tracked this macroblock validation gap.

The slice quantiser code stays 2. In each control the first macroblock updates it
to 2; its damaged twin changes only that five-bit update from `00010` to `00000`.
Offsets are zero-based; bit positions count from the most significant bit.

| Branch | Macroblock type and pictures | Update starts | Control byte -> damaged byte |
| --- | --- | --- | --- |
| intra | `01`, quantiser plus intra, in three I pictures | byte 44, 78, 112, bit 1 | `8b` -> `83` |
| zero-mv | `00001`, quantiser plus pattern with implicit zero motion, in two P pictures after an I picture | byte 78, 107, bit 4 | `11` -> `10` |
| motion | `00010`, quantiser plus forward motion plus pattern, in two P pictures after an I picture | byte 78, 107, bit 4 | `21` -> `20` |

The first intra DC difference is +8. The first coded block has an escape with run
0 and level 16, followed by end-of-block. Each P macroblock codes only the first
luma block, CBP 32, and explicit motion components are zero. The second macroblock
is intact. P picture headers carry the fixed MPEG-2 forward range code 7; the
picture coding extension supplies the actual range code 1.

The controls decode three frames. The zero-update twins must be `Damaged` through
the public decoder and must give exit 2 without a verdict, JSON or HTML report.
The decoder before the zero-update helper correction accepts all three twins
without a diagnostic. These fixtures cover that correction only; they do not
establish that issue 166's other macroblock constraints have been checked.

H.262, February 2000, sections 6.2.5, 6.3.16 and 6.3.17 define the macroblock
update; section 7.4.2.2 and Table 7-6 mark zero forbidden. The controls' code 2
is permitted. The refusal requirement follows those clauses, not an assumption
that every value rejected at slice level must also be rejected in a macroblock.

## Macroblock syntax the standards forbid

37 literal streams written by `generate.sh`, under this repository's licence. Each `damaged-`
file holds one kind of macroblock syntax that ISO/IEC 11172-2 (MPEG-1) or ITU-T H.262 (MPEG-2)
forbids, and each `mpeg1-` or `mpeg2-` file is a control without it.
[ADR 0309](../../../../docs/adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md)
has the decision. The bytes come from the generator of the FFmpeg build seizurecheck links,
[`samples/mpeg-macroblock-syntax/generate.py`](https://github.com/martinfrancois/ffmpeg-decode-static/blob/main/samples/mpeg-macroblock-syntax/generate.py),
and four streams from the same builder with other rows.

Every stream is 64 pixels wide, 4 macroblocks, at 25 fps, with default matrices and one slice for
each macroblock row. The progressive streams have 48 lines and the interlaced ones 64. MPEG-2
states main profile at main level and 4 Mbit/s. Coded order is I, P, B. A predicted macroblock
has zero vectors and no coefficients, and an intra macroblock a DC coefficient in each block.

| File | What it holds | Clause | Result |
| --- | --- | --- | --- |
| `damaged-dual-prime-in-a-b-picture-both.m2v`, `-forward`, `-backward` | Interlaced frame pictures. One macroblock of the B picture has motion type 3, dual prime, predicted in both directions or in one | H.262 7.6.1: dual prime is for P pictures | Damaged |
| `mpeg2-frame-prediction-in-a-b-picture-both.m2v`, `-forward`, `-backward` | The same three streams with frame prediction in that macroblock | | 3 frames |
| `mpeg2-dual-prime-in-a-p-picture.m2v` | Dual prime in a macroblock of a P picture | | 2 frames |
| `mpeg2-dual-prime-in-a-p-picture-before-a-b-picture.m2v` | The same, with a B picture shown between the P picture and its reference | H.262 7.6.1 forbids it, and seizurecheck does not check it: ADR 0309 | 3 frames |
| `damaged-picture-ends-in-skipped-macroblocks-p.m2v`, `-b.m2v`, `-p.m1v`, `-b.m1v` | The last slice of the P or B picture ends in an address increment of 4 after its first macroblock, with no macroblock after it | H.262 6.1.2, ISO/IEC 11172-2 2.4.1: the last macroblock of a slice is not skipped | Damaged |
| `damaged-skip-past-the-picture-end.m2v`, `.m1v` | The same in a P picture with an increment of 9, more than the picture has left | The same | Damaged |
| `damaged-skip-short-of-the-picture-end.m2v` | The same with an increment of 3, which leaves one macroblock that the slice does not hold | H.262 6.2.5: a macroblock follows its address increment | Damaged, before ADR 0309 too |
| `damaged-skip-over-a-row-end.m2v` | The first slice of the P picture skips from its first macroblock to the first of the next row | H.262 6.1.2: a slice stays in one row | Damaged, before ADR 0309 too |
| `damaged-slice-over-a-row-end.m2v` | The first slice of the P picture holds 5 macroblocks | The same | Damaged, before ADR 0309 too |
| `damaged-skip-after-an-intra-macroblock-in-a-b-picture.m2v` | The last slice of the B picture skips two macroblocks after an intra one | H.262 6.3.17 | Damaged, before ADR 0309 too |
| `mpeg2-skip-inside-a-row-p.m2v`, `-b.m2v`, `mpeg1-skip-inside-a-row-p.m1v`, `-b.m1v` | The last slice skips two macroblocks between two coded ones | | 2 or 3 frames |
| `mpeg1-skip-over-a-row-end.m1v` | One slice for the P picture, with a skip over the end of a row, which MPEG-1 allows | | 2 frames |
| `damaged-macroblock-stuffing-p.m2v`, `-b.m2v` | The code `0000 0001 111` before the second address increment of the last slice | H.262 6.3.17 and D.9.2: MPEG-2 has no macroblock stuffing | Damaged |
| `mpeg2-without-macroblock-stuffing-p.m2v`, `-b.m2v` | The same pictures without the code | | 2 or 3 frames |
| `mpeg1-macroblock-stuffing-p.m1v`, `-b.m1v` | The same pictures with the code in MPEG-1, which has it | | 2 or 3 frames |
| `damaged-dc-below-zero.m2v` | Two I pictures. The first luma block has the DC value -1 | H.262 7.2.1: the DC lies in 0 to 2^(8 + intra_dc_precision) - 1 | Damaged |
| `damaged-dc-below-zero-at-10-bits.m2v` | The same at a DC precision of 10 bits | The same | Damaged |
| `damaged-dc-size-9.m2v`, `.m1v` | The DC goes from 255 to -1 through a differential of 9 bits | The same, and ISO/IEC 11172-2 2.4.2.8: MPEG-1 has the sizes 0 to 8 | Damaged |
| `mpeg2-dc-edges.m2v`, `mpeg1-dc-edges.m1v` | The DC values 0, 255 and 128 | | 2 frames |
| `mpeg2-dc-edges-at-10-bits.m2v` | The DC values 0, 1023 and 512 at a precision of 10 bits | | 2 frames |
| `mpeg1-dc-below-zero.m1v` | The DC value -1 through a differential of 8 bits. MPEG-1 states no range for it, and seizurecheck does not check it: ADR 0309 | | 2 frames |

The 15 files that are damaged since ADR 0309 decoded to their end with the FFmpeg build before
it, [v9.0.2-3](https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/v9.0.2-3), and
got a verdict. The tests in `tests/decode/macroblock_syntax.rs` name the error of each file and
the frames it gives before it, and the command tests require exit 2 without a verdict or a fresh
report.

## MPEG-2 frames coded as two field pictures

FFmpeg's MPEG-2 encoder writes frame pictures only, so these streams are written bit by bit:
`tests/support/field_pictures.rs` has the writer, the list of streams and the frames a decoder
that follows the standard shows for the sound ones. `examples/fixture_sources.rs` writes each as
`field-pictures/<name>.m2v` with a list of the names, and `generate.sh` copies the streams of
that list. Every macroblock is flat. An intra macroblock codes
one DC value for each plane, and a predicted one copies a macroblock of a reference field with a
zero vector or takes the average of two, so every sample is known without a decoder.
`tests/decode/field_pictures.rs` compares the decoded frames with those.

Each stream has 10 frames of 96 by 64 pixels at 25 frames per second, in open groups of I, B, B,
P, B and B frames, unless its row says otherwise. An I frame is an I field with a P field that
predicts from that I field alone.

| File | What it holds |
|---|---|
| `mpeg2-field-pictures-top-first.m2v` | the top field of each frame first |
| `mpeg2-field-pictures-bottom-first.m2v` | the bottom field first |
| `mpeg2-field-pictures-422.m2v` | 4:2:2 chroma |
| `mpeg2-field-pictures-with-i-fields.m2v` | I frames of two I fields, the bottom field first, 96 lines and so three macroblock rows a field |
| `mpeg2-field-pictures-with-skipped-macroblocks.m2v` | I and P frames only, with skipped macroblocks in the P fields |
| `mpeg2-field-pictures-of-two-sequences.m2v` | the stream with I frames of two I fields, twice: a sequence end code stands between two sequences, and 20 frames are shown |
| `unproven-p-field-picture-after-a-sequence-end-code.m2v` | the first file twice: the first frame after the sequence end code is an I field with a P field, which may read the last frame before the code |
| `mpeg2-field-pictures-top-first.mpg` | the packets of the first file in a program stream |
| `mpeg2-field-pictures-bottom-first.ts` | the packets of the second file in a transport stream |
| `mpeg2-field-pictures-top-first.mxf` | the packets of the first file in MXF, one frame to an edit unit |
| `mpeg2-field-pictures-top-first.mov` | the packets of the first file in MOV |
| `mpeg2-field-pictures-starting-with-an-open-group.m2v` | the second group and the third of a stream of 13 frames: the two B frames after its first I frame predict from the group that is gone and are left out, so 7 frames are shown |
| `mpeg2-field-pictures-stopping-after-a-first-field.m2v` | the first file without the second field picture of its last frame in coded order and without the sequence end code: 9 frames are shown and the decoder notes the cut |
| `damaged-field-picture-without-a-slice.m2v` | the second P field of the second frame in coded order has no slice on its first row |
| `damaged-field-picture-with-a-slice-cut-short.m2v` | the last slice of the first B field of the fourth frame in coded order ends after two of its six macroblocks. FFmpeg finds it when the second field starts |
| `damaged-second-field-picture-with-a-slice-cut-short.m2v` | the same in the second P field of the second frame, the last slice of its packet |
| `damaged-field-picture-with-slices-that-overlap.m2v` | in that P field the first slice ends after two macroblocks and a second slice of the last row codes four macroblocks again: the field has 12 macroblocks, as a whole one has, and FFmpeg refuses the slice that starts at macroblock 6 where macroblock 2 is next |
| `damaged-field-pictures-of-two-frames.m2v` | the second field picture of the second frame has another temporal reference than the first |
| `damaged-field-pictures-of-one-parity.m2v` | it says it is a top field, as the first is |
| `damaged-p-field-predicted-from-before-the-stream.m2v` | one macroblock of the P field of the first frame predicts from the field of its own parity, which no frame of the stream holds |
| `damaged-p-field-of-an-i-frame-predicted-from-the-frame-before.m2v` | one macroblock of the P field of the I frame that starts the second group predicts from the field of its own parity, which is in the P frame before. The standard lets that P field read the I field alone |
| `unproven-zeros-for-a-second-field-picture.m2v` | zero bytes stand where the second field picture of the second frame was |
| `unproven-zeros-for-a-first-field-picture.m2v` | zero bytes stand where the first field picture of the fourth frame was. FFmpeg's parser puts the second with the next sequence header into one packet |
| `unproven-b-field-pictures-first-in-a-group-marked-closed.m2v` | the stream that starts with an open group, with its groups marked closed: FFmpeg decodes the two B frames after the first I frame with a grey frame in place of the group before, and the check of that mark is for frame pictures |
| `unproven-sequence-end-code-between-two-field-pictures.m2v` | a sequence end code follows the first field picture of the fifth frame, so FFmpeg's parser puts each field picture in a packet of its own |

FFmpeg's `ffmpeg` program, libmpeg2 0.5.1 and the reference decoder of the MPEG Software
Simulation Group decode the sound streams to the same frames. Of the stream that starts with
an open group they also show the two B frames that are left out here, and not all to the same
samples. Why a frame of two field pictures
is read, and what stays refused:
`docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.

The transport stream, MXF and MOV fixtures give each frame a time, so seizurecheck also
measures their fields. The first coded field picture gives the order. Both field pictures
must be centered and pass the chroma check. The elementary `.m2v` streams have no container
timing, so seizurecheck measures frames only.

`mpeg2-field-pictures-field-patch-tff.{m2v,ts}` and `mpeg2-field-pictures-field-patch-bff.{m2v,ts}`
carry a white patch across 40% of the top field on a black frame at 160x64 and 25 frames per
second. The transport streams give the same 50 field samples from 25 frames as the frame-coded
`mpeg2-field-patch-{tff,bff}.ts` fixtures in the same order. See
`docs/adr/0414-the-field-model-admits-mpeg-2-field-pictures.md`.

## Lengths and names that contradict the file

The five AVI files are copies of `unstated-length-written-to-a-pipe.avi`, three Motion JPEG
pictures in chunks `00dc` at bytes 1248, 1576 and 1880.
`damaged-chunk-named-for-no-stream.avi` names the second chunk `0Xdc`.
`damaged-junk-chunk-holding-a-picture.avi` puts a chunk `JUNK` around the second chunk, so that
it holds the whole chunk. `damaged-junk-chunk-reaching-past-the-end.avi` names the second chunk
`JUNK` and gives it a length of 1,000,000 bytes. `damaged-cut-inside-a-packet.avi` is cut halfway
through the data of the third chunk, and `damaged-cut-inside-a-chunk-header.avi` 3 bytes into its
header. `damaged-chunk-named-for-no-stream-and-cut-inside-a-packet.avi` is the copy with the chunk
named `0Xdc`, cut as the first of these two, which is refused for the cut, at the packet FFmpeg
marks as corrupt. `damaged-list-movi-reaching-past-the-end.avi` gives the list `movi` a length
of 2,000 bytes, past the end of the file, and `damaged-chunk-reaching-past-the-list-movi.avi` a
length that ends it 100 bytes into the third chunk. `damaged-junk-chunk-holding-a-chunk-named-as-audio.avi`
puts a chunk `JUNK` around the second chunk renamed `00wb`, `damaged-junk-chunk-holding-a-palette-change.avi`
around it renamed `00pc`, a change of palette, `damaged-chunk-reaching-past-its-list-rec.avi`
a list `rec ` that states 100 bytes fewer than the second chunk in it needs, and
`damaged-list-shorter-than-its-type.avi` a list of 2 bytes, with the type `rec `, before the third
chunk. `damaged-avix-part-shorter-than-its-type.avi` puts there a part `AVIX` of 3 bytes, and
`damaged-list-inside-16-others.avi` 17 lists `rec ` inside one another around the third chunk.

`mpeg2-written-to-a-pipe.mxf` is three MPEG-2 pictures that FFmpeg wrote to a pipe; its header
gives 0 as the place of its footer, which is at byte 8704. `damaged-cut-inside-a-packet.mxf` is it cut halfway through the data of the third picture
item at byte 8192, and `damaged-cut-inside-a-key.mxf` 7 bytes into that item's key.
`damaged-fill-item-with-the-length-byte-80.mxf` and `damaged-fill-item-with-the-length-byte-89.mxf`
give the fill item after the third picture item, at byte 8435, the length byte 0x80, which FFmpeg
reads as 0, and 0x89, a length in 9 bytes, which FFmpeg does not read.
`damaged-fill-item-reaching-past-the-end.mxf` is `mpeg2-long.mxf` with a length of 1,048,576
bytes in the first fill item after its third picture; the footer its header states is still
there.

`damaged-missing-frame-after-a-data-partition.mp4` is `damaged-missing-frame.mp4` with an H.264
data partition A of frame number 4 in front of the frame after the gap, in the same sample, so
that the frame numbers show no gap. FFmpeg does not decode data partitions and logs that it does
not implement them.

`damaged-gif-behind-an-id3-tag.gif` is `gif-transparent.gif` behind an empty ID3v2.4 tag of
10 bytes.

## Transparency as a second coded picture

`vp9-alpha.webm` and `vp8-alpha.webm` are three 16-by-8 pictures of the yuva420p source, coded
by libvpx. Their track says `AlphaMode` 1, and every block carries the opacity as a second coded
picture in a block addition with `BlockAddID` 1. FFmpeg's own VP8 and VP9 decoders leave that
picture out, so both files are refused
([ADR 0331](../../../../docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md)).
`vp9-alpha-not-stated.webm` holds the packets of `vp9-alpha.webm`, with their block additions,
under a track that does not say `AlphaMode`. It is refused too.
`vp9-alpha-stated-without-alpha.webm` codes the opaque yuv420p source under a track that says
`AlphaMode` 1, with no block addition, as FFmpeg writes when it encodes a transparent WebM
again. It decodes to the frames of `vp9-420-8.webm`.
`vp9-block-addition-2.webm` is `vp9-alpha.webm` with the number 2 in place of 1 in its three
`BlockAddID` elements, at bytes 607, 849 and 997. Its colour planes are those of the yuv420p
source, so it decodes to the frames of `vp9-420-8.webm` as well.
`vp9-alpha-after-opaque-frames.mkv` is the three frames of `vp9-420-8.webm` and then the three
of `vp9-alpha.webm`, joined by FFmpeg in a Matroska file that is no WebM. Its first three frames
decode, and the packet of the fourth frame, at byte 848, is refused.

## Pixels that are not square

`fine-stripes-of-pixels-4-3.nut` and `fine-stripes-of-pixels-1-1.nut` hold 5 frames of 1440 by
1080 at 4 frames per second, vertical stripes of two light columns and one dark one, in FFV1. NUT
states the pixel shape exactly: 4:3 in the first, as HDV stores it, and square in the second.
The third column of each three is dark in both. In
`fine-stripes-of-pixels-4-3-first-column-dark.mp4` and `fine-stripes-of-pixels-4-3-second-column-dark.mp4`, in
H.264 without loss, it is the first and the second one.
`fine-slanted-stripes-of-pixels-4-3.mp4` holds 360 by 270 pixels of 4:3 with stripes that slant, three light and
three dark ones in every ten pixels of a row.
`coarse-stripes-of-pixels-10-11.nut` and `coarse-stripes-of-pixels-1-1.nut` hold 720 by 480
pictures with stripes 88 pixels a pair, of pixels 10:11 and square. `grey-pixels-5-1.nut` is a
grey picture of 16 by 16 pixels of 5:1, which stretches the picture more than seizurecheck does.
`apng-pixels-not-square.apng` is a grey animated PNG of 16 by 16 whose pHYs chunk states 2 pixels
per unit across and 1 down, which FFmpeg reads as pixels of 2:1 and the PNG specification as 1:2
([ADR 0436](../../../../docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md)).

## Turned and mirrored pictures

`display-rotation-90.mp4`, `-180`, `-270`, `-90-hflip`, `-180-hflip`, `-270-hflip` and
`display-rotation-0-hflip.mp4` hold the same 16-by-8 yuv444p picture, coded losslessly, under a
display matrix that the `ffmpeg` program wrote with `-display_rotation` and `-display_hflip`.
Each `-autorotated.mkv` beside it is the FFV1 picture that program shows for it, and the tests
compare every sample with it. `display-rotation-45.mp4` asks for a turn by 45 degrees, which only
a resampling shows, and `display-rotation-89.6.mp4` for one by 89.6 degrees, which the `ffmpeg`
program shows turned by 90.

`display-orientation-90.mp4`, `-180`, `-270`, `-0-hflip`, `-90-hflip`, `-0-vflip` and
`-90-vflip` hold the same picture with the turn stated in its stream instead: FFmpeg's
`h264_metadata` filter wrote a display orientation message into the first picture, and the
container has no display matrix. The `ffmpeg` program 9.0.2 shows each as the `-autorotated.mkv`
of the container's matrix that turns the same way, and the tests compare every sample with it.
`display-orientation-as-the-container.mp4` states the turn by 90 degrees both in the container
and in the stream. `display-orientation-90.hevc` is `hevc-bare.hevc` with a display orientation
message of the same turn that the script writes byte by byte before its first slice, as a prefix SEI unit of 11
bytes at byte 83. Four files ask for two turns and are refused:
`unproven-display-orientation-against-the-container.mp4` turns one way in the container and the
other way in the stream, `unproven-display-orientation-changes.mp4` joins three pictures that
ask for a turn by 90 degrees and three that ask for the turn the other way,
`unproven-display-orientation-after-none.mp4` three pictures without a message and three with
one, and `unproven-no-display-orientation-after-one.mp4` three with one and three without, the
fourth a key picture
([ADR 0432](../../../../docs/adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md)).

`portrait-flash`, `portrait-fine-stripes` and `portrait-coarse-stripes` are 30 frames of 540 by
960 at 25 frames per second: a block of 120 by 120 pixels flashing, horizontal stripes 2 pixels a
pair and vertical stripes 70 pixels a pair. Each comes as `-stored-upright.mp4` and as
`-stored-on-its-side.mp4` and `.mov`, the same frames turned clockwise to 960 by 540 with a
display matrix that turns them back, and as `-stored-on-its-side-with-a-display-orientation.mp4`,
where a display orientation message in the stream turns them back instead
([ADR 0365](../../../../docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md)).

## H.264 and HEVC recordings that start inside a stream

`h264-open-groups.ts`, `h264-closed-groups.ts`, `hevc-open-groups.ts` and
`hevc-closed-groups.ts` hold the same 24 frames of 96 by 64 at 25 frames per second, coded by
x264 or x265 in groups of 12 pictures with 3 B pictures, in a transport stream. In the files with
open groups the picture at frame 12 is an H.264 I picture after a recovery point message with a
recovery frame count of 0, or an HEVC clean random access picture, and the 3 B pictures after it
in the stream are shown before it and predict from frame 8. In the files with closed groups it
is an IDR picture. Each `-cut-inside.ts` keeps the first three transport packets, which hold the
tables, and goes on with the transport packet that starts the second picture of the stream, as a
recording that starts inside a broadcast does. `h264-open-groups-cut-at-frame-12.ts` goes on with
the packet of the picture at frame 12 instead. Each decodes to frames 12 to 23 of its whole
stream ([ADR 0443](../../../../docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md)).
`h264-without-a-start.ts` is a stream of one group, cut the same way, so it holds no picture that
decoding can start at and is refused. `damaged-h264-open-groups-cut-inside.ts` is
`h264-open-groups-cut-inside.ts` without the packets of the P picture at frame 16, a frame
missing after the start, which the frame numbers show.

`h264-interlaced-open-groups-cut-inside.ts` is the open H.264 stream coded as interlaced frames,
top field first, cut the same way. Its field pass shows the fields of frames 12 to 23, and none of
the three B pictures shown before frame 12, whose PES headers state earlier times.
`h264-open-groups-cut-inside.avi` is `h264-open-groups-cut-inside.ts` in AVI, with every packet
and an index that lists them all, and decodes to the same frames.
`h264-open-groups-cut-at-frame-12.mp4` is `h264-open-groups-cut-at-frame-12.ts` in MP4, whose
edit list starts at the time of frame 12, and decodes to the same frames.
`h264-open-groups-cut-at-frame-12-timecode-10h.mov` is the same stream in MOV with a timecode track
that gives 10:00:00:00 to its first picture, frame 9, and no edit list, so frame 12 has the timecode
10:00:00:03. Its copy that ends in `-and-edit-list` has an edit list too, and then no timecode.
`h264-open-groups-cut-inside.mp4` is `h264-open-groups-cut-inside.ts` in MP4, with every packet,
whose edit list starts at the time of the first packet, before frame 12, so it is refused.
`hevc-open-groups-cut-inside-ending-with-an-access-unit-delimiter.hevc` is the open HEVC stream
as a bare stream from its second picture, with an access unit delimiter and no picture at its
end. FFmpeg's parser logs it as an error while the file opens, and the file is refused.

Three files go on with a new sequence at frame 12 of the open HEVC stream, as where two recordings are
joined. In `hevc-joined-at-a-broken-link.hevc` and `.ts` the picture there is a broken link access
picture, and FFmpeg drops the three pictures shown before it. In
`hevc-joined-after-an-end-of-sequence.hevc` a unit that ends a sequence comes before it, and FFmpeg
drops two pictures that still waited to be shown as well.
In `hevc-end-of-sequence-behind-a-delimiter.hevc` that unit comes behind an access unit delimiter.
FFmpeg overlooks it and returns frame 12 before the frames 9, 10 and 11. Two MP4 files hold the stream
with the broken link access picture and an edit list:
`hevc-joined-behind-the-end-of-the-edit.mp4` shows frames 0 to 10, of which FFmpeg drops 9 and 10, and
`hevc-joined-before-the-start-of-the-edit.mp4` shows the frames from 12 on, all of which come back.

`hevc-pictures-further-out-of-order-than-stated.hevc`, `.ts` and `.mp4` hold the open HEVC stream with
sequence parameter sets that state 1 picture before one that is shown earlier, where the stream needs 2.
FFmpeg returns its frames in the order 0, 2, 1, 3, 4, 6, 5 and so on.
`hevc-more-pictures-to-keep-than-stated.hevc` states 4 pictures to keep, where the stream needs 5, and FFmpeg
returns the frames 0, 1, 2, 3, 4, 6, 8, 5, 7 and so on. All four are refused.

The VVC files hold 24 pictures of FFmpeg's `testsrc2`, encoded with VVenC. Up to 5 pictures come before one
that is shown earlier. `vvc.mp4` holds the stream twice, and `vvc-first-time-alone.ts` states a time for the
first packet alone. `vvc-pictures-further-out-of-order-than-stated.ts` and `.mp4` hold the stream with a
sequence parameter set that states 3 instead of 5. The transport stream again has one time. Both are refused.
So is `vvc-sequence-end-in-the-packet-before.ts`, 33 pictures with a clean random access picture in the 17th
packet and the end of a sequence behind the 16th.

FFmpeg leaves pictures out of five VVC files without a message.
`vvc-joined-without-the-pictures-that-wait.mp4` and `.ts` hold the stream of 24 pictures twice, and the first
picture of the second half says to leave out the pictures that still wait to be shown. Of these 5, FFmpeg
keeps the one with the same order count as that picture. In `vvc-joined-after-an-end-of-sequence.ts` the end
of a sequence stands in the 17th packet of the 33, before its clean random access picture. FFmpeg leaves out
the 15 pictures that follow it and are shown before it. `vvc-from-a-clean-random-access-picture.ts` starts at
that packet, so FFmpeg returns 2 of its 17 pictures. `vvc-from-a-gradual-decoding-refresh-picture.ts` starts
at the same place with a gradual decoding refresh picture, and only the last picture comes back.

Three pictures of the test picture with an ICC profile in each make the `mjpeg-icc-*.avi`, `tiff-icc-*.mov` and
`jpeg2000-icc-*.mov` files. `display-p3` and `linear` in the name is the profile (Compact ICC Profiles Display P3 v4
and scRGB v2), and `changes` has sRGB v4 in two pictures and Display P3 in the third. The JPEG pictures of
`mjpeg-icc-display-p3.avi` hold their profile in two parts, the second part first.
`mjpeg-icc-part-missing.avi` holds only the first part, and
`mjpeg-icc-part-missing-beside-one-in-the-track.mov` has the same pictures and sRGB v4 in the track. The pictures of
`jpegls-icc-part-missing.avi` hold it too and are coded as JPEG-LS, which FFmpeg reads with the same code.
`mjpeg-icc-in-the-first-picture-alone.avi` has pictures without a profile after the first. Each packet of
`mjpeg-icc-in-one-field-alone.avi` holds two pictures, which FFmpeg weaves, and the first of them has the profile.
`webp-icc-linear.webp` is three still WebP files after each other, each with the profile scRGB v2.
`jpeg2000-icc-in-the-sample-entry.mov` is `jpeg2000-without-a-profile.mov` with the Display P3 profile in a `jp2h` box
of the sample entry. The files `jpeg2000-icc-in-the-stream-header` are copies of it by FFmpeg, which writes that box
into the header of the Matroska track and into a `glbl` box of the MOV track.
`jpeg2000-icc-beside-another-in-the-track.mov` is `jpeg2000-icc-display-p3.mov` with sRGB v4 in the track, and
`jpeg2000-icc-in-the-stream-header-beside-another-in-the-track.mov` is the copy in MOV with sRGB v4 there.

`qtrle-icc-display-p3` and `qtrle-icc-linear` are three grey frames of QuickTime Animation in MOV and in Matroska. The
header of the stream is the whole sample entry of a MOV track, which holds the profile Display P3 v4 or scRGB v2.
`qtrle-icc-beside-another-in-the-track.mov` is the first of them in MOV with sRGB v4 in its track. The entry in the
header of the files `qtrle-icc-beside-other-tags` has the profile Display P3 v4 and the tags of BT.709. The entry in
the header of the files `jpeg2000-icc-in-a-sample-entry-in-the-stream-header` is that of
`jpeg2000-icc-in-the-sample-entry.mov` with colour tags beside its `jp2h` box. Its copy in MP4 has the entry in a
second `esds` box. FFmpeg reads such a header there and no longer writes one. The pictures of the files
`mjpeg-icc-beside-tags-in-the-stream-header` hold the profile Display P3 v4, and the entry in the header has the tags
of BT.709.

Four files of 25 frames code each field in Motion JPEG. The field coded first is lit in a patch of 40 % of the picture
and the other is dark, so all frames are the same. In `mjpeg-field-patch-bff.avi` and `mjpeg-field-patch-tff.mov` each
packet holds two JPEG pictures. `mjpeg-b-field-patch-tff.mov` has them in format B, which the generator makes from the
JPEG pictures, because FFmpeg does not write it. `mjpeg-avid-field-patch-tff.mov` has Avid's codec tag `AVRn` and one
picture for both fields, with a restart marker between them. `mjpeg-field-colours-tff.mov` holds two frames with a red
field and a blue one in 4:2:0, the red one coded first. `mjpeg-field-colours-bff.avi` has the same packets, which FFmpeg
weaves the other way round there. The pictures of `mjpeg-field-colours-avid-tff.avi` hold Avid's comment for PAL, and
those of `mjpeg-field-colours-upside-down.avi` a comment that makes FFmpeg turn the frames upside down.
`mjpeg-second-picture-not-shown.avi` has the same packets too and states the height of one picture, so FFmpeg shows the
red one alone. `mjpeg-b-one-field-in-a-packet.mov` has one field in each packet, in format B.

Six files hold uncompressed Avid video, whose pictures store one field after the other. In `avrn-field-patch-bff.avi`,
`avui-field-patch-tff.avi` and `avui-field-patch-tff.mov` the first one is lit in a patch of 40 % of the picture and the
other is dark, in 25 equal frames. `avrn-field-colours-bff.avi`, `avrn-field-colours-tff.avi` and
`avui-field-colours-bff.mov` hold two frames with a red field and then a blue one. The configuration of the `AVRn` files, which the generator writes, and the 486 rows of
the `AVUI` file say which rows the first field fills. `avui-of-whole-pictures.mov` is a copy of the last with an atom
that says that each picture is whole. The generator puts the box with the field order of the MOV files to where FFmpeg
reads it.

Nine files hold pictures that say in their own header whether they hold two fields, in codecs whose decoders do not
mark the frame. `canopus-hq-field-strobe-tff.avi` and `canopus-hq-field-strobe-bff.mov` have light top rows and dark
bottom rows in 25 equal frames, and state either field as the first. `canopus-hq-field-strobe-tff.mxf` holds the
pictures of the first one, written over those of a ProRes file, because FFmpeg writes no Canopus HQ to MXF. `canopus-hq-of-whole-pictures.avi` has the same rows
and states whole pictures. The two fields of `speedhq-two-fields.avi` and `magicyuv-two-fields.avi` are light and dark
too, and their pictures state no order. `aic-two-fields.mov`, `aic-two-fields-with-an-order.mov`, whose track states the
top field as the first, and `aic-of-whole-pictures.mov` are grey. FFmpeg has no encoder for Canopus HQ and
Apple Intermediate Codec, so the generator writes these pictures bit by bit. The other two come from FFmpeg's encoders
of whole pictures and get their fields from the generator.

`h264-field-pictures-from-a-recovery-point.h264` codes each frame as two field pictures, which x264
does not write, so `examples/fixture_sources.rs` writes it bit by bit. It starts at an I field behind
a recovery point message, and the P fields after it list more references than the file holds up to
its fourth frame. Each field has one level of its own.
`damaged-h264-field-pictures-field-lost-at-the-start.h264` and
`damaged-h264-field-pictures-field-lost-later.h264` are such streams without the bottom field of one
frame, and are refused: FFmpeg drops that frame, and the frame numbers show no gap.
`damaged-h264-field-pictures-top-field-lost-at-the-start.h264` lost a top field instead, the first of
its frame. `damaged-h264-field-pictures-two-fields-lost-around-number-0.h264` has 18 frames and lost the bottom
field of the one with the frame number 15 and the top field of the one after it, with the number 0. FFmpeg leaves
out both frames.

`h264-order-count-starts-again-at-the-first-picture.h264` and
`h264-order-count-starts-again-at-the-second-picture.h264` come from the same code. They hold 12 frames of
one picture each behind a recovery point message. The picture in the name marks every earlier one as
unused for reference, and the pictures after it have lower order counts than the first. No picture is
left out.

Five more streams of the same code start at an IDR picture and hold frames of one picture each. The names of
three start with `h264-pictures-further-out-of-order-`. They hold the same 13 pictures: six in the order they
are shown in, then two that come after pictures shown later. The first, `later.h264`, states that at most two
pictures are out of order, `later-without-a-limit.h264` states nothing, and `than-stated.h264` states one, so
FFmpeg drops a picture. In `h264-order-count-starts-again-below-a-picture-before.h264` the picture that marks
every earlier one as unused states a lower order count than the one before it, and FFmpeg drops it. In
`h264-order-count-starts-again-half-a-turn-away.h264` FFmpeg counts the first picture after such a one a whole
turn higher than the next ones, which it drops. The two files whose names start with
`h264-order-count-starts-again-in-a-second-field-` are such streams whose third frame is two field pictures, of
which the second starts the count again. FFmpeg returns all their pictures, one of them in the wrong place. In
`h264-order-count-starts-again-in-a-first-field.h264` the first of the two does, so the second has the frame number
0. In `damaged-h264-order-count-starts-again-in-a-first-field-and-the-second-keeps-its-number.h264` the second
states the number 2 as well, and FFmpeg leaves out the frame. The two files whose names start with
`h264-field-and-frame-pictures-before-` go on with one of the streams after `h264-field-and-frame-pictures.h264`,
which states that no picture is out of order.

Four more start at an IDR picture and hold frames of one picture each. In `h264-picture-15-places-late.h264`
the picture shown second comes after 15 that are shown later, which FFmpeg puts right, and in
`h264-picture-16-places-late.h264` after 16, which FFmpeg does not. The other two state no order counts, so
their pictures are shown in the order they come in, and skip frame numbers.
`h264-frame-numbers-start-again-from-zero.h264` skips every second one, so its numbers go from 14 to 0.
`h264-frame-numbers-skip-the-zero.h264` skips two of three, so they go from 15 to 2, and FFmpeg puts the pictures
in another order.

`h264-field-and-frame-pictures.h264` starts at an IDR picture and repeats a round of four frames: two of
two field pictures each, one of field pictures that no other frame depends on, and one coded as a single
picture. Its copies in `.ts` and `.mp4` have a packet for each picture. The files whose names start with
`damaged-h264-field-and-frame-pictures-` lost one field each. FFmpeg drops the frame and logs nothing,
or a message about a reference picture in the copy that lost the first field of a reference frame.

## Animated images without colour tags

`untagged-flash-lossy.webp`, `untagged-flash-lossless.webp` and `untagged-flash.avif` change ten times
a second between black and a grey at 0.361 of the range, and state neither primaries nor a transfer
function. The change is above the limit of 20 cd/m2 on the sRGB curve and below it on a BT.1886
display. The first and the last store Y'CbCr. In each light frame of the lossless WebP, every
pixel has red, green and blue values of 92. The grey of `untagged-darker-flash.avif` is at 0.345.
Its change is below the limit on the sRGB curve and above it in the table that Ofcom gives for
television.

## Picture sizes that change

`vp8-picture-grows-partway.webm` and `vp8-picture-shrinks-partway.webm` hold four frames of 64 by 48
pixels and four of 96 by 72 pixels, in the two orders. The whole picture goes between black and grey
in each frame, at 10 frames a second, so only both parts together exceed three flashes in a second.
`vp8-picture-grows-twice.webm` goes on with four frames of 128 by 96 pixels.
`h264-columns-shrink-partway.h264` has columns that are black and white in turn, one pixel wide, first
in 96 by 72 pixels and then in 64 by 48. The `h264-columns-of-` files have a second of such columns before
a second of larger grey pictures whose pixels are not square: 480 by 270 square pixels before 640 by 540 of
3:2, and 360 by 270 before 480 by 360, both of 4:3.
In `h264-flash-in-every-second-row-before-larger-pictures.h264` every second row of the top 60 % of 1280 by 720
pixels flashes for two seconds, 30 % of the picture, and five black pictures of 1920 by 1080 follow. In
`h264-flash-in-every-second-column-of-pixels-3-2.h264` every second column does so, in 1280 by 1080 pixels of
3:2. `h264-slanted-stripes-before-larger-pictures.h264` has a second of still stripes in 320 by 180 pixels, one
pixel light and eleven dark, that slant by a pixel from row to row, and then a second of black pictures of 480 by
270.

The files whose names start with `h264-portrait-with-a-flash-in-its-` hold two seconds of 360 by 640 pixels, of
which a part flashes: a block of 129 by 129 pixels, one of 59 by 59, the top 30 %, or a block of 97 by 79 or
105 by 73 pixels, just under and just over a quarter of the window of WCAG. The tests join them with
`h264-landscape-black.h264`, two seconds of 640 by 360 black pixels, in both orders, and with
`h264-bt601-landscape-black.h264`, the same in BT.601, which changes the shape and the colours together.

Seven files are parts for videos whose colours change, 64 by 48 pixels at 10 frames per second. The tests join
them in both orders:

- `h264-bt601-flash-of-grey.h264` and `h264-bt709-flash-of-grey.h264` hold four frames that go from black to grey
  and back, too few to fail for on their own.
- `h264-bt601-flash-of-red.h264` goes between two colours of one luminance for two seconds, one of them a red. The red
  is saturated in the 525-line primaries it is stored in, and not in those of BT.709.
- `h264-bt709-flash-of-red-between-stills.h264` does so in BT.709 with a red that is not saturated there, and is
  in the 525-line primaries. A second and a half of still pictures comes before and after it.
- `h264-bt601-still.h264` and `h264-bt709-still.h264` hold two seconds of one colour, and
  `h264-bt2020-pq-still.h264` four frames in BT.2020 with the PQ transfer function.

The other files flash in the same way and are refused, most of them at their fifth frame:

- `vp8-picture-changes-shape-partway.webm` goes from 64 by 48 to 96 by 64 pixels. It is refused unless the
  frames may hold pictures of several shapes.
- `vp8-picture-widens-twice.webm` goes from 200 to 202 and 204 by 100 pixels, less than 1 part in 100 at a
  time. It is refused at the size of its last pictures, at its first frame.
- `h264-interlaced-picture-grows-partway.h264` is interlaced. In
  `vp8-interlaced-track-picture-grows-partway.mkv` only the track says so. Both are refused at the new size and
  read at it.
- `h264-untagged-picture-grows-to-hd.h264` states no colours and goes from 480 to 720 lines. It is refused at the
  new size and read at 720 lines, in the colours of either part.
  `h264-icc-display-p3-grows-to-hd.mov` holds the same pictures and an ICC profile of Display P3, so the two parts
  differ in the matrix alone.
  `h264-untagged-picture-changes-shape-from-hd.h264` goes from 48 by 720 to 64 by 48 pixels, which changes the
  shape and the colours.
- `mjpeg-larger-pictures-with-a-pixel-shape.mkv` states in the headers of its larger pictures that their
  pixels are twice as wide as high.
- Three files start with eight large pictures and are refused at the ninth, which is smaller. The fifth to the
  eighth are not like the first four: in `h264-pixel-shape-changes-before-smaller-pictures.h264` and
  `h264-pixel-shape-changes-and-stays-in-smaller-pictures.h264` their pixels are 4:3, which the smaller pictures
  of the second file keep, and in
  `mjpeg-pixel-shape-before-smaller-pictures.mkv` their headers state pixels twice as wide as high.
- `mjpeg-pixel-shape-before-another-shape.mkv` is like the last of those, and its last four pictures have another
  shape.

`h264-interlaced-pictures-before-smaller-ones.h264` flashes too. It holds four progressive pictures, four
interlaced ones and four smaller progressive ones, and is read.

A seek to the last part of three more files passes over a header, because its key frame does not repeat it. All are
read:

- `h264-pixel-shape-in-a-header-that-is-not-repeated.flv` holds four pictures with pixels of 4:3 and eight as
  large with square ones, and flashes from the start.
- `h264-crop-in-a-header-that-is-not-repeated.flv` holds four pictures of 128 by 96 pixels and 58 that a header
  crops to 64 by 48. The part inside the crop flashes from the 40th picture on, and the part around it stays grey.
- `h264-moved-crop-in-a-header-that-is-not-repeated.flv` holds the same stored pictures. The header of the first four
  shows their right half, which stays grey, and the header of the next 58 their left half. Every frame has 64 by 96
  pixels.

Fifteen transport streams hold interlaced H.264, all but two at 25 frames per second, whose fields change 50 times
a second:

- In the three `h264-interlaced-field-colours-` files the upper field of each of the four pictures has one colour and
  the lower one another. The last two pictures are larger, smaller, or larger and in BT.709 after BT.601.
  `h264-interlaced-field-order-changes.ts` holds such pictures of one size, and the lower field comes first in the
  last two. `h264-interlaced-colours-change-at-29.97.ts` goes from BT.601 to BT.709 at 29.97 frames per second.
  `h264-interlaced-gap-before-larger-pictures-at-29.97.ts` does so with six pictures before and six larger ones after,
  and has no picture for one period between them.
- `h264-interlaced-flash-at-the-end-of-64-lines.ts` in BT.601 ends with four fields that are grey and black in turn
  on three quarters of the picture, and `h264-interlaced-flash-at-the-start-of-96-lines.ts` in BT.709 starts with
  four. Neither fails a rule set.
  `h264-interlaced-flash-across-larger-pictures.ts` joins the two.
- `h264-interlaced-red-fields.ts` is a second of BT.601 whose fields go between a red and another colour of the
  same luminance. In the files whose names start with it a second of black pictures comes before or after it:
  larger ones in BT.709, ones of 16:9 where the red ones are 4:3, and larger progressive ones.
- `h264-interlaced-bt709-red-fields-before-larger-pictures.ts` does so in BT.709, with a red that only the
  primaries of 525 lines count as saturated. A second and a half of black pictures in BT.709 comes after it, and
  then larger black ones in BT.601.

`mpeg2-interlaced-before-progressive-pictures.ts` is three interlaced pictures and three progressive ones of one size,
in one interlaced sequence.

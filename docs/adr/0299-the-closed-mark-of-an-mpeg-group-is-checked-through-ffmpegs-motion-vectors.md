---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The closed mark of an MPEG group is checked through FFmpeg's motion vectors

Narrowed by [ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md): FFmpeg's
MP4 reader now ignores the edit list, starts at the first picture and marks no packet as discarded
for an edit. The decoder checks the B pictures before the start of an edit as they come, without
clearing a mark, and the edit list seizurecheck applies leaves them out.

## Context and Problem Statement

An MPEG-1 or MPEG-2 stream can start with an I picture and then B pictures that are shown before
it, before the stream's second I or P picture. When the group header sets `closed_gop`, FFmpeg
decodes those B pictures with a grey frame in place of the picture before the group, which it has
not decoded. The picture is right only if the mark is true: no macroblock of those B pictures
predicts forward.
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md) took the
mark at its word, and every verdict on such a stream listed the interpretation
`closed-gop-flag-taken-at-its-word`. A stream whose mark is false got a verdict on pictures that
are partly grey.
[Issue 136](https://github.com/martinfrancois/seizurecheck/issues/136) asks for the mark to be
checked. ADR 0186 named two ways: read the macroblock layer, or take FFmpeg's motion vector
export once it is shown to cover every macroblock, skipped ones included. A third is a check
inside seizurecheck's patched FFmpeg, as the macroblock checks of
[PR 263](https://github.com/martinfrancois/seizurecheck/pull/263) are.

How does seizurecheck find out whether a B picture decoded with that grey frame reads from it?

## Decision Drivers

* Correctness first: every macroblock counts, the skipped ones of a B picture, which copy the
  prediction of the macroblock before, field prediction, MPEG-1, and intra macroblocks, which
  predict from nothing.
* The check must judge the pictures FFmpeg decoded, not a second reading that could differ from
  it.
* The less patch seizurecheck carries in its FFmpeg build, the less each FFmpeg update costs.
* The pixels of every file that decodes today stay the same.

## Considered Options

* seizurecheck reads the macroblock layer itself
* FFmpeg's motion vector export (`AV_CODEC_EXPORT_DATA_MVS`)
* A check inside the patched FFmpeg

## Decision Outcome

Chosen option: "FFmpeg's motion vector export (`AV_CODEC_EXPORT_DATA_MVS`)", because it is drawn
from the macroblock types FFmpeg decoded with, skipped macroblocks included, it named every
macroblock that predicts in each measured stream, and it needs no patch.

The decoder opens MPEG-1 and MPEG-2 video with `export_side_data=mvs`. seizurecheck's parser of the
stream already finds, in decoding order, each B picture that stands before the stream's second I
or P picture in a group marked closed (`ForwardReference::GreyForAClosedGroup`), and the decoder
marks the packet that holds it. FFmpeg returns a B picture as soon as it has decoded it, so the
next frame FFmpeg returns after such a packet is that picture. When it carries a vector whose
`source` is below 0, a prediction from the picture shown before, the file is damaged, with the
message "a B picture at the start of the stream predicts from a picture before its group of
pictures, which was not decoded, although the group is marked closed". The picture may be in
the file but before the key frame where an MP4 edit list makes FFmpeg start. Such a frame
without vectors seizurecheck can read is not read: FFmpeg attaches none to a picture of intra
macroblocks only, and none when it cannot allocate them, and seizurecheck cannot tell the two apart.
When the next frame is another one, or the stream ends first, the file is not read either. The
first frame of another type than B ends the export, and the decoder then clears the flag. A
stream whose B pictures predict backward only gets its verdict with no interpretation about the
mark. In an open group FFmpeg leaves those B pictures out, as before.

The check follows the parser, not the order of the frames FFmpeg returns, because of MP4 edit lists.
FFmpeg starts reading an MP4 file without fragments near the start of its edit list, at a key frame
where it finds a fitting one, else at a picture at or before the start, or at the first picture, and
hands the packets before the start to the decoder without returning a frame for them
(`AV_PKT_FLAG_DISCARD`, `decode_simple_internal` in `libavcodec/decode.c`). A file that stores I0 P3
B1 B2 and starts at B1 returns B1 first, and B1 rightly predicts from I0, which FFmpeg decoded. A B
picture marked closed in a packet before the start is checked too: an edit may start inside the time
the picture is shown for, and FFmpeg still leaves it out (`mov_fix_index` in `libavformat/mov.c`
marks a sample by its start). The decoder clears `AV_PKT_FLAG_DISCARD` on that packet so that FFmpeg
returns the frame, checks it, and then leaves it out as FFmpeg would have. A cut that keeps such a
group, whose hidden B pictures predict from their group only, still decodes.

### Consequences

* Good, because a stream whose closed mark is false for a B picture the decoder decodes before its
  second I or P picture gets no verdict, and the interpretation `closed-gop-flag-taken-at-its-word`
  is gone: the mark is checked wherever FFmpeg would decode with the grey frame. A false mark later
  in the stream changes nothing here: FFmpeg holds two decoded reference pictures by then and
  predicts from them, not from a grey frame.
* Good, because the XDCAM HD422 sample of FFmpeg's test suite that ADR 0186 cited keeps its pass,
  now with no interpretation about the mark.
* Good, because the pinned digest of every fixture that decoded before is unchanged, except one:
  the earlier fixture with a false mark, renamed
  `damaged-b-picture-first-in-a-group-marked-closed.m2v`, decoded to a digest and is now
  `refused`.
* Bad, because a stream whose first B pictures in a closed group hold intra macroblocks only gets
  no verdict, although its mark is true. FFmpeg 8.1.3, the encoder of `generate.sh`, codes no
  intra macroblock in a B picture, even for B pictures that are negated or random noise, so the
  fixture for the case has a B picture written by hand. No test reaches a marked B picture that
  FFmpeg does not return next: no stream at hand makes FFmpeg do that.
* Bad, because the check rests on how FFmpeg 9.0.2 fills the export. A new FFmpeg version needs
  the fixtures of this record to pass again, which the digest test and the tests below do, and
  the measurement of skipped macroblocks below to be repeated.
* Bad, because the decoder now keeps a motion vector table for each MPEG picture. FFmpeg's error
  concealment uses it, so where a slice is missing it no longer logs `Warning MVs not available`
  as [ADR 0172](0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md)
  describes. The packet is still refused, by `explode` (ADR 0186), with FFmpeg's message
  "Invalid data found when processing input".
* Neutral, because the export costs about 1 % of the decoding time of the MPEG clips of the
  reference set once the check ends, and about 5 % without the flag cleared.

### Confirmation

* `a_b_picture_that_predicts_from_before_a_group_marked_closed_is_damage` and
  `a_b_picture_before_the_second_reference_picture_is_decoded_only_in_a_closed_group` in
  `crates/seizurecheck-decode/tests/decode/mpeg_set.rs`.
* `b_pictures_shown_to_predict_backward_in_a_closed_group_rest_on_no_interpretation` in
  `crates/seizurecheck-cli/tests/reports.rs`, and
  `a_b_picture_that_predicts_from_before_a_group_marked_closed_gets_no_verdict` in
  `crates/seizurecheck-cli/tests/cli.rs`.
* `a_b_picture_without_motion_vectors_first_in_a_closed_group_is_not_read` in
  `crates/seizurecheck-decode/tests/decode/mpeg_set.rs`, with
  `unproven-b-picture-of-intra-macroblocks-first-in-a-closed-group.m1v`.
* `pictures_before_the_start_of_an_edit_list_may_be_predicted_from` in
  `crates/seizurecheck-decode/tests/decode/mpeg_set.rs`. Before the check followed the parser, its
  first file was refused as damaged. The damage test above holds the file whose edit list hides
  B pictures with a false mark.
* `a_frame_is_marked_damaged_by_its_flag_or_its_error_flags` in
  `crates/seizurecheck-decode/src/ffi/mod.rs`, for the two damage marks of a frame. That
  `check_grey_b` refuses a marked B picture with either mark before it reads the vectors, hidden
  or not, has no test: no file at hand makes FFmpeg mark one.
* `a_leading_b_picture_is_judged_by_the_sources_of_its_vectors` in
  `crates/seizurecheck-decode/src/ffi/mod.rs`, for a frame without vectors and for bytes that are not
  whole vectors, and
  `a_b_picture_before_the_second_reference_picture_of_a_closed_group_is_sent_marked` in
  `crates/seizurecheck-decode/src/stuffing.rs`.
* The seven fixtures that `closed_group` in `crates/seizurecheck-decode/tests/fixtures/generate.sh`
  makes, a true and a false mark each in MPEG-1, in MPEG-2, and in interlaced MPEG-2 whose B
  pictures have macroblocks with field prediction, and an MPEG-2 stream with a false mark whose B4
  predicts from I6 only and B5 from the picture before the group, the three that `edited_mp4` makes,
  and their lines in `digests.txt`.

## Pros and Cons of the Options

### seizurecheck reads the macroblock layer itself

A reader in seizurecheck walks each slice of those B pictures macroblock by macroblock and reads
`macroblock_type`. To find where a macroblock ends it has to read its motion vectors, its coded
block pattern and its coefficients.

* Good, because it depends on no decoder.
* Bad, because it is most of a decoder: the variable-length tables of both standards, the field
  and dual-prime forms, and the escapes of MPEG-1.
* Bad, because it reads what the standard says, not what FFmpeg decoded. Where FFmpeg reads a
  damaged slice leniently, the two can disagree, and the verdict rests on FFmpeg's pictures.

### FFmpeg's motion vector export (`AV_CODEC_EXPORT_DATA_MVS`)

FFmpeg attaches to each frame it returns while decoding one `AVMotionVector` for each prediction of
each macroblock, with `source` -1 for the picture shown before and +1 for the one after, and none
for an intra macroblock (`ff_print_debug_info2` in `libavcodec/mpegutils.c`). It attaches none to a
reference picture it holds back until the stream ends and returns then; the check reads B pictures
only.

* Good, because it reads `mb_type` of the decoded picture. For a skipped macroblock of a B
  picture `mpeg_decode_mb` in `libavcodec/mpeg12dec.c` copies the type of the macroblock before,
  the same macroblock whose prediction directions the motion compensation keeps, and refuses a
  skip after an intra macroblock. So the export holds the directions FFmpeg predicted with.
* Good, because it needs no patch, and the check stays in seizurecheck's decoder.
* Good, because the measurements below show it names every macroblock that predicts, in each
  measured stream. Field prediction marks the type 16x8 and interlaced and exports two vectors per
  direction. For dual prime FFmpeg takes the directions from the macroblock type too (`HAS_MV` in
  `mpeg_decode_mb`).
* Bad, because it is FFmpeg's debugging output, whose form may change in a later version. The
  fixtures catch a change that reports a prediction from the picture before the group in a checked B
  picture of a true-mark fixture, or hides every such prediction of a B picture that a false-mark
  fixture is refused at. They do not catch one that leaves out some of those predictions, such as
  the vectors of skipped macroblocks, while others of the same picture remain, one confined to the B
  pictures after the first refused one, which the decoder does not reach, nor one that adds a
  prediction from before the group to a picture that has one already.

### A check inside the patched FFmpeg

A fourth patch to seizurecheck's FFmpeg build fails a B macroblock whose forward prediction reads
the grey frame (`last_pic` marked `dummy`).

* Good, because it is the most direct test: it looks at the reference the motion compensation
  reads.
* Bad, because it needs a patch, a record and C tests in the helper repository, a release on
  eight targets and a new pin, and the patch has to be carried to each FFmpeg version.
* Bad, because the export already gives the same answer from the same table.

## More Information

The predictions were written down before the run that separates the ways, and the run used
seizurecheck's FFmpeg 9.0.2 build of helper release v9.0.2-3 on 2026-11-30:

* The B picture of the earlier fixture with `closed_gop` set by hand, now
  `damaged-b-picture-first-in-a-group-marked-closed.m2v`, exports 5 vectors from the past and 3
  from the future over all 8 of its macroblocks.
* A still grey MPEG-2 stream of 128 by 64 pixels: every B picture exports a vector at each of its
  32 macroblocks, while FFmpeg's `debug=skip+mb_type` marks 24 of them skipped. An MPEG-1 stream
  and an interlaced MPEG-2 stream with field prediction export every position too.
* The luma of every frame is the same with the export on and off, and so is the digest of every
  fixture of `digests.txt`.
* `mxf/omneon_8.3.0.0_xdcam_startc_footer.mxf` of FFmpeg's test suite (SHA-256
  `adf42307f23eda78b4986ddb73cddfae5db738fb4c35e6e9ed2fded4bc119ba4`):
  its first two frames are B pictures with no vector from the past, so its mark is true. The new
  build passes it under every rule set and lists no interpretation about the mark. The file has
  no licence statement, so it is not in the repository.
* The MPEG clips of the reference footage return no B frame before their first I or P frame, so
  their reports do not change.
* A first version of the check took the B frames FFmpeg returned before any other frame for the
  ones decoded with the grey frame. A review found two MP4 files where that is wrong, and the
  command built from that version and from `main` before this change ran on both. The file
  that stores I0 P3 B1 B2 and starts at B1 was refused as damaged by that version and passed on
  `main`. The file that stores I6 B4 B5 in a group marked closed with a false mark and starts at
  I6 passed on both, with `closed-gop-flag-taken-at-its-word` on `main`. The check now follows
  the parser and checks the hidden pictures too: the first file passes, the second is refused as
  damaged, the same group with a true mark passes, and the XDCAM sample above, run with the
  command's defaults, passes again with no interpretation about the mark.

Decoding speed of `examples/decode_speed.rs` in a release build in the container of `ci/run`, on
4 of the 24 processors of an Intel Core Ultra 9 285, six interleaved runs of each build, frames
per second: `car-park-portrait-25fps.mpg` 665.7 without the export, 628.1 with it,
657.8 with it cleared after the check; `iss-lab-interlaced-sd.mpg` 720.5, 687.5 and 712.9.

Look at this record again when seizurecheck moves to another FFmpeg version, or reads field pictures
([issue 104](https://github.com/martinfrancois/seizurecheck/issues/104)): in a field picture a
skipped macroblock of the second field reads its type from the other field's row
(`mpeg_decode_mb` in `libavcodec/mpeg12dec.c`), which these measurements do not cover.

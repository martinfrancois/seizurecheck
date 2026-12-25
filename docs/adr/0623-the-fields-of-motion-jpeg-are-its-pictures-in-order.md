---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The fields of Motion JPEG are its pictures, in the order in which they are coded

## Context and Problem Statement

Interlaced Motion JPEG codes each field as a JPEG picture of half the rows, and a packet holds the two pictures of a
frame one after the other (QuickTime File Format, "Motion-JPEG"). FFmpeg weaves them into a frame and does not mark it
as interlaced: `ff_mjpeg_decode_sof` sets the flag and then clears it together with the picture buffer. So seizurecheck
called such a file progressive, measured the woven frames alone, and did not name flashes between the fields as not
checked ([issue 986](https://github.com/martinfrancois/seizurecheck/issues/986)). How does it find the fields, and
which one comes first?

## Decision Drivers

* A flash between the fields must be found, or named as not checked.
* The field that comes first in time decides the count of the flashes. Which rows it fills matters little, because
  a wrong choice moves each field by one row.
* The reading of the pictures must follow FFmpeg, which makes the frames.

## Considered Options

* The order in which the fields are coded
* The order that the pictures or the container state, and no measurement without one
* Name flashes between the fields as not checked, and do not measure them

## Decision Outcome

Chosen option: "The order in which the fields are coded", because it is in every file, and it is the order in time
unless the file says otherwise.

* **Two fields.** A frame holds two fields where the first picture of its packet has fewer than three quarters of the
  rows of the frame. FFmpeg makes this test on the first picture of the stream, with the height that the container
  states, and the height of the frames it returns shows what it found. It covers the two forms of Motion JPEG, with
  JPEG markers and with the offsets of format B, and Avid's codec tag `AVRn`, which codes both fields in one picture. A
  frame of Media 100 video always holds two fields.
* **Order.** The field model of [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) shows
  the field coded first, then the other. The JSON report gives `coded_order` as the origin of the order. The rows of
  that field are those FFmpeg gives it: the bottom ones where the container states the bottom field first and where a
  file with the codec tag `MJPG` states no order, and else the top ones. The configuration of an Avid file and the
  comment `AVID` in a picture go before that.
* **Another order in the container.** Where a MOV or MP4 track states that the other field is shown first, the report
  names flashes in that order as not checked, as
  [ADR 0428](0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md) has it for other codecs.
* **Fields that are not measured.** Field order 14 of a track says that the bottom field is coded first and the top one
  shown first, and FFmpeg gives the field coded first the top rows there. The comments of two programs make FFmpeg turn
  each frame upside down, which gives each field the rows of the other. The report says why the fields of such files
  are not measured. It says so for Media 100 too, because we have no file for a test.
* **No verdict.** Some files lose a picture in the decoder without an error: more pictures in a packet than FFmpeg
  shows, which is one, or two fields of one size; a second field of another size, at which FFmpeg drops the first; a
  packet of format B with one field, which FFmpeg fills up with old rows; the two fields of a JPEG-LS frame, which it
  draws over each other; and an Avid comment that changes the order partway. A picture that is smaller than the shown
  one counts as its preview, as cameras write it, and may be left out. FFmpeg shows a picture at its end marker, so a
  picture that starts before the end marker of the one before means no verdict too.
* **Time.** The stream header of an AVI file times each picture, as for FFV1, and the sample table that of a MOV or
  MP4 file ([ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md)).
* **Colour.** The rows of 4:2:0 chroma belong to the fields in turn, because each field is a picture of its own.

This narrows ADR 0264 and ADR 0368, which admitted other codecs and took the order from the decoder's flag.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c. Rec. ITU-R
BT.1702-3, Annex 3, asks for the fields to be taken apart and gives no method.

### Consequences

* Good, because a strobe that lights one field of each frame fails in Motion JPEG as it does in other codecs.
* Good, because the report calls such a file interlaced.
* Bad, because the first bytes of an `AVI1` segment can say which rows a picture fills, and FFmpeg does not read them.
  Where they say the other rows than FFmpeg gives, the frames show the rows of each pair swapped, as in every player
  that decodes with FFmpeg, and the fields stand one row off. The limits page says so, and the report does not.
* Neutral, because FFmpeg reads no Motion JPEG in MXF, so such a file does not open.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): interlaced Motion JPEG that passed can fail.

### Confirmation

* `interlaced_motion_jpeg_fails_a_flash_between_its_fields_without_an_option` in
  `crates/seizurecheck-cli/tests/cli.rs` measures an AVI file, a MOV file, format B and Avid's codec tag.
* `motion_jpeg_whose_fields_get_the_rows_of_each_other_is_measured_as_frames` in the same file.
* `the_field_of_motion_jpeg_that_is_coded_first_is_shown_first`,
  `motion_jpeg_with_pictures_the_decoder_does_not_show_whole_ends_the_decoding_at_the_first_frame` and
  `motion_jpeg_with_one_picture_a_frame_is_progressive` in
  `crates/seizurecheck-decode/tests/decode/presentation.rs`. The first has a colour for each field, so it shows which
  one comes first.

## Pros and Cons of the Options

### The order in which the fields are coded

The first picture of a packet is the first in time.

* Good, because it needs no statement that files leave out.
* Good, because the time of each field is right also where its rows are not.
* Bad, because a file can state another order, which is then named and not measured.

### The order that the pictures or the container state, and no measurement without one

The field model measures a file whose `AVI1` segments or `fiel` atom name the first field.

* Good, because each order rests on a statement of the file.
* Bad, because the statement adds nothing about the time of an AVI file: `AVI1` names the rows of each picture.
* Bad, because a file without a statement would not be measured, although its fields are there in order.

### Name flashes between the fields as not checked, and do not measure them

The report calls the file interlaced and says that the field timing was not read.

* Good, because it is the smallest change.
* Bad, because a strobe between the fields still passes, and only a note says so.

## More Information

FFmpeg 9.0.3 decides on two fields and on their rows in `ff_mjpeg_decode_sof`, `ff_mjpeg_decode_init`, `parse_avid` and
`mjpeg_decode_com` of `libavcodec/mjpegdec.c`. It reads format B and Media 100 in `libavcodec/mjpegbdec.c`. A file of
JPEG pictures with each field in a packet of its own gets no verdict, because FFmpeg reports an error for a packet
without a frame.

Reconsider this when FFmpeg marks such frames as interlaced itself.

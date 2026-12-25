---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The fields of uncompressed Avid video are measured in the order they are stored

## Context and Problem Statement

Avid's two uncompressed codecs, `AVRn` in AVI and `AVUI` in MOV, can store the two fields of a frame one after the
other. FFmpeg weaves them into a frame and does not mark it as interlaced (`libavcodec/avrndec.c` and
`libavcodec/avuidec.c`). seizurecheck called such a file progressive, measured the woven frames alone, and did not name
flashes between the fields as not checked ([issue 991](https://github.com/martinfrancois/seizurecheck/issues/991)).
[ADR 0623](0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md) solved the same for Motion JPEG. How does
seizurecheck know that a picture holds two fields, and which one comes first?

## Decision Drivers

* A flash between the fields must be found, or named as not checked.
* The reading of the configuration must follow FFmpeg, which makes the frames.
* The field that comes first in time decides the count of the flashes.

## Considered Options

* Measure the fields, the one stored first before the other
* Call the file interlaced and say that its fields were not measured

## Decision Outcome

Chosen option: "Measure the fields, the one stored first before the other", because everything it needs is in the file,
and the field model already reads the clock of both containers.

* **Two fields.** The configuration of the stream says so, read as FFmpeg reads it. For `AVRn` it is the part that
  starts with `1:1(`. For `AVUI` the atom `APRG` says that the pictures are whole, and without it they hold two fields.
* **Order.** The field stored first is shown first. The JSON report gives `coded_order` as the origin of the order.
* **Rows.** The first field fills the rows that FFmpeg gives it. For `AVRn` the configuration decides: the bottom rows
  for the value 1, else the top ones. For `AVUI` it is the bottom rows in a picture of 486 rows, and else the top ones.
  525-line video has the bottom field first and 625-line video the top one, so the rows agree with the order.
* **No verdict.** FFmpeg leaves out the last row of two fields where the number of rows is odd, and the frame then
  shows an old row there. Such a file is refused.
* **Another order in the container.** A MOV track can state which rows the field coded first fills and which field is
  shown first. Three statements differ from the above.
  * The same rows, but shown second. The fields are measured, and the report names the other order as not checked
    ([ADR 0428](0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md)).
  * The other rows, and shown first. The fields are measured too, because their order in time is right and each stands
    one row off. The report names the order of the track as not checked.
  * The other rows, and shown second. Only the frames are measured and the report says why, as for Motion JPEG.

This narrows [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) and
[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md), which take the order from the decoder's
flag.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c. Rec. ITU-R
BT.1702-3, Annex 3, asks for the fields to be taken apart and gives no method.

### Consequences

* Good, because a strobe that lights one field of each frame fails in these files as it does in other codecs.
* Good, because the report calls such a file interlaced.
* Bad, because an `AVUI` file that FFmpeg wrote can be measured with its fields swapped in time. Its encoder stores the
  top rows first in 576-line video and the bottom ones in 486-line video, whatever the order of the source is. The order
  goes into the box `fiel`, which stands behind four bytes of 0, where FFmpeg's reader stops. The limits page says so.
* Neutral, because an `AVUI` file of whole pictures without the atom `APRG` is torn by FFmpeg, and seizurecheck
  measures what FFmpeg gives.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): such a file that passed can fail.

### Confirmation

* `uncompressed_avid_video_fails_a_flash_between_its_fields_without_an_option` in
  `crates/seizurecheck-cli/tests/cli.rs`.
* `the_field_of_uncompressed_avid_video_that_is_stored_first_is_shown_first` and
  `uncompressed_avid_video_of_whole_pictures_is_progressive` in
  `crates/seizurecheck-decode/tests/decode/presentation.rs`.
* `the_reports_name_the_other_field_order_of_fields_in_coded_order` and
  `a_file_whose_fields_get_the_rows_of_each_other_is_measured_as_frames` in `crates/seizurecheck-cli/tests/cli.rs`.
* The unit tests of `crates/seizurecheck-decode/src/avid.rs` have each value of the configuration.

## Pros and Cons of the Options

### Measure the fields, the one stored first before the other

The field model of ADR 0264 gets the two fields of each frame.

* Good, because the fields are whole in the file, so nothing has to be guessed but the order.
* Bad, because no document of Avid's that we could read says that the field stored first is the first in time.

### Call the file interlaced and say that its fields were not measured

The report gains a line under "Not checked".

* Good, because it is the smallest change.
* Bad, because a strobe between the fields still passes, and only a note says so.

## More Information

`AVUI` was tried with a file of Avid's own codec from FFmpeg's sample archive: 625-line video whose atom `APRG` says
interlaced, while neither the track nor FFmpeg's frames do. The two recordings with `AVRn` in FFmpeg's tickets 970 and
971 are no longer to be had, so `AVRn` was tried with made files only.

FFmpeg's sources do not agree on the value 1 of `AVRn`. `avrndec.c` keeps it in a variable `tff`, which stands for top
field first, and yet writes the field stored first to the bottom rows. `mjpegdec.c` reads 1 in Avid's comment as NTSC,
the 525-line system, and does the same, and there the bottom field comes first. The second reading fits the rows, so it
is the one used here.

`AVRn` in MOV, and in AVI without `1:1` in its configuration, is Motion JPEG, which ADR 0623 covers.

Reconsider this when FFmpeg marks such frames as interlaced itself, or when a recording shows the other order.

---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A picture that says it holds two fields is interlaced

Narrowed by [ADR 0628](0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md): the field
model measures Canopus HQ, HQA and HQX in MXF too.

## Context and Problem Statement

A picture in Apple Intermediate Codec, SpeedHQ, MagicYUV, Canopus HQ, HQA or HQX says itself whether it holds two
fields. FFmpeg's decoders put the rows in their places and do not mark the frame as interlaced. seizurecheck called such
video progressive ([issue 1023](https://github.com/martinfrancois/seizurecheck/issues/1023)). It named flashes between
the fields as not checked only where the container states the fields, and for Canopus video, where FFmpeg gives the
order for the whole stream. What does seizurecheck do with such a picture?

## Decision Drivers

* A flash between the fields must be found, or named as not checked.
* The field that comes first in time decides the count of the flashes.
* A report must not state a field order that nothing in the file states.

## Considered Options

* Read what the picture says, and measure the fields only where it states their order
* Measure the fields of all of them, the top one first where no order is stated
* Give no verdict on them

## Decision Outcome

Chosen option: "Read what the picture says, and measure the fields only where it states their order", because it finds
the flash where the file has what the field model needs, and names it as not checked elsewhere.

* **Two fields.** seizurecheck reads the header of each picture as FFmpeg's decoder does. In Apple Intermediate Codec
  the upper half of byte 16 is 3. In SpeedHQ the second field starts at another place than the first one, and not 4
  bytes before the end. In MagicYUV the second bit of byte 12 is set. In Canopus video the part `FIEL` of the tag
  `INFO` has the value 0 for the top field first or 1 for the bottom one.
* **Canopus HQ, HQA and HQX.** The field model measures them in AVI, MP4 and MOV files under the timing rules of those
  containers, in the order the picture states. In MXF it does not. The model compares the edit rate of the track with
  the average frame rate, and FFmpeg gave none for the one such file that was made to try it. The report then names
  flashes between the fields as not checked.
* **The other three.** Their pictures state no order. The frames are measured, and the report names flashes between the
  fields as not checked, as for any interlaced file the field model does not admit.
* **What the picture says goes first.** A picture that says it is whole is progressive, also in a track that states an
  order. So is a Canopus picture whose tag is missing or has another value than 0 to 2.
* **The scan in the report.** Where the picture states no order, it is the one of the container. Where the container
  states none either, the scan is `interlaced` in the JSON report and "interlaced, field order not stated" in words.
* **The origin of the order in the report.** For Canopus video the JSON report gives `picture_header`, a value of its
  own. `decoder_output` keeps the meaning it has in version 0.7.1, the flags of FFmpeg's decoder, as
  [ADR 0631](0631-the-report-says-one-thing-in-one-way.md) asks for every fixed value.

This narrows [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) and
[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md), which take the order from the decoder's
flag.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c. Rec. ITU-R
BT.1702-3, Annex 3, asks for the fields to be taken apart and gives no method.

### Consequences

* Good, because a strobe that lights one field of each frame fails in Canopus files as it does in other codecs.
* Good, because no such file is called progressive.
* Bad, because such a strobe still passes in the other three codecs. The report says that it was not checked.
* Neutral, because the bit of the HQX header for the coding of fields decides nothing: files that state whole pictures
  have it set.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): a Canopus file that passed can fail.

### Confirmation

* `canopus_video_fails_a_flash_between_its_fields_without_an_option` and
  `a_picture_that_says_no_more_than_that_it_holds_two_fields_has_its_flashes_named_as_not_checked` in
  `crates/seizurecheck-cli/tests/cli.rs`.
* `a_picture_that_says_it_holds_two_fields_is_interlaced`, `a_picture_that_says_it_is_whole_is_progressive`,
  `ffmpeg_reads_two_fields_from_the_same_flag_of_a_magicyuv_picture` and
  `the_fields_of_canopus_video_are_shown_in_the_order_its_pictures_state` in
  `crates/seizurecheck-decode/tests/decode/presentation.rs`.
* The unit tests of `crates/seizurecheck-decode/src/coded_fields.rs` have each value of the headers.
* `every_codec_of_the_field_model_has_the_source_of_its_field_order` in
  `crates/seizurecheck-decode/src/presentation.rs`.

## Pros and Cons of the Options

### Read what the picture says, and measure the fields only where it states their order

The decoder reads the header of each picture, and the field model takes only the codecs whose header has the order.

* Good, because every statement in the report comes from the file.
* Bad, because a SpeedHQ recording of an interlaced camera gets no measurement of its fields.

### Measure the fields of all of them, the top one first where no order is stated

SpeedHQ stores the top rows first, so its fields could be taken in the order in which they are stored, as for
uncompressed Avid video ([ADR 0624](0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md)).

* Good, because a strobe between the fields fails in these codecs too.
* Bad, because SpeedHQ stores the top rows first whatever order the fields were taken in. In Avid's video the rows
  stored first are the bottom ones in 525-line pictures, which fits the order in time. In the wrong order the fields
  can show fewer flashes than a viewer sees.
* Bad, because the field model does not know how the chroma rows of the two fields lie in 4:2:0 pictures of Apple
  Intermediate Codec.

### Give no verdict on them

A file whose pictures say that they hold two fields ends with an error, unless its fields can be measured.

* Good, because no strobe between the fields can pass.
* Bad, because other interlaced files whose fields cannot be measured get a verdict on their frames and a note
  ([ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)). The same case would end in two ways.

## More Information

FFmpeg has no encoder for Apple Intermediate Codec and Canopus HQ, and its encoders for SpeedHQ and MagicYUV write
whole pictures. The test files are therefore made by the generator. The reading was also tried on files from FFmpeg's
sample archive: one in Apple Intermediate Codec with two fields, one in Canopus HQ with the top field first, and one in
Canopus HQX that states whole pictures. No SpeedHQ, MagicYUV, Canopus HQA or Canopus HQX file with two fields was to be
had. The field model takes HQA and HQX because FFmpeg's decoders put their rows in place as they do for HQ.

Canopus Lossless can carry the same tag, so a part `FIEL` in it is read too. Its fields are not measured, because no
such file was seen.

Reconsider this when FFmpeg marks such frames as interlaced itself, or when recordings show the order of the fields in
SpeedHQ, MagicYUV or Apple Intermediate Codec.

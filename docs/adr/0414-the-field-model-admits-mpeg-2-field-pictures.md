---
status: accepted
date: 2026-12-17
decision-makers: ["implementing coding agent, on the proposal of [issue 357](https://github.com/martinfrancois/seizurecheck/issues/357)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The field model admits MPEG-2 coded as pairs of field pictures

## Context and Problem Statement

[ADR 0307](0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md) lets
seizurecheck read a frame that MPEG-2 codes as two field pictures when one packet holds both.
Before this record, the field model of [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md)
refused such a file: the proof of the MPEG-2 sequence header was built for frame pictures only,
so the report said the field timing of the file was not read, and the fields of the file were
not measured. [issue 357](https://github.com/martinfrancois/seizurecheck/issues/357) asks for
the fields of such a file to be measured: a flash confined to one field is a field sample, not
only a stored frame, and a stored-frame verdict alone does not establish that.

## Decision Drivers

* A flash confined to one field is a field-rate fact, as [issue 264](https://github.com/martinfrancois/seizurecheck/issues/264)
  established for stored pictures.
* The order of a frame coded as two field pictures is in the stream: the two field pictures
  have one temporal reference and opposite parity, M2 6.1.1.4.1.
* The timing, raster and chroma rows still have to be proven for the file as a whole, as
  ADR 0264 requires.

## Considered Options

* Admit the file to the field model, with the order of the first coded field picture
* Admit the file only where the decoder's own field flags state the order
* Keep refusing the file

## Decision Outcome

Chosen option: "Admit the file to the field model, with the order of the first coded field
picture", because the syntax of the first field picture states its parity, and the two field
pictures of a frame are required to have opposite parity, so the first one fixes the order.

The sequence header gives the raster and frame rate. In a transport stream, the parity of the
first field picture must agree with the decoder's field order for that frame. FFmpeg's parser
joins the two field pictures into one frame with the time of the first. When the second field
picture starts a PES packet with a time of its own, the model does not see that time: it shows
the second field one field period after the first, as the sequence rate requires. A second time
that disagrees comes only from damage, and checking it would need a reader that follows the
transport packets of each frame. In MXF and MOV
the model uses the order the decoder reads from each frame, as in
[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md).

Both field pictures must be centered. A non-zero pan-scan offset in either picture display
extension rules out a field measurement. For 4:2:0, each field picture's `chroma_420_type`
must match its `progressive_frame` flag so the model can assign the chroma rows to the fields.

An MPEG program stream of field pictures stays measured as frames only. Its clock, from
[ADR 0426](0426-mpeg-program-streams-time-pictures-in-display-order.md), counts frames in
display order and checks a PES time at the first picture of each packet. Each field picture can
start a packet with a time of its own, and that clock has no rule for checking the second
field's time against the frame. The field pass stops at the first such frame in display order
and names the condition. Issue 357 asks for transport streams, and the fixtures show those.

### Consequences

* Good, because a flash confined to one field of a field-picture-coded file is measured as a
  field sample, and the report names the order the first coded field picture gives.
* Bad, because an elementary `.m2v` stream has no container timing, so the model cannot measure
  its fields even when the stream states their order.
* Bad, because a program stream (`.mpg`, `.vob`) of field pictures is measured as frames only.
* Bad, because a transport stream that gives the second field picture a damaged PES time of
  its own is measured as if the time were right.
* Bad, because when the second field picture of a frame starts a PES packet with a time of its
  own, FFmpeg gives that time to the next frame, and the stored-frame measurement can refuse
  the file for times out of order. This change leaves that path as it was.
* Neutral, because the stored-picture measurement is otherwise unchanged.

### Confirmation

- `crates/seizurecheck-decode/src/mpeg_video.rs`:
  `a_frame_of_two_field_pictures_has_a_proof_of_its_presentation` checks that a packet holding
  two field pictures yields a presentation proof with the first field's parity.
  `only_the_second_field_disagrees_with_the_chroma_layout` checks that the parser still
  reads the frame but clears that proof when only the second field has the wrong chroma flag.
  `a_pan_scan_offset_on_the_second_field_clears_the_presentation` checks that a non-zero
  picture display extension offset on the second field clears the presentation proof while a
  zero offset preserves it.
- `crates/seizurecheck-decode/tests/decode/presentation.rs`:
  `field_picture_coded_mpeg2_takes_the_first_field_parity_as_the_order` checks
  `mpeg2-field-pictures-bottom-first.ts`, `mpeg2-field-pictures-top-first.mxf` and
  `mpeg2-field-pictures-top-first.mov` for per-picture field order, timing provenance and 20
  field samples from 10 source pictures.
- `crates/seizurecheck-cli/tests/cli.rs`:
  `paired_frame_and_field_picture_mpeg2_streams_report_matching_field_flashes` runs the
  default command without a presentation override on paired top-first and bottom-first
  frame-picture and field-picture one-field flash fixtures (`mpeg2-field-patch-tff.ts` paired
  with `mpeg2-field-pictures-field-patch-tff.ts`, and `mpeg2-field-patch-bff.ts` paired with
  `mpeg2-field-pictures-field-patch-bff.ts`) and asserts matching field order, field sampling
  and field flash failures.
  `the_summary_and_the_reports_name_the_condition_the_field_model_finds_unmet`
  checks that a raw `.m2v` stream stays on stored frames and the text of
  `flashes-between-fields` explains which files supply timing the model reads.
  `a_stream_of_field_pictures_gets_a_verdict_and_the_same_one_in_a_program_stream` checks that
  a program stream of field pictures keeps the verdicts of its elementary stream, measures no
  fields and names the reason.
- `crates/seizurecheck-decode/src/ffi/program.rs`:
  `a_b_picture_after_a_frame_of_field_pictures_keeps_its_fields` checks that the program clock
  stops at such a frame in display order and not before it, and that a B picture starting in
  the packet of the frame's second field keeps its fields, whether that packet states a time or
  not.

## Pros and Cons of the Options

### Admit the file to the field model, with the order of the first coded field picture

One field order is taken from the parity of the first field picture of each frame.

* Good, because the syntax of the two field pictures of one frame requires opposite parities,
  so the order is not guessed.
* Bad, because the transport stream path has to match each coded frame to the decoder's
  output before it can check the order.

### Admit the file only where the decoder's own field flags state the order

The decoder's field flags are the same evidence as the syntax.

* Good, because the decoder's flags are the same evidence.
* Bad, because the decoder's flags alone do not prove the file is timed or laid out by
  field, which is what the model of ADR 0264 needs.

### Keep refusing the file

A file that does state its order and timing is refused although its fields can be measured.

* Good, because nothing changes for a file that does not state its order or its timing.
* Bad, because a file that does state them, as the fixtures of the field-picture streams do,
  is refused although its fields can be measured.

## More Information

[ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) for the
field model, its raster and chroma row rules. [ADR 0307](0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md)
for what a frame coded as two field pictures is.

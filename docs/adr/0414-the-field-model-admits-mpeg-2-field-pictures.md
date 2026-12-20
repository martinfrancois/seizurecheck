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

The proof of presentation is now built for a frame whose picture is a first field picture:
the raster and frame rate still come from the sequence header, the 4:2:0 chroma row
assignment is still taken from the sequence and the coding of the first field picture, the
field order is the order of the first field picture's parity, and both the first and second
field pictures must be centered (a non-zero pan-scan offset in a picture display extension on
either field clears the presentation proof). A file whose container does not state picture
timing (such as a raw elementary `.m2v` stream) or that cannot show its raster, chroma row
assignment or centered display window is refused by the field model as before.

### Consequences

* Good, because a flash confined to one field of a field-picture-coded file is measured as a
  field sample, and the report names the order the first coded field picture gives.
* Bad, because a file that does not state its order or its timing through the first field
  picture still gets no field measurement, and its report says so.
* Neutral, because the stored-picture measurement is unchanged, and a file that was
  refused before is still refused unless it also states its order and timing.

### Confirmation

- `crates/seizurecheck-decode/src/mpeg_video.rs`:
  `a_frame_of_two_field_pictures_has_a_proof_of_its_presentation` checks that a packet holding
  two field pictures yields a presentation proof with the first field's parity, and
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
  and field flash failures; `an_elementary_field_picture_stream_without_container_timing_is_measured_as_frames_only`
  checks that a raw `.m2v` stream without container timing stays on stored frames with
  `fields_not_measured`.

## Pros and Cons of the Options

### Admit the file to the field model, with the order of the first coded field picture

One field order is taken from the parity of the first field picture of each frame.

* Good, because the syntax of the two field pictures of one frame requires opposite parities,
  so the order is not guessed.
* Bad, because the order still has to agree with the decoder's flags for every picture.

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

---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# JPEG 2000 with a picture for each field is refused

## Context and Problem Statement

An interlaced JPEG 2000 track can code the two fields of a frame as two pictures, each a code stream
of its own, and an MXF file can put both in one item (SMPTE ST 422, the wrapping "I2"). A MOV sample
can hold two as well. FFmpeg's decoder reads a packet up to the end of its first code stream and
returns that field as the whole picture. It logs nothing about the rest. A test file whose first
fields are grey and whose second fields change between black and white at 25 frames a second passed
all six rule sets.

An MXF file can also put each field in an item of its own (the wrappings "I1" and "F1"). FFmpeg then
takes each field for a frame, and gives it the time of a whole frame. In a test file 100 fields over
2 s, which flash five times a second, took 4 s, and five of the six rule sets passed it.

What does seizurecheck do with such files?

## Decision Drivers

* A pass must not hide pictures that were never analysed.
* A file that a decoder shows whole should get a verdict where that is within reach.

## Considered Options

* Refuse such files
* Decode each code stream as a picture of its own
* Name the fields left out in the report

## Decision Outcome

Chosen option: "Refuse such files", because half of the pictures would not be analysed or the times
would be wrong, and seizurecheck has no interlaced JPEG 2000 file from a real tool to test a decoder of
fields on.

seizurecheck looks for the marker that ends a code stream, which coded data cannot contain, and after
it for the two markers that start another. Where the first code stream lacks its end marker, another
one with the same image size counts. The start markers alone do not, because coded data can hold those
four bytes by chance. This rule holds for JPEG 2000 in every container.

In MXF it also refuses JPEG 2000 where a picture descriptor in the header has the label of the
wrapping I1 or F1, or a frame layout of separate fields or one field.

### Consequences

* Good, because no field is left out without a word.
* Bad, because an interlaced IMF or broadcast file of this form gets no verdict. The message says to
  export it as a progressive file or in another codec.
* Bad, because MOV has no such label, and an MXF file can state the fields in its footer alone, or have
  a private label and the layout of a whole frame. Fields in packets of their own are then still read as
  frames. So they are when a program gives the library a path that is no regular file, which the
  command refuses. No such file was at hand.

### Confirmation

`a_packet_with_two_fields_is_refused_before_a_frame_leaves_one_out` and
`a_track_with_a_field_in_each_packet_is_refused` in
`crates/seizurecheck-decode/tests/decode/imf.rs`, and the unit tests of
`crates/seizurecheck-decode/src/jpeg2000.rs` and
`crates/seizurecheck-decode/src/mxf/picture_descriptor.rs`.

## Pros and Cons of the Options

### Refuse such files

The decoding ends with an error that says why, and the file is not called damaged.

* Good, because it is a few lines and cannot be wrong about the pictures.
* Bad, because the person has to export the video.

### Decode each code stream as a picture of its own

seizurecheck would cut the packet in two and weave the fields into frames.

* Good, because the file would get a verdict.
* Bad, because the order and the lines of the fields come from the descriptor, and no real file is at
  hand to check the result against.

### Name the fields left out in the report

The first fields get a verdict, and an interpretation says that the second ones are not covered.

* Good, because a fail of the first fields stands on its own.
* Bad, because a pass would say nothing about half of the video.

## More Information

The decision should be looked at again when a person brings an interlaced JPEG 2000 file.

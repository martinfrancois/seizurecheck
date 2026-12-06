---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# MXF stated footers must fit the file

## Context and Problem Statement

An MXF header names the offset of its footer partition. FFmpeg recovers from a missing footer
in some files and decodes only the surviving frames. The 48-frame reproduction in
[issue 238](https://github.com/martinfrancois/seizurecheck/issues/238), written with FFmpeg 8.1.3
and cut at byte 33598, still decodes without an error with the pinned FFmpeg 9.0.2 build.
Cutting the existing three-frame fixture instead gives an FFmpeg seek error before any frame.
The size of the file therefore changes whether FFmpeg's recovery exposes the cut. How should
the decoder check the statement independently?

## Decision Drivers

* A file that states a missing footer must not receive a verdict on a surviving prefix.
* A complete file must retain all its decoded frames.
* Checking a byte offset needs no rounding of durations or parsing of video essence.
* File-controlled lengths must not cause unbounded allocation or arithmetic overflow.

## Considered Options

* Check the header's footer location
* Compare the reported duration with decoded frames
* Rely on FFmpeg's diagnostics

## Decision Outcome

Chosen option: "Check the header's footer location", because the offset is an independent
statement that the decoder can check with bounded reads.

Find the first header partition within FFmpeg's tolerated 65,536-byte run-in. The nonzero
footer offset is relative to that header. Its target must be a footer partition whose entire
BER-sized pack fits inside the file and whose self-offset matches the header's statement.
The fixed partition fields need at least 88 bytes. A missing or incomplete target produces
the existing damage error at the end of packet reading. A zero header footer offset gives
the existing unstated-length note. An unrecognized header remains FFmpeg's responsibility.

This extends ADR 0222's stated-length checks to MXF. It does not validate all MXF metadata,
the contents of an index, or arbitrary replacements of essence that leave the footer intact.
It also does not search later body partitions for a footer location when the header gives
zero. Such files receive an unstated-length note even if later metadata states their length.

### Consequences

* Good, because the original cut and a generated 48-frame control's cut get no verdict.
* Good, because reads and allocations stay bounded independently of a declared pack size.
* Bad, because a complete file whose header leaves the footer offset at zero receives a note
  even when a later partition establishes its length.
* Neutral, because decoded samples and analysis versions do not change. A damage refusal
  yields no verdict.

### Confirmation

Run `ci/run cargo test --locked -p seizurecheck-decode mxf` and
`ci/run cargo test --locked -p seizurecheck-decode --test decode stated_length`.
The generated 48-frame MPEG-2 fixture states a footer at byte 54784. A cut at byte 14602
ends inside fill after its ninth essence item. Unit tests cover run-in offsets through
65,536 bytes, a footer one byte short, incorrect partition kinds and offsets, malformed
BER lengths and a zero footer location. The complete three- and 48-frame files still decode.

## Pros and Cons of the Options

### Check the header's footer location

Read the header and its stated footer separately from FFmpeg's recovery path.

* Good, because a missing footer is directly observable without interpreting frame times.
* Bad, because this adds a small MXF partition reader alongside FFmpeg.

### Compare the reported duration with decoded frames

Compare FFmpeg's stream duration against the timestamps of frames it returns.

* Good, because one check would cover several container formats.
* Bad, because stream duration and frame span need not describe the same interval. This also
  ignores the exact byte offset already available in MXF.

### Rely on FFmpeg's diagnostics

Continue rejecting only cuts that FFmpeg reports as errors.

* Good, because no new container reader is needed.
* Bad, because the reproduced cut reaches EOF without an error in the pinned decoder.

## More Information

FFmpeg's `mxf_read_partition_pack` reads the footer and self-offset fields. Its
`mxf_parse_handle_partition_or_eof` seeks relative to the run-in and recovers index metadata.
See the [FFmpeg MXF reader](https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/libavformat/mxfdec.c).

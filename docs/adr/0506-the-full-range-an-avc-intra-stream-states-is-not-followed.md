---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The full range an AVC-Intra stream states is not followed

## Context and Problem Statement

[ADR 0505](0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md) reads
AVC-Intra without parameter sets at the narrow range. Other AVC-Intra files carry sets of their own that
state the full range, although the picture has the narrow range. seizurecheck took that statement as
true, as [ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) says for every tag
([issue 865](https://github.com/martinfrancois/seizurecheck/issues/865)). An ordinary H.264 stream that
states the full range must keep it.

How is AVC-Intra recognised, and which range does it get when its own set states the full range?

## Decision Drivers

* A flash that a display shows over a limit must not pass.
* Cameras and editing programs write the flag beside a picture of the narrow range, so it says nothing
  about one file.
* H.264 of another kind, High 10 Intra included, keeps the range it states.

## Considered Options

* Recognise AVC-Intra by the name its container gives it or by the bytes of its set
* Recognise it by the profile and the intra-only flag
* Compare with the sets of FFmpeg's table alone
* Follow the stated full range, and say so in the report

## Decision Outcome

Chosen option: "Recognise AVC-Intra by the name its container gives it or by the bytes of its set",
because no other H.264 stream has one of these signs, except XAVC HD Intra in MXF. One is enough:

* the sample entry of a MOV or MP4 file: the AVC-Intra entries of FFmpeg's list, without `aivx`, which
  is XAVC
* in MXF, a coding label of class 50, 100 or 200 of SMPTE RP 2027 in every picture descriptor. The
  labels of the High 10 Intra and High 4:2:2 Intra profiles are not enough. XAVC HD Intra has the class
  labels too, because it follows the same classes
  ([SMPTE RDD 32:2017](https://pub.smpte.org/doc/rdd32/20170830-pub/rdd32-2017.pdf), Tables 2 and C.2). Its
  descriptor states the levels of the narrow range (Table D.3), so its frames are read at that range.
* a set that is, byte for byte, one of the six of FFmpeg's table, in any container. A camera writes such a
  set into its stream.

Where the set of the first slice states the full range, the range of the frames is the one the container
states, and the narrow range where it states none. The primaries, the transfer function and the matrix of
the set count, and [ADR 0440](0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md)
compares them with the container's. A container that states the full range too gets no verdict, as in ADR
0505, because a stream copy of the ffmpeg program writes the range of the set there. A set that states the
narrow range or nothing is read as before.

Later pictures whose sets state other primaries, another transfer function or another matrix get the same
range as the first ones, and the video is analysed in each description as
[ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md) says. A stream
whose sets state the full range for some pictures and not for others gets no verdict, like every H.264
stream whose sets state two ranges, because FFmpeg can give a frame the tags of another set than its own
([ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md)).

The report lists the interpretation `avc-intra-full-range-not-followed`. `colour-without-a-tag` does not
name the range then, because the file does state one.

ADR 0505 raised the analysis version of every rule set. No release lies between the two decisions, so this
one does not raise it again ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because a flash in such a recording is measured with the black and white the camera recorded.
* Good, because an MXF file with the levels 64, 940 and 897 over such a stream gets a verdict.
* Neutral, because verdicts can move in both directions, as in ADR 0505.
* Bad, because AVC-Intra made at the full range on purpose is measured wrong where its container states
  no range. None was found.
* Bad, because a copy in MP4 or Matroska loses the name of the format. It is recognised only when its set
  is one of FFmpeg's table, and keeps the full range otherwise. So does an MXF file that a program
  gives the decoding library through a pipe, whose label the library does not read.
* Bad, because the set of the first slice decides for the whole stream. Where a set of FFmpeg's table comes
  only later, in a container that does not name the format, all frames keep the full range that the first
  set states too. Where one comes first and ordinary H.264 with the full range follows, that part is read
  at the narrow range too.

### Confirmation

`crates/seizurecheck-decode/tests/decode/made_up_sets.rs` reads streams whose own set states the full
range in MOV, MXF and a transport stream, and the same stream in MXF under the label of High 10 Intra, which
keeps the full range. It also reads one whose sets change the other colours partway, from the start and
after a seek, and one whose pictures get smaller, and refuses one whose sets change the range.
`the_full_range_avc_intra_states_is_not_followed_and_the_report_says_so` in
`crates/seizurecheck-cli/tests/reports.rs` pins the interpretation.

## Pros and Cons of the Options

### Recognise AVC-Intra by the name its container gives it or by the bytes of its set

The sample entry, the class label in MXF or a set of FFmpeg's table marks a stream as AVC-Intra, and only
such a stream loses the full range it states.

* Good, because it finds the camera recordings and the files of editing programs that were examined.
* Bad, because it misses copies that lost the name.

### Recognise it by the profile and the intra-only flag

Every H.264 stream whose set names a profile of AVC-Intra and allows intra pictures only counts as
AVC-Intra.

* Good, because it also finds copies.
* Bad, because a High 10 Intra or High 4:2:2 Intra stream of any encoder has the same profile, and its full
  range may be true.

### Compare with the sets of FFmpeg's table alone

A stream counts as AVC-Intra when its set is one of the six that FFmpeg supplies, whatever its container
says.

* Good, because it needs nothing from the container.
* Bad, because it misses files of editing programs, whose sets differ from the table and state the full
  range too.

### Follow the stated full range, and say so in the report

The frames are measured at the full range, as before, and the report warns that the statement is often
wrong for AVC-Intra.

* Good, because it takes every tag as stated.
* Bad, because the statement was wrong in every sample examined, and a video could pass on it.

## More Information

What was found on 2026-12-23, beside the evidence in ADR 0505:

* The files with `_xf` in their names in
  [FFmpeg ticket 1294](https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket1294/) carry sets that state the
  full range and are none of the table. Their MXF descriptors have the labels of the classes and state no
  levels.
* The recording of [ticket 3147](https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket3147/) carries a set of
  the table, under a label of class 100.
* The labels are those of the BBC's bmx library (`mxf_labels_and_keys.h`) and of FFmpeg's `mxfenc.c`,
  which has no class 200. The list of sample entries is `TAG_IS_AVCI` in FFmpeg's `libavformat/isom.h`.

Look at this record again if AVC-Intra with a picture of the full range turns up.

martinfrancois accepted this decision on 2026-12-28.

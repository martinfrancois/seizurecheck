---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# AVC-Intra without parameter sets is read as a stream without colour tags

## Context and Problem Statement

An AVC-Intra stream may leave out its parameter sets, because its class fixes how the pictures are
coded. FFmpeg decodes such a stream in MXF, or in MOV with an AVC-Intra sample entry, with a sequence
parameter set from a table of its own
([ADR 0340](0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md)). All
six sets of the table state the full range and BT.709, and FFmpeg gives the frames those tags.
seizurecheck took them for the file's own and measured the frames at the full range
([issue 495](https://github.com/martinfrancois/seizurecheck/issues/495)).

At the full range, code 64 of 10 bits is dark grey and code 940 light grey. Where the picture has the
narrow range, those are black and white. A flash then measures smaller than a display shows it, and
can stay under a limit it crosses.

Which range does such a stream have?

## Decision Drivers

* A flash that a display shows over a limit must not pass.
* A verdict rests on what the file states, or on a rule the report names, never on a value FFmpeg
  supplies without a word.
* A file a common tool wrote gets a verdict where the evidence supports a reading.

## Considered Options

* Read the stream as one that states no colours
* Keep the full range of FFmpeg's set
* Give no verdict on any such stream

## Decision Outcome

Chosen option: "Read the stream as one that states no colours", because that is what the file says,
and the evidence below says that AVC-Intra pictures have the narrow range, which seizurecheck's rule for
files without colour tags takes.

* The reader of H.264 parameter sets notes whether the first slice of the stream uses a set that
  FFmpeg made up. The answer is the same however far the decoder threads have read ahead.
* If it does, the four colour tags of the frames count for nothing, and those the container states
  count alone, as for any H.264 stream without colours. What the container leaves out follows
  [ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md): the narrow range, and
  BT.709 above 576 lines.
* A container that states the narrow range gets a verdict. It was refused under
  [ADR 0440](0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md),
  because the stream seemed to state the full range.
* A container that states the full range gets no verdict. The statement proves nothing: the ffmpeg
  program writes the range of the made-up set into an MXF, MP4 or Matroska copy, also where the
  original stated the narrow range. A MOV copy has no place for a range and is read at the narrow range.
* A stream without sets that has an alternative transfer characteristics message gets no verdict.
  FFmpeg puts the transfer function of the message on top of its made-up set. No tool is known to
  write such a file.
* The report lists the interpretation `avc-intra-without-parameter-sets`, beside
  `colour-without-a-tag` for what the file leaves out.
* A stream whose first slices use a made-up set and whose own sets, further on, describe the colours
  in another way than it is still refused, as ADR 0340 says.

This changes how files are measured, so the analysis version of all six rule sets goes up
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because a flash in such a file is measured with the black and white a camera recorded.
* Good, because the MXF files that broadcast tools write with the levels 64 and 940 get a verdict.
* Good, because the report says that players that use FFmpeg show another range.
* Neutral, because verdicts can move in both directions. The narrow range makes each change of the
  signal larger, and it also makes bright pictures brighter, so the darker state of a flash can rise
  to 160 cd/m2, from which on some rule sets ask for more contrast.
* Bad, because a recording made at the full range on purpose, without parameter sets, is measured
  wrong where its container states no range. None was found.
* Bad, because an MXF, MP4 or Matroska copy that the ffmpeg program made gets no verdict, where it was
  measured at the full range before.
* Bad, because the report says that the stream carries no parameter sets where a tool moved a set of a
  camera into the configuration record alone and that set is byte for byte one of FFmpeg's table. The
  narrow range is right there too.
* Bad, because the first slice decides for the whole stream. Where frames without parameter sets come
  first and smaller frames with sets of their own follow, the colours those sets state are not used
  either, and the height gives them. No program is known to write such a file.
* Neutral, because this says nothing about a stream whose own sets state the full range.
  [ADR 0506](0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md) decides that.

### Confirmation

`crates/seizurecheck-decode/tests/decode/made_up_sets.rs` reads one stream without sets in MOV, in MXF
without a range and in MXF with the levels of the narrow range, on one and on four threads, and
refuses it in MXF with the levels of the full range, in an MP4 copy and with a message that names HLG.
`avc_intra_without_parameter_sets_is_measured_at_the_narrow_range_and_says_so` in
`crates/seizurecheck-cli/tests/reports.rs` pins the interpretation. The unit tests in
`crates/seizurecheck-decode/src/h264.rs` cover which slice counts.

## Pros and Cons of the Options

### Read the stream as one that states no colours

The tags of the made-up set are dropped, and the container's tags and the rule for untagged files give
the colours. A container that states the full range ends the decoding.

* Good, because it needs no rule of its own for the primaries, the transfer function and the matrix.
* Good, because the narrow range is what the sources and the sample files show.
* Bad, because no specification that states the range of the format was found.

### Keep the full range of FFmpeg's set

The frames are measured as FFmpeg tags them, as before, perhaps with a note in the report.

* Good, because it matches what ffplay, mpv and other players built on FFmpeg show.
* Bad, because it misses hazards on every display fed by equipment that reads the narrow range, which
  broadcast equipment does.

### Give no verdict on any such stream

The message names the made-up set and asks for a file that states its range.

* Good, because it can't be wrong.
* Bad, because camera recordings and broadcast files of a common format would get no verdict, although
  the evidence for one reading is strong and none was found for the other.

## More Information

What was found on 2026-12-23:

* Adobe Premiere writes the full range into the stream of its AVC-Intra files and the narrow range beside
  it, as a user reports in the
  [Adobe community](https://community.adobe.com/questions-729/avc-intra-100-mxf-metadata-colour-1419081).
  Issue 865 quotes a reply there, which says that the specification of 2005 wrongly required the flag
  and that the content always has the narrow range. On 2026-12-24 the public page did not show that
  reply, and the specification was not found, so this decision does not rest on it.
* A recording of a Panasonic AG-HPX600
  ([FFmpeg ticket 3147](https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket3147/)) carries, in its own
  stream, a set that is byte for byte one of FFmpeg's table. So the flag is
  not an invention of FFmpeg.
* The BBC's bmx library writes black 64, white 940 and 897 levels into the MXF descriptor of every
  AVC-Intra class (`src/mxf_helper/AVCIMXFDescriptorHelper.cpp`).
* A file without sets in [FFmpeg ticket 5029](https://samples.ffmpeg.org/ffmpeg-bugs/trac/ticket5029/)
  (`Sport`) states those levels, and 1.2% of the luma samples of its 25 frames are exactly 940. In each of the eleven sample
  files measured, fewer than 0.01% of the luma samples are at code 0 and fewer than 0.01% at code
  1023, where a recording at the full range would clip.
* SMPTE RP 2027:2012 fixes how the classes are coded and says nothing about the range.
* `ffmpeg -c copy` of FFmpeg 8.0.1 turned the levels 64, 940 and 897 of that file into 0, 1023 and
  1024 in MXF, and wrote the full range into the `colr` box of an MP4 copy.

Look at this record again if a recording without parameter sets turns out to have the full range.

martinfrancois accepted this decision on 2026-12-28.

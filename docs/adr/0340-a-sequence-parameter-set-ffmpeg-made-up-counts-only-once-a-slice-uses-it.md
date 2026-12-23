---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A sequence parameter set FFmpeg made up counts only once a slice uses it

Narrowed by [ADR 0505](0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md):
the colours of a made-up set that the slices use still count in the comparison with the stream's
other sets, and no longer for the frames. An AVC-Intra stream without sets of its own is read as one
that states no colours.

## Context and Problem Statement

[ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md)
refuses an H.264 stream whose sequence parameter sets describe the colours in more than one way,
and counts every set where FFmpeg's decoder reads it, the decoder configuration included. For some
streams FFmpeg writes that configuration itself. `ff_generate_avci_extradata` in
`libavformat/demux_utils.c` holds six configurations, each a sequence and a picture parameter set
of an AVC-Intra class, and picks one by the width of the stream (1920, 1440, 1280 or 960 pixels)
and, at 1920 and 1440, by whether the file says progressive. The MXF reader calls it for every
H.264 stream whose descriptor holds no configuration, AVC-Intra or not, and the MOV reader for an
AVC-Intra sample entry without one. All six sequence parameter sets state the full range and
primaries, transfer function and matrix 1.

So seizurecheck held a set that is not in the file against the stream's own, and refused every
such stream whose own sets do not state the full range and BT.709: AVC-Intra and XAVC in MXF,
long-GOP H.264 in MXF with narrow range BT.709, and the copies the ffmpeg program makes of them,
which carry the made-up set in the configuration record of an MP4 file
([issue 471](https://github.com/martinfrancois/seizurecheck/issues/471)). FFmpeg decodes these
files without a message and gives each frame the tags of the stream's own sets. How can
seizurecheck give them a verdict and still refuse a stream whose sets truly differ?

## Decision Drivers

* A file a common tool wrote and FFmpeg reads without trouble gets a verdict
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
* No verdict on frames read with a colour description they do not have. Accepting a stream whose
  sets truly differ is the worse error.
* seizurecheck must be able to show that its reading holds, from FFmpeg's source or from a test.
* A copy to another container, an everyday step, is covered like the file it was made from.

## Considered Options

* Count a set that is byte for byte one of the six made-up ones, in the first configuration, from
  the first slice that uses it
* Count every set of the first configuration from the first slice that uses it
* Leave the configuration out for H.264 in MXF

## Decision Outcome

Chosen option: "Count a set that is byte for byte one of the six made-up ones, in the first
configuration, from the first slice that uses it", because it is the only option that covers the
copies and holds back nothing but six known strings of bytes. This narrows ADR 0192 for H.264
alone.

* The reader of H.264 parameter sets knows the six made-up sequence parameter sets by their
  SHA3-256 digests. A digest covers the set from its header byte to its last byte that is not
  zero, so the set is found behind start codes with the zero bytes FFmpeg's tables have after
  it, and inside the configuration record of a copy, which has none.
* Such a set in the configuration the stream starts with does not count when it is read. It
  keeps its colour description, and a picture parameter set read while it is in place keeps it
  too ([ADR 0258](0258-h264-picture-sets-retain-their-sequence-description.md)). The first slice
  that names such a picture parameter set hands the description to the comparison of ADR 0192,
  before FFmpeg decodes the packet.
* Every other set counts when it is read, as before: the sets in the packets, the sets of a
  configuration that a packet brings along, also where their bytes are those of a made-up set,
  and a set of the first configuration with any other bytes.
* FFmpeg skips a unit whose header byte has its top bit set, and the reader takes such a unit by
  its type ([ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md)).
  Where the unit is a set that replaces a made-up one, FFmpeg goes on with the made-up one.
  Behind a length, FFmpeg ends a unit at the bytes 0, 0, 1 and reads what follows as a unit of
  its own, which the reader does not see and which may name a made-up set again. H.264 allows
  neither kind of unit. After one the reader cannot tell which sets FFmpeg holds. So when the
  reader meets such a unit, every made-up set of the first configuration counts at once, whether
  or not the stream has replaced it, and a made-up set read later counts when it is read. The
  same descriptions then count as before this record, later and in another order.

Why a made-up set that no slice uses reaches no frame: FFmpeg's H.264 decoder copies the range
and the colours of a set to its context only in `h264_init_ps` in `libavcodec/h264_slice.c`,
which a slice calls for the set its picture parameter set was read with. Reading the
configuration (`ff_h264_decode_extradata`) stores the sets and copies no colours, and FFmpeg's
H.264 parser sets none. A slice reaches the made-up set only through a picture parameter set
that was read while the made-up set had its number. Where every picture parameter set the slices
name was read after a sequence parameter set of the stream took that number, no slice reaches
the made-up set.

### Analysis versions

No version moves ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). Files that
got no verdict get one. No file that had a verdict gets another, and the pinned results of the
fixtures that existed, the reference set and the real footage stay the same.

### Consequences

* Good, because AVC-Intra, XAVC and other H.264 in MXF at these widths get a verdict on the
  colours of their own sets, and so do their copies in MP4 and MOV.
* Good, because a stream whose own sets differ is refused as before, beside a made-up set too.
* Good, because a made-up set that a slice does use still counts: an AVC-Intra stream whose
  first frames have no sets and whose later frames bring some that state no colours is
  refused. FFmpeg tags all its frames with the full range and BT.709 of the made-up set.
* Bad, because the list of digests must follow FFmpeg's tables. If an FFmpeg update changes a
  table, the made-up set counts when read again and the fixture for its width gets no verdict,
  which the decoder tests show at the pin change.
* Bad, because a player that takes the colours of an MP4 copy from the set in its configuration
  record alone would show the full range, and seizurecheck reads the frames as FFmpeg does, with
  the stream's own sets. `docs/what-a-pass-does-not-cover.md` says so.
* Neutral, because an AVC-Intra stream without sets of its own is still decoded with the made-up
  sets. Which range its frames are read at is decided in
  [ADR 0505](0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md).
* Bad, because a digest tells the bytes of a set and not who wrote it. A file whose own first
  configuration holds one of the six strings of bytes is read like one FFmpeg made the set up
  for: where the packets replace the set before a slice uses it, or no slice ever names it, the
  set does not count, and such a file is no longer refused where its other sets differ from it.
  FFmpeg tags no frame of such a file from that set.
* Bad, because the reader can still take a made-up set as replaced where FFmpeg keeps it, in
  the first of the differences ADR 0085 lists: a picture parameter set that FFmpeg refuses
  further in than the reader reads it, for slice groups among other things. FFmpeg then decodes
  the slices with the made-up set and gives the frames its colours, and for the reader the
  made-up set does not count. Before this record such a stream was refused where its own sets
  describe the colours in another way than the made-up one.
  Such a stream breaks a rule of H.264 or uses a feature FFmpeg does not decode.

### Confirmation

`crates/seizurecheck-decode/tests/decode/made_up_sets.rs` reads one MXF file for each of the six
made-up sets with the narrow range and BT.709 of the stream's own sets, AVC-Intra of class 100 in
MXF and of class 50 in MOV as files that state no colours, and the MP4 copy of a long-GOP stream.
It refuses a stream in MXF whose own sets differ, an AVC-Intra stream whose first frame uses the
made-up sets and whose second brings its own, and an MP4 file whose configuration record holds
the made-up set with another level. `lossless.rs` compares every sample of the six MXF files with
the source. The unit tests in `crates/seizurecheck-decode/src/h264.rs` cover a made-up set that is
replaced, used by a slice, kept by its picture parameter set, read behind start codes, brought by
a later configuration or by a packet, and a unit that FFmpeg skips or that holds a start code,
before and after the stream replaces the made-up sets.
`ffmpeg_makes_up_the_six_sets_the_h264_reader_lists_and_each_states_the_full_range_and_bt709` in
`crates/seizurecheck-decode/src/ffi/mod.rs` reads the configuration the linked FFmpeg gives each
of the six MXF files and the two AVC-Intra files, and holds its set against the reader's list.
`crates/seizurecheck-cli/tests/reports.rs` checks the verdicts and the colours in the report.

## Pros and Cons of the Options

### Count a set that is byte for byte one of the six made-up ones, in the first configuration, from the first slice that uses it

The reader tells the made-up sets by a digest of their bytes and holds their description back
until a slice uses them.

* Good, because only bytes FFmpeg is known to write are treated in a new way.
* Good, because the MXF files, the MOV files and the copies are covered by one rule.
* Bad, because the digests are tied to FFmpeg's tables.

### Count every set of the first configuration from the first slice that uses it

Any set of the first configuration that a set with the same number replaces before the first
slice would not count, as issue 471 proposed.

* Good, because it needs no list of digests.
* Bad, because the configuration record of an MP4 file is a set the file states. Where it
  describes the colours in another way than the sets in the packets, the file contradicts itself
  and players differ in which of the two they take, so a verdict on FFmpeg's choice would rest on
  a reading that seizurecheck cannot show holds.

### Leave the configuration out for H.264 in MXF

The reader would not read the first configuration of an H.264 stream that FFmpeg's MXF reader
opened.

* Good, because it is the smallest change.
* Bad, because the copies the ffmpeg program makes, and AVC-Intra in MOV, stay refused.
* Bad, because a stream without sets of its own would be decoded with a set the reader never
  saw, and a later set of its own with another description would pass unnoticed.

## More Information

FFmpeg 9.0.3 as linked, and FFmpeg 8.1.3 with libx264 for the fixtures. The six digests, in the
order of `MADE_UP_SETS` in `crates/seizurecheck-decode/src/h264.rs`: 1920 wide progressive and
interlaced, 1440 wide progressive and interlaced, 1280 wide, 960 wide.

x264 writes an AVC-Intra frame at the fixed size of its class, padded with filler data, 568,832
bytes at class 100 for 1080 lines. The fixtures leave the filler out (`filter_units` with
`remove_types=12`), which changes no slice. A stream of x264 at class 50 without its sets decodes
with FFmpeg's made-up sets to the same samples as with its own, and FFmpeg tags its frames with the
full range and BT.709: the two sets differ in the colour description and not in what the decoder
needs.

FFmpeg tags the six frames of `unproven-colour-description-after-none.mxf` as BT.709, though the
sets of the first three describe no colours, and the four frames of
`unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov` with the full range and BT.709,
though the sets of the last three describe none. Both stay refused.

`h264/SonyXAVC_LongGOP_green_pixelation_early_Frames.MXF` of FFmpeg's test suite is a Sony XAVC
recording, 1920 by 1080, interlaced, 4:2:2 at 10 bits, whose own sets state no colours. ADR 0192
lists it as refused for sets that go "from a full range BT.709 description to none": the first of
the two was the made-up set. With this record seizurecheck reads its six frames and refuses the
file as damaged where it is cut off, inside the MXF item at byte 2,477,568, as it did before
ADR 0192. It is the one sample of the suite with H.264 in MXF.

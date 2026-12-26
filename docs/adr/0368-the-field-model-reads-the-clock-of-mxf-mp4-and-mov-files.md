---
status: accepted
date: 2026-12-08
decision-makers: ["implementing coding agent, on [issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The field model reads the clock of MXF, MP4 and MOV files

Narrowed by [ADR 0630](0630-one-list-with-ids-names-everything-a-pass-leaves-out.md): the reason that
the fields were not measured ends the entry `flashes-between-fields` of `not_covered`, and
`fields_not_measured` is gone.

Narrowed by [ADR 0428](0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md): where the track states the other field order, the
report names flashes shown in that order as not checked.

Narrowed by [ADR 0414](0414-the-field-model-admits-mpeg-2-field-pictures.md), which admits
MPEG-2 frames coded as two field pictures in one packet when both fields pass the header
checks and the container gives the frame's time.
Narrowed by [ADR 0623](0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md): MP4 and MOV files with Motion JPEG
are measured too, in the order in which their fields are coded.
Narrowed by [ADR 0624](0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md): so are MOV
files with uncompressed Avid video.
Narrowed by [ADR 0626](0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md): so are MP4 and MOV files with
Canopus HQ, HQA and HQX video, in the order its pictures state.
Narrowed by [ADR 0628](0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md): where FFmpeg
gives no average frame rate for an MXF track, the rate is the one its picture descriptor states, and MXF files with
Canopus HQ, HQA and HQX video are measured too.

## Context and Problem Statement

[ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md) measures an
interlaced file as frames and as fields, but only where the spatial-bob-repeat model of
[ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) admits it:
FFV1 in an indexed AVI file and MPEG-2 frame pictures in an MPEG transport stream. MXF and MOV,
the containers broadcast deliveries use, were refused. A strobe of 24 flashes a second, sampled
as a 1080i25 camera takes its fields and delivered in MXF or MOV, still passed ITU-R BT.1702-3 and Ofcom (see More
Information). The refusal said nothing about why: the report named flashes between the fields as
not checked and gave no reason. Which interlaced files can the model measure, and what does the
report say about the others?

## Decision Drivers

* A missed hazard is the worse error.
* The model claims no more than the file states: the time of each picture, the field order, a
  top row that is the top row stored, and which chroma rows belong to which field (ADR 0264).
* A user who gets no field measurement learns which condition the file does not meet.
* A progressive file keeps its report byte for byte.

## Considered Options

* Read the clock the container states, and the field order the decoder gives each picture
* Parse each codec's own syntax for the field order and the timing, as for MPEG-2 in a transport
  stream
* Take FFmpeg's timestamps in any container
* Keep the two formats

## Decision Outcome

Chosen option: "Read the clock the container states, and the field order the decoder gives each
picture", because MXF and MOV state an exact duration for every picture in a structure
seizurecheck can check, and the decoders of the codecs it admits set the field order of each
picture from the coded stream.

* **The codecs.** MPEG-2, H.264, ProRes and DNxHD. For 4:2:0, the chroma rows belong to the
  fields in turn, as H.262 (02/2000) section 6.1.1.8 and H.264 (08/2021) section 6.2 define for an interlaced frame;
  4:2:2 and 4:4:4 give each row its own chroma. Any other codec is refused.
* **MXF.** FFmpeg's time base for the track is the inverse of its edit rate, and it times each
  frame-wrapped picture by its edit unit. Where the file gives a picture no time, as the DNxHD
  MXF files written for this record do, FFmpeg fills it in one edit unit after the picture
  before; a picture lost from such a file therefore moves the later fields as it moves the later
  frames. The model needs a stated frame rate, one picture per edit
  unit (frame rate times time base is 1), a time on every picture and a duration of one edit
  unit.
* **MP4 and MOV.** seizurecheck reads the `stts` box of the track itself. Every sample must have
  the same duration, the time base must be one over the track's timescale, and every picture
  must last that duration, so an edit list that shows a picture in part is refused. A
  time-to-sample box other than version 0 without flags, two of them, one that times another
  number of samples than the sample size box (`stsz` or `stz2`) holds, or either box stating
  another number of entries than it holds refuses the whole file, as
  [ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md) does with
  what no tool writes; seizurecheck reads these boxes of the video track of every MP4 and MOV
  file when it opens it. In a fragmented file they time the pictures before the first fragment,
  and they are checked the same way. The field model refuses a fragmented file: its fragments
  state the durations, which seizurecheck does not read for the model.
* **Field order.** The decoder's flag on each picture, which players follow. The container's
  order is not used, neither to admit nor to refuse: FFmpeg's MOV writer stated the opposite
  order in the `fiel` atom of the interlaced ProRes and MPEG-2 files written for this
  record (see More Information). Issue 439 asked for the container and the stream to state the
  order; a rule that refused every such file would leave its fields unmeasured, the miss this
  change removes. The MXF files written here stated the decoder's order. Where a container states
  the other order, the fields are measured in the order of the coded stream, which FFmpeg's
  decoders give each picture.
* **The picture.** No display matrix and no container crop. A crop in the coded stream keeps the
  field parity: in an interlaced H.264 stream the crop of H.264 (08/2021) section 7.4.2.1.1 moves the top
  and the bottom edge in steps of two rows, four in 4:2:0, so row 0 stays a row of the top field
  and chroma row 0 one of its chroma rows.
* **MPEG-2 headers.** Every MPEG-2 picture must pass the checks of the transport stream path
  before the container times it: a frame rate seizurecheck reads, equal to the container's, a
  display size equal to the coded size, `chroma_420_type` equal to `progressive_frame` in 4:2:0,
  and a frame picture. A frame coded as two field pictures stays refused in MXF and MOV as in a
  transport stream.
* **The reason.** A refusal names the condition and what in the file showed it, such as "the
  field model cannot prove the exact time of each picture (the sample table of the video track gives
  some pictures 512 ticks and others 1024, and the model needs one duration for all of them)".
  The summary says "The fields were not measured: ...", the JSON report gives the same text as
  `fields_not_measured`, and the HTML report shows it where it describes the field model.
  `presentation.stopped` gives the reason in the same words.

This narrows ADR 0264: the model admits MXF, MP4 and MOV files, and takes the field order from
the decoder's flag on each picture in them.

### Consequences

* Good, because the 1080i25 strobe fails ITU-R BT.1702-3 and Ofcom in the fields in every MXF
  and MOV variant tried, and so do the field patch fixtures.
* Good, because a file the model refuses says why, so a user can tell a format seizurecheck does
  not read from a file that states no exact timing.
* Bad, because every admitted interlaced MXF or MOV file takes a second pass at twice the frame
  rate, as ADR 0364 describes for the formats it admitted: the 6 s 1080i25 MPEG-2 strobe in MXF
  took 42.3 s instead of 14.0 s, one run each on 8 threads of a shared host.
* Bad, because a player that follows a container's field order where it differs from the
  stream's shows each pair of fields the other way round, and that can change the count: frames
  of a dark and a lit field `01|00|10` change 4 times between fields, `10|00|01` 2 times.
  [Issue 618](https://github.com/martinfrancois/seizurecheck/issues/618) is about measuring
  both orders.
* Bad, because the report of an interlaced file the model refuses gains `fields_not_measured`,
  so its digest changes.
* Neutral, because a stream that flags its pictures interlaced but codes progressive frames, as
  some H.264 files with `pic_struct` do, gets its fields measured: both fields of such a frame
  come from one moment, so motion adds no flash between them, though still detail one row high
  can fail in the fields as ADR 0364 describes, and the frames are still measured.

### Confirmation

* `mxf_mov_and_mp4_field_presentation_takes_each_pictures_time_from_the_container`,
  `the_chroma_rows_of_interlaced_h264_belong_to_the_fields_in_turn` and
  `the_field_model_names_the_condition_a_container_file_does_not_show` in
  `crates/seizurecheck-decode/tests/decode/presentation.rs`.
* `a_strobe_near_the_frame_rate_in_a_1080i25_mxf_file_fails_in_its_fields`,
  `a_strobe_near_the_frame_rate_in_a_1080i25_mov_file_fails_in_its_fields`,
  `the_summary_and_the_reports_name_the_condition_the_field_model_finds_unmet` and
  `an_interlaced_mpeg2_tff_mxf_fails_a_flash_between_its_fields_without_an_option` and the tests beside it in
  `crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### Read the clock the container states, and the field order the decoder gives each picture

The MXF edit rate or the MP4 and MOV sample table times each picture, and the decoder's flag on
each picture gives its field order.

* Good, because one check covers four codecs in three containers.
* Good, because it reads only what the file states: no duration is estimated.
* Bad, because a file with pictures of different durations is refused, though most of its
  pictures may be uniform.

### Parse each codec's own syntax for the field order and the timing

A parser per codec reads the field order and the timing from the coded pictures, as seizurecheck
does for MPEG-2 in a transport stream.

* Good, because it would not depend on FFmpeg's flags.
* Bad, because ProRes and DNxHD state no timing in their syntax, so the container's clock is
  needed anyway, and the parsers would repeat what the decoders do.

### Take FFmpeg's timestamps in any container

The model takes the time FFmpeg gives each picture, whatever the container.

* Good, because it admits the most files.
* Bad, because FFmpeg fills in a time a file lacks, which breaks the condition of ADR 0264 that
  the file states each picture's time.

### Keep the two formats

The model reads FFV1 in AVI and MPEG-2 in a transport stream only, as before.

* Good, because nothing changes.
* Bad, because the strobe of issue 439 keeps passing in the files broadcasters deliver.

## More Information

**The strobe.** A black frame with a full-frame flash to white 24 times a second from 1 s to
5 s, sampled 50 times a second as an interlaced camera takes its fields and woven into 1920 by 1080 frames at 25 a second, made with
FFmpeg 8.1.3's `lavfi`, `geq` and `tinterlace`. The command built from `main` at `fcf7bfd4` and
the command of this change, under ITU-R BT.1702-3 and Ofcom:

| File | `main` | This change |
| --- | --- | --- |
| MPEG-2 4:2:2 in MXF, top and bottom field first; MPEG-2 4:2:0 in MXF | pass | fail in the fields |
| DNxHD in MXF and in MOV | pass | fail in the fields |
| ProRes 422 HQ in MOV, top and bottom field first | pass | fail in the fields |
| MPEG-2 4:2:2 in MOV | pass | fail in the fields |
| H.264 in MP4 and in MOV | pass | fail in the fields |
| MPEG-2 4:2:0 in a transport stream | fail in the fields | fail in the fields |
| H.264 in a transport stream | pass | pass; the fields were not measured, and the summary says seizurecheck does not read the field timing of this file |

**FFmpeg's field order in MOV.** For a frame flagged top field first, the `ffmpeg` program sets
the encoder's field order to `AV_FIELD_TB`, which `libavcodec/defs.h` documents as "Top coded
first, bottom displayed first", and the MOV writer stores it in `fiel` as 9, bottom field first.
FFmpeg reads that back as bottom field first while the ProRes and MPEG-2 decoders flag every
picture top field first; the DNxHD MOV stated no order. [Trac ticket 8991](https://trac.ffmpeg.org/ticket/8991) reports this for
v210 in MOV and is open; H.264 from x264 got no `fiel` atom here. [Ticket 6577](https://trac.ffmpeg.org/ticket/6577) and a
[2017 patch on the labels](https://lists.ffmpeg.org/pipermail/ffmpeg-devel/2017-August/214848.html)
discuss what the values mean. MXF states the order as the decoders do.

**Not admitted.** An MPEG program stream: FFmpeg's reader gives no time to a picture that shares
a PES packet with the one before, and the frame clock then has no duration to place it, so the
file would get no verdict ([issue 614](https://github.com/martinfrancois/seizurecheck/issues/614)).
H.264 in a transport stream needs the rate of its sequence parameter set joined to the PES times
([issue 613](https://github.com/martinfrancois/seizurecheck/issues/613)). Both stay measured as
frames, with the reason.

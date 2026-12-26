---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; martinfrancois has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The descriptor of an MXF track states its frame rate where FFmpeg gives none

## Context and Problem Statement

[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md) measures the fields of an MXF file only with
one picture in each edit unit. It compares the edit rate of the track with the average frame rate FFmpeg gives. FFmpeg
works that average out from the packets it reads to open a file. It reads a single one where the first picture tells it
everything, as with ProRes and Canopus HQ, HQA and HQX, and then gives no average. So interlaced ProRes in MXF was
measured as frames only, and a strobe that lights one field of each frame passed with a note
([issue 1054](https://github.com/martinfrancois/seizurecheck/issues/1054)). Where does the frame rate come from in such
a file?

## Decision Drivers

* A missed hazard is the worse error.
* The model takes no time that the file does not state (ADR 0368).

## Considered Options

* Take the sample rate the picture descriptor states
* Let FFmpeg read more packets when it opens a file
* Take the rate FFmpeg guesses
* Leave such files without a measurement of their fields

## Decision Outcome

Chosen option: "Take the sample rate the picture descriptor states", because every descriptor has to state it, and it
answers the question of ADR 0368.

* SMPTE ST 377-1:2019 requires a sample rate in the descriptor of each track (Annex F.2). For pictures it is the rate of
  the stored fields or frames, and it is twice the edit rate where an edit unit holds a frame whose two fields are
  each stored as a picture of its own (G.2.2). An interlaced frame coded as one picture counts once. So one picture in
  each edit unit means that the two rates are equal.
* It counts where every picture descriptor in the header states the same one and the header is final, as for the
  other statements seizurecheck takes from there
  ([ADR 0482](0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md)). Otherwise the report says
  that the header gives no single, final frame rate.
* Where FFmpeg gives an average, that one still counts. It comes from the packets.
* Canopus HQ, HQA and HQX in MXF are measured too, in the order each picture states. This narrows
  [ADR 0626](0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md), which left them out for want of a rate.

### Consequences

* Good, because a strobe between the fields of a ProRes or Canopus file fails in MXF as it does in MOV.
* Bad, because such a file takes a second pass, as every file the field model admits.
* Bad, because a file whose descriptor states a wrong rate that equals the edit rate is measured as if each picture
  lasted one edit unit. FFmpeg gives its frames the same times, so the measurement of the frames has the same error.
* Bad, because ProRes with one frame in each edit unit, whose descriptor says that the fields are stored apart and
  states 50 fields a second, still gets no measurement of its fields. No program is known to write such a file, and the
  report names the two rates.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): a file that passed can fail.

### Confirmation

* `an_interlaced_prores_tff_mxf_fails_a_flash_between_its_fields_without_an_option` and
  `canopus_video_fails_a_flash_between_its_fields_without_an_option` in `crates/seizurecheck-cli/tests/cli.rs`.
* `an_mxf_file_without_a_frame_rate_for_whole_pictures_says_why_its_fields_are_not_measured` in the same file, for a
  header that is not final and a descriptor that states another rate than the edit rate.
* `mxf_mov_and_mp4_field_presentation_takes_each_pictures_time_from_the_container` in
  `crates/seizurecheck-decode/tests/decode/presentation.rs`.
* `the_descriptors_state_the_frame_rate_only_where_they_agree` in
  `crates/seizurecheck-decode/src/mxf/picture_descriptor.rs`.

## Pros and Cons of the Options

### Take the sample rate the picture descriptor states

seizurecheck reads the item with the sample rate from the picture descriptors it reads already.

* Good, because the file states the rate itself.
* Good, because nothing else about how a file is opened changes.
* Bad, because a program can write a wrong one.

### Let FFmpeg read more packets when it opens a file

An option of FFmpeg makes it look at more packets of every file, so that it can work out an average.

* Good, because the average comes from the packets.
* Bad, because it changes how every file is opened, and each takes longer.
* Bad, because the average comes from the durations FFmpeg gives the packets, and it takes those from the edit rate where
  the file states none.

### Take the rate FFmpeg guesses

FFmpeg gives a second rate for every stream (`r_frame_rate`).

* Good, because it is always there.
* Bad, because without an average it is the inverse of the time base, which is the edit rate itself. The comparison
  would always succeed.

### Leave such files without a measurement of their fields

The frames are measured, and the report says why the fields are not.

* Good, because it needs no change.
* Bad, because ProRes in MXF is a common delivery of interlaced television, and a strobe in it passes.

## More Information

Found on 2026-12-26: ProRes gets no average, with and without a sound track, from FFmpeg 8.1.4 and from the FFmpeg 9.0.3
seizurecheck links. DNxHD gets one in files of three pictures or more, because its decoder asks for more than one packet.
FFmpeg's MXF writer takes no Canopus video. The test file is a ProRes file whose pictures and labels are written over.

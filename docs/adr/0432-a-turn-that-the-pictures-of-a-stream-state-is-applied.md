---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 609, a turn stated in an H.264 or HEVC display orientation message is not applied](https://github.com/martinfrancois/seizurecheck/issues/609), which martinfrancois put in milestone 0.4.0 at high priority"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A turn that the pictures of a stream state is applied

## Context and Problem Statement

[ADR 0365](0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md) turns and mirrors the
picture as the container's display matrix asks. An H.264 or HEVC stream can state the turn in its
pictures instead, in a display orientation message (an SEI message of payload type 47). FFmpeg's
decoders read the message and give the decoded picture a display matrix of its own
(`ff_h2645_sei_to_frame` in `libavcodec/h2645_sei.c` of FFmpeg 9.0.2), and the `ffmpeg` program turns
the picture by it. seizurecheck read only the container's matrix, so it analysed such a picture as
stored, without a word in the report.

Issue 609 measured it with a block of 120 by 120 pixels flashing in a picture of 540 by 960 as
shown, stored as 960 by 540 with the turn in a message: WCAG and Trace failed it in a window of 170
by 128 pixels, the one of the stored shape, where the same pictures stored upright pass every rule
set. The pattern band comes from the stored shape too, so coarse stripes can pass where the picture
as shown fails.

What FFmpeg 9.0.2 gives the pictures, read from its source and checked with the `ffmpeg` program
on the fixtures of this record:

* `ff_decode_frame_props` in `libavcodec/decode.c` copies the container's display matrix into
  every decoded picture. A matrix that a picture states is added after it, so a picture can carry
  two.
* The H.264 decoder forgets the message at the start of each access unit
  (`ff_h264_sei_uninit` in `libavcodec/h264_sei.c`). FFmpeg's `h264_metadata` filter writes it
  before each key picture, so only those pictures get the matrix. The message says how long the
  turn lasts, and the HEVC decoder keeps it until a picture cancels it.
* The `ffmpeg` program keeps the last matrix it saw for the pictures without one
  (`ifilter_parameters_from_frame` in `fftools/ffmpeg_filter.c` copies a matrix only when a
  picture has one), so it turns the 30 pictures of the file of issue 609 alike, although only the
  first carries the matrix.
* FFmpeg also turns an EXIF orientation of a PNG, JPEG or WebP picture into such a matrix.

How does the analysis get the turn the pictures state, and what happens when the pictures and the
container disagree?

## Decision Drivers

* A viewer sees the same picture whether the turn is stated in the container or in the pictures,
  so the verdicts must be the same ([ADR 0365](0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md)).
* A missed hazard is worse than a false rejection.
* The turn is read as FFmpeg's player tools read it.
* Every frame of a video is turned alike: the analysis has one frame size.

## Considered Options

* Read every display matrix FFmpeg gives each picture, and refuse a video whose pictures ask for two turns
* Parse the display orientation message in seizurecheck's own H.264 and HEVC readers
* Read the matrix of the first picture only
* Keep reading the container only and document the gap

## Decision Outcome

Chosen option: "Read every display matrix FFmpeg gives each picture, and refuse a video whose
pictures ask for two turns", because it gives the turn of the first picture the way the `ffmpeg`
program reads it, for every codec FFmpeg reads one for, and it checks every later picture against
it, so a video that players show in two ways gets no verdict instead of a guess.

* The turn of a video is the container's display matrix where it states one, or else the matrix
  FFmpeg gives the first picture. `VideoInfo::display_matrix` reports it, and `PresentedVideo`
  turns every frame by it, as ADR 0365 says.
* A picture whose matrices disagree with each other gets no verdict: the container asks for one
  turn and the picture for another, and the `ffmpeg` program follows the container while a player
  that reads the message follows the picture.
* A picture that asks for another turn than the pictures before it gets no verdict, since every
  frame is turned alike.
* A picture with no matrix keeps the turn of the pictures before it, as the H.264 decoder gives
  the matrix only to the picture that carries the message.
* A key picture with no matrix after pictures whose turn came from the pictures themselves gets no
  verdict. A key picture starts a new sequence, which in H.264 and HEVC ends the turn the message
  stated, but the `ffmpeg` program keeps the turn, so seizurecheck cannot tell which picture is
  shown. Where the container states the turn, a picture with no matrix keeps it. The rule rests on
  what FFmpeg gives each picture: its HEVC decoder keeps the turn on a later key picture without
  the message, so such an HEVC stream is turned throughout, as the `ffmpeg` program shows it.
* The interpretation `picture-turned-as-the-file-asks` names a turn stated either way, and its text
  says that the file asks for it.

### Consequences

* Good, because a turned file whose turn is in its pictures gets the verdicts, reports and stills
  of the same pictures stored upright, like one whose turn is in its container.
* Good, because a file that players show in two ways is refused with both turns in the message.
* Good, because an EXIF orientation of a PNG, JPEG or WebP picture is applied as the `ffmpeg`
  program applies it, through the same matrix.
* Bad, because a video whose message turns its first part and not its second, or whose container
  and pictures disagree, gets no verdict where a player shows one of the two pictures.
* Bad, because a refusal at a later picture comes only when the decoding reaches it.
* Bad, because the verdicts of such files change, so every rule set's analysis version goes up.

### Confirmation

`a_turn_stated_in_the_pictures_turns_every_frame_as_the_ffmpeg_program_shows`,
`a_turn_by_90_degrees_stated_in_the_pictures_reads_as_a_transpose_with_the_columns_reversed` and
`pictures_that_ask_for_two_turns_are_not_read` in
`crates/seizurecheck-decode/tests/decode/orientation.rs`,
`a_turn_the_pictures_state_lasts_until_a_key_picture_without_one` and
`a_turn_the_container_states_holds_for_every_picture` in
`crates/seizurecheck-decode/src/orientation.rs`, the three tests
`*_stored_on_its_side_*judged_as_upright` in `crates/seizurecheck-cli/tests/reports.rs`, which
run on `portrait-*-stored-on-its-side-with-a-display-orientation.mp4` too, and
`a_file_whose_pictures_ask_for_another_turn_than_its_container_gets_no_verdict` in
`crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### Read every display matrix FFmpeg gives each picture, and refuse a video whose pictures ask for two turns

Each decoded picture's display matrices are read from its side data and held against the turn of
the pictures before it.

* Good, because FFmpeg's reading of the message is the one its player tools use, for H.264, HEVC
  and the EXIF orientation of pictures alike.
* Good, because it costs a look at each picture's side data, which most pictures do not have.
* Bad, because it follows FFmpeg's choices, such as giving the H.264 matrix only to the picture
  with the message, so the rules for pictures without one are seizurecheck's own.

### Parse the display orientation message in seizurecheck's own H.264 and HEVC readers

seizurecheck would find the message among the units of each access unit itself.

* Good, because it would see where the message stands and how long it lasts.
* Bad, because it needs a parser of SEI messages for two codecs, and its reading could differ from
  FFmpeg's, which the player tools use.

### Read the matrix of the first picture only

The turn of the first picture would be applied to the whole video, and later pictures would not
be looked at.

* Good, because it is the smallest change.
* Bad, because a video whose turn changes would be analysed with one turn, while a player that
  follows each picture shows another.

### Keep reading the container only and document the gap

The limits page would go on naming the turn in the pictures.

* Good, because it costs nothing.
* Bad, because it keeps the wrong verdicts measured in issue 609, a missed hazard among them.

## More Information

The fixtures are made by `crates/seizurecheck-decode/tests/fixtures/generate.sh` with the
`h264_metadata` filter of FFmpeg 8.1, which writes the message before each key picture, and the
script writes the HEVC message byte by byte. For each of the seven ways to turn or mirror a picture, the
`ffmpeg` program 9.0.2 gave the file with the message and the file with the container's matrix the
same frames.

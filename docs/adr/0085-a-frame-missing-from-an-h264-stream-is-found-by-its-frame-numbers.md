---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A frame missing from an H.264 stream is found by its frame numbers

Narrowed by [ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md): the reader looks for
the mark after which the count starts again, and gives no verdict where it cannot read that far.

Narrowed by [ADR 0258](0258-h264-picture-sets-retain-their-sequence-description.md): picture parameter sets retain the
sequence description they resolved when read, independently of later sequence-set replacements.

Narrowed by [ADR 0265](0265-h264-counts-follow-the-active-sequence.md): counts follow the active slice number properties,
not parameter-set map updates.

## Context and Problem Statement

[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) ends the decoding at every sign of
damage FFmpeg gives. One kind of damage gives none: a whole frame that is missing from an H.264
stream that is otherwise well formed. FFmpeg's decoder puts a copy of an earlier frame in its
place and predicts the frames after it from that copy, up to the next key frame. The calls
report success, no frame carries a flag, and the log holds no error. The frames differ from
the ones the video shows, so a verdict on them is a verdict on another video. How does the
decoder find the missing frame?

## Decision Drivers

* A frame that other frames depend on must not go missing without an error.
* An undamaged file must not be refused.
* The answer must not depend on the number of decoder threads.

## Considered Options

* Follow the frame numbers of the stream in the decoder
* Take FFmpeg's debug message about a frame number as the sign of a missing frame
* Leave a missing frame to FFmpeg

## Decision Outcome

Chosen option: "Follow the frame numbers of the stream in the decoder", because it is the only
one of the three that found every lost frame others depend on in the trial below.

H.264 numbers the frames that other frames depend on (`frame_num`). A picture carries the
number of the last such frame when it is the second field of that frame, and the next number
otherwise. `crates/seizurecheck-decode/src/h264.rs` reads the parameter sets and the start of every
slice header of a packet before FFmpeg gets the packet. A number that is neither the one of
the last frame others depend on nor the next ends the decoding with "the H.264 stream goes
from frame number 3 to 5, so at least one frame is missing". The count starts at the first
picture others depend on, whether or not it is an IDR picture, so a recording that begins in
the middle of a broadcast is followed too. An IDR picture starts the count again and is never
reported itself.

A frame number can only be read with the parameter sets of its slice, which state how many
bits it has. The reader therefore has to hold the sets FFmpeg holds:

* It takes them from the same places: the configuration the stream starts with, the units of
  each packet, a new configuration that a packet brings along as side data, which FLV and MP4
  files use when the sets change, and a packet that is itself a configuration record.
* It splits a packet into units by the test FFmpeg uses (`decode_nal_units` in
  `libavcodec/h264dec.c`), start codes or lengths.
* It forgets a sequence parameter set that it cannot read up to the field it needs, or that
  FFmpeg refuses at one of the fields up to there, together with any older set of the same
  number. Slices that name a set the reader does not hold are passed over.
* It starts the count again, at the next picture others depend on, after a slice it passed
  over and after a parameter set that is new or differs from the one it replaces. The numbers
  on the two sides may not be of one kind. A set that a stream repeats unchanged, as most do
  before key frames, leaves the count as it is.

The rule reports nothing in these cases:

* The stream states that its frame numbers may have gaps
  (`gaps_in_frame_num_value_allowed_flag`). Encoders that drop frames to offer a lower frame
  rate write such streams. A frame lost from one is not noticed.
* The number found is 0 or 1. A picture can mark every earlier frame as unused, after which
  the count starts again. The reader finds that mark since ADR 0610, but this rule does not use it.
  A loss right before a 0 or a 1 is not noticed.
* As many frames are lost as the stream has numbers, or one fewer, so that the next number is
  again the last one or the one after it. A stream has 16 numbers at the least.
* No other frame depends on the missing frame. Its number is the one the next picture carries
  anyway.
* The frames are missing at the end of the stream.
* The reader does not hold the parameter sets of a slice, or cannot read the slice header.
  FFmpeg reports most of what stops the reader as an error, which ends the decoding. Where it
  decodes on, a frame lost from there on is not noticed.
* The frame is lost right where the count starts again: after a parameter set that is new or
  changed, or after a slice the reader passed over, up to the next picture others depend on.

Five differences to FFmpeg are left. Each needs a stream that breaks a rule of H.264 or uses
a feature FFmpeg does not decode, and
[issue 27](https://github.com/martinfrancois/seizurecheck/issues/27) is about closing them:

* The reader takes a picture parameter set by its first two fields, its number and the number
  of its sequence parameter set. FFmpeg refuses some picture parameter sets further in, for
  slice groups among other things, logs at most a warning for these and keeps the set it had.
  If such a set replaces one that names a sequence parameter set with another width of frame
  numbers, the reader reads the slices with the wrong width. FFmpeg then decodes these slices
  with the old set, so the pictures are wrong in any case.
* FFmpeg reads a slice with the sequence parameter set that its picture parameter set named
  when FFmpeg read the picture parameter set. The reader takes the newest sequence parameter
  set of that number. The two differ when a stream replaces a sequence parameter set and does
  not send the picture parameter set again.
* FFmpeg reads the set numbers 32 to 34, which H.264 does not allow, as 31. The reader takes
  no set with such a number.
* FFmpeg skips a unit whose header byte has its top bit set. The reader takes the unit by its
  type.
* In a configuration with start codes FFmpeg stops at the first parameter set it refuses. The
  reader reads the sets after it too.

### Consequences

* Good, because a missing frame that others depend on is refused wherever it stands, also
  between frames nothing depends on and in a stream that starts without an IDR picture.
* Good, because the check runs on the packets in the order of the file, on the thread that
  reads them, so decoder threads cannot change its answer.
* Bad, because the crate holds a reader for three H.264 headers next to FFmpeg's own. Where
  the two disagree, an undamaged file is refused or a gap is missed. The review found such a
  case before the merge: an FLV file whose parameter sets change in the middle was refused,
  because the reader did not take the new sets. 17 trial streams from one encoder, x264,
  decode without a false alarm. No stream from a hardware encoder, a phone or a broadcast
  was tried.
* Bad, because an H.264 stream that was joined at a picture other than an IDR picture is
  refused: the numbers jump at the join. Players show such a file, with a glitch at the join
  when the frames after it depend on frames that were cut away.
* Bad, because the cases above in which the rule reports nothing get a verdict.
  [Issue 12](https://github.com/martinfrancois/seizurecheck/issues/12) is about them and about
  the codecs whose decoder notices no missing frame at all.

### Confirmation

`crates/seizurecheck-decode/tests/decode/refusals.rs`:
`a_frame_missing_from_an_h264_stream_is_damage` (in MP4 and as a bare stream),
`a_frame_missing_between_frames_nothing_depends_on_is_damage`,
`an_h264_stream_that_starts_without_an_idr_picture_is_followed_too` and
`a_frame_missing_after_the_parameter_sets_changed_is_damage`.
`a_missing_frame_that_nothing_depends_on_is_not_noticed` pins a loss the rule cannot see.
`both_halves_of_a_stream_whose_parameter_sets_change_decode_to_the_source` in
`tests/decode/lossless.rs` holds an undamaged FLV file with two configuration records. The unit
tests of `crates/seizurecheck-decode/src/h264.rs` hold the cases no fixture reaches: fields,
numbers that wrap around, the flag for gaps, a packet with start codes in a stream of lengths,
a packet that is a configuration record, parameter sets FFmpeg refuses, and the count that
starts again.

## Pros and Cons of the Options

### Follow the frame numbers of the stream in the decoder

The decoder reads the frame number of every slice itself, before FFmpeg decodes the packet.

* Good, because it found every lost frame others depend on in the trial: four streams of 13
  frames with frames nothing depends on between the others, each written 12 times without one
  of its packets 1 to 12. 24 of the 48 files lack a frame others depend on, and all 24 are
  refused. The rule reports nothing for the other 24.
* Good, because it depends on no wording in FFmpeg's log.
* Bad, because it is a second reader of the stream that has to agree with FFmpeg's.

### Take FFmpeg's debug message about a frame number as the sign of a missing frame

FFmpeg's H.264 decoder logs "Frame num gap" at debug level when a number does not follow. The
log callback would count that message as damage.

* Good, because FFmpeg reads the stream, and the crate needs no reader of its own.
* Bad, because FFmpeg compares with the picture before, also when nothing depends on that
  picture. In the same trial the message came for 12 of the 24 files that lack a frame others
  depend on.
* Bad, because FFmpeg logs the message for the first picture of a stream that starts without
  an IDR picture, although nothing is missing. Such streams had to be left out of the rule.
* Bad, because FFmpeg logs it also for a gap the stream allows, and because a new FFmpeg
  version can reword a debug message.

### Leave a missing frame to FFmpeg

The decoder would hand out what FFmpeg decodes.

* Good, because it adds no code.
* Bad, because every frame after the missing one, up to the next key frame, is predicted from
  the wrong frame, and the analysis would give a verdict on frames the video does not show.

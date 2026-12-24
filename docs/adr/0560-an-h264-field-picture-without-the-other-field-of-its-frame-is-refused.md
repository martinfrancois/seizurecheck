---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An H.264 field picture without the other field of its frame is refused

Narrowed by [ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md): a field with the
frame number 0 completes one with another number only where that one marks every earlier picture as unused,
which seizurecheck now reads.

## Context and Problem Statement

H.264 can code a frame as two field pictures. When one of them is lost, FFmpeg's decoder leaves the
whole frame out and logs nothing (`h264_field_start` in `libavcodec/h264_slice.c`). The two fields of a
frame have one frame number, so the check of
[ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md) sees no gap. In
a test stream of 30 frames whose fourth frame alone is bright, the copy without one field of that frame
passed all six rule sets with 29 frames
([issue 893](https://github.com/martinfrancois/seizurecheck/issues/893)).

H.264 also allows a field that never had another one, a non-paired field (ITU-T H.264 clause 3). What
does seizurecheck do with a field that has no other field of its frame beside it?

## Decision Drivers

* A pass must not hide a frame that was never analysed.
* A whole stream of field pictures, or of fields and frames, is not refused.
* The rule is a simple check without a new parser.

## Considered Options

* Refuse every stream with such a field
* Tell a lost field from one the stream was coded without
* Analyse the rest and count the frames left out

## Decision Outcome

Chosen option: "Refuse every stream with such a field", because FFmpeg leaves the frame out in either
case, so the verdict would miss it whether the other field was lost or never coded.

`crates/seizurecheck-decode/src/h264.rs` reads whether each picture is a frame, a top field or a bottom
field. A field completes the field right before it when it has the other parity and the same frame
number. Two more rules come from the standard:

* It also completes that field when its own frame number is 0 and other pictures can depend on the first
  field. Such a first field can mark every earlier picture as unused and then counts as number 0 (ITU-T
  H.264 7.4.3), and that mark lies deeper in the slice header than seizurecheck read until ADR 0610.
* An IDR field completes only another IDR field. The standard does not let an IDR picture be the second
  field at all. FFmpeg joins two IDR fields into a frame, so seizurecheck accepts them.

A field that the next picture does not complete, or that is the last picture of the stream, ends the
decoding as damage. The reason names its parity and its frame number and says that at least one field is
missing, there or before it. Where the first field of a frame is lost, the second one can look like the
first field of the next frame. The fields then pair up wrongly until the frame number or the kind of
picture changes, or the stream ends, so the loss can lie before the field that is named.

The rule holds from the first picture sent to the decoder and in every container.

It makes a part of
[ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md)
unnecessary. A message about a missing reference no longer waits for the second field of its frame,
because a field left alone is refused before FFmpeg gets the picture after it.

### Consequences

* Good, because a lost field is found in reference frames and in others, first or second, and at the end
  of the file.
* Bad, because a stream that codes only one field of each frame gets no verdict. FFmpeg shows such a
  stream from its third field on, with each line doubled.
* Bad, because a recording that stops between the two fields of its last frame gets no verdict, though
  only that frame is incomplete. An H.264 recording that stops inside a picture is refused as well. An
  MPEG-2 recording that stops there is analysed up to the frame before
  ([ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md)). A
  recording that starts at the second field of a frame gets none either, where decoding can start at that
  field.
* Bad, because two lost fields can still go unnoticed, where the fields left pair up:
  * Neighbouring frames that no other frame depends on have one frame number. Losing a field of one and
    a field of another can leave pairs that look whole and one frame too few, as the loss of a whole
    frame does that ADR 0085 lists.
  * The second field of a frame that others can depend on and the first field of a frame with the number 0,
    such as an IDR frame, leave two fields that look like a frame whose first field marks every earlier
    picture as unused. FFmpeg sees two frames there and leaves both out. Without reading the mark, refusing
    such pairs would refuse whole streams that use it. ADR 0610 reads it and refuses the others.

### Confirmation

`crates/seizurecheck-decode/src/h264.rs` tests which fields complete a frame, in a packet for each
picture and in one packet. `crates/seizurecheck-decode/tests/decode/h264_field_pictures.rs` decodes a
stream of field and frame pictures, bare, in a transport stream and in MP4, to the levels it was written
with, and refuses copies that lost a first or a second field, of a frame others depend on or not, and
the last field.

## Pros and Cons of the Options

### Refuse every stream with such a field

The decoding ends at the first field without its other field, with the reason.

* Good, because no frame is missing from a verdict.
* Bad, because a legal stream with a non-paired field is refused, and the reason calls a field missing
  that the stream may never have had.

### Tell a lost field from one the stream was coded without

seizurecheck would refuse the first and give a verdict on the second.

* Bad, because nothing in the stream tells them apart. A picture timing message states that a picture
  is a top or a bottom field, not whether it has a partner.
* Bad, because FFmpeg leaves the frame out of both, so the second kind would need another decoder.

### Analyse the rest and count the frames left out

The report would name how many frames were left out, as
[ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md) does for HEVC.

* Good, because a file with a single lost field keeps a verdict.
* Bad, because ADR 0317 refuses damage that seizurecheck detects. The pictures after a lost reference
  field can predict from it, so they may differ from the ones that were coded.

## More Information

FFmpeg 9.0.3 starts to show single fields once two of them in a row had no other field
(`missing_fields` in `libavcodec/h264_slice.c`). ADR 0317 is
[A damaged file, or one no tool writes, is refused with its reason](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md).

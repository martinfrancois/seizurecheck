---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Every coded video sequence carries the alternative transfer message, and an unspecified one counts

Narrowed by [ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md): the decoder can
have frame threads again. With them it refuses an H.264 stream that carries such a message, and the
command reads the file again on one thread, where the rule below holds.

## Context and Problem Statement

[ADR 0197](0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md)
reads an H.264 stream with an alternative transfer characteristics message only where every
packet with a picture carries the message, because FFmpeg's frame threads of H.264 each kept the
message of the last packet they decoded. x264 writes the message with key frames alone
(`alternative-transfer=arib-std-b67`), so such a stream got no verdict
([issue 185](https://github.com/martinfrancois/seizurecheck/issues/185)). Since
[ADR 0200](0200-the-decoder-runs-on-one-thread.md) the decoder runs on one thread.

On one thread FFmpeg's H.264 decoder sets the transfer function at the first slice of every
picture. It takes the one of the sequence parameter set, then the one of the last message it read
where that message names a transfer function FFmpeg knows other than unspecified (`h264_init_ps`
in `libavcodec/h264_slice.c`). It never clears the message (`ff_h264_sei_uninit` leaves it alone).
So every frame after a message gets that message's transfer function, as with HEVC.

A message of an unspecified or unknown transfer function is kept as the last message too, and
the frames after it do not get what it says. In H.264 they get, at every picture, the transfer
function of the set where the set states one, and the one before where it does not. In HEVC
they get the set's, or unspecified where the set states none, wherever a set comes into use, as
at the first picture (`hevc_frame_start` in `libavcodec/hevc/hevcdec.c`), and the one before
elsewhere. Either way a frame can get another transfer function than its
own message names. ADR 0197 took such a message as passed over.

Which pictures must come with the message, and what does a message of an unspecified or unknown
transfer function count as?

## Decision Drivers

* A frame must not get the transfer function of a message that belongs to another part of the
  stream, or of the set where a message names another.
* An HLG broadcast as x264 writes it should get a verdict.
* The same file gets the same outcome on every computer.

## Considered Options

* Every coded video sequence, and every message counts
* Every coded video sequence, and a message of an unspecified transfer function is passed over
* Every coded video sequence, and such a message counts in H.264 alone
* Every packet in H.264, as before

## Decision Outcome

Chosen option: "Every coded video sequence, and every message counts", because on one thread
FFmpeg gives a frame the transfer function of the last message before it, so a message before
every IDR picture reaches every frame of its sequence and no frame of another, and because a
message of an unspecified transfer function can give frames the set's transfer function in both
codecs. H.264 and HEVC follow one rule in `crates/seizurecheck-decode/src/alternative_transfer.rs`:
every picture that starts a coded video sequence, and every picture before the first message,
needs a message before it, and all messages name one transfer function, unspecified and unknown
ones included. In H.264 an IDR picture starts a coded video sequence.

The reader holds a picture against the rule once, at its first slice, the one whose
`first_mb_in_slice` is 0. Held at every slice, the second slice of an IDR picture would count as
a picture without a message.

### Analysis versions

No version moves, as in ADR 0197. The analysis is the same, and no verdict it gives changes. Most
streams get the verdict they got before. An x264 HLG stream gets a verdict where it got none. Two
kinds of stream get none where they got one: an HEVC stream with a message of an unspecified
transfer function after one of HLG, and an H.264 or HEVC stream whose messages are all
unspecified or unknown and come with some coded video sequences only. Every fixture but the new
ones, and the real footage, ends as before.

### Consequences

* Good, because an H.264 HLG stream with the message on its key frames, as x264 writes it, is
  read as HLG.
* Good, because H.264 and HEVC share one rule and one error message.
* Good, because an HEVC stream whose message of HLG is followed by one of an unspecified transfer
  function, which FFmpeg reads with the transfer function of the set or of the message before,
  gets no verdict instead of a verdict on a transfer function its message does not name.
* Neutral, because a stream with the message on every packet still meets the rule.
* Bad, because a stream whose messages all leave the transfer function unspecified or name one
  FFmpeg does not know, but come with some coded video sequences only, gets no verdict, although
  FFmpeg gives all its frames the set's transfer function and read it so before.
* Bad, because the rule rests on one decoder thread. If frame threads come back, H.264 needs the
  rule of every packet again, since its frame threads do not hand the message on
  (`ff_h264_update_thread_context`).

### Confirmation

`hlg_streams_with_the_message_in_every_sequence_are_read_as_hlg` in
`crates/seizurecheck-decode/tests/decode/alternative_transfer.rs` reads
`h264-hlg-message-in-key-frames.mkv` (x264, a key frame every third of nine frames),
`h264-hlg-message-in-key-frames-of-two-slices.mkv` (the same with two slices to a picture) and
`h264-transfer-message-twice.h264` as HLG and requires HLG on every frame.
`streams_with_the_message_in_some_parts_are_not_read` refuses the H.264 joins of a stream with
the message and one without, in both orders, of HLG and PQ, and of HLG and a copy whose message
says unspecified, and `unproven-unspecified-transfer-message-after-hlg.hevc`, the HEVC join of
HLG and unspecified.
`a_picture_of_several_slices_needs_the_message_once_and_only_at_an_idr_picture` in
`crates/seizurecheck-decode/src/h264.rs` holds the rule on built slices. `every_run.rs` decodes these
fixtures five times each, as every fixture, and requires the same outcome.

## Pros and Cons of the Options

### Every coded video sequence, and every message counts

An IDR picture in H.264, a picture that starts a coded video sequence in HEVC, and every picture
before the first message need a message before them, and a message of an unspecified or unknown
transfer function is a transfer function of its own.

* Good, because it matches what FFmpeg does on one thread, in both codecs.
* Good, because it reads the streams x264 writes.
* Bad, because a stream whose messages are all unspecified or unknown, but come with some coded
  video sequences only, loses its verdict.
* Bad, because it holds only while the decoder runs on one thread.

### Every coded video sequence, and a message of an unspecified transfer function is passed over

The rule of the first option, with such a message left out, as ADR 0197 read HEVC.

* Good, because no stream that got a verdict before loses it.
* Bad, because FFmpeg can give the frames after such a message the transfer function of the set,
  so frames of a stream with a message of HLG can be read with another transfer function than the
  message's.

### Every coded video sequence, and such a message counts in H.264 alone

The rule of the first option, with such a message counted in H.264, where FFmpeg takes the set's
transfer function at every picture, and passed over in HEVC.

* Good, because HEVC streams keep their verdicts.
* Bad, because HEVC takes the set's transfer function wherever a set comes into use, as at the
  first picture, so passing such a message over does not match FFmpeg there either.
* Bad, because the two codecs need two rules.

### Every packet in H.264, as before

Every packet with a picture needs a message before it.

* Good, because it holds with frame threads too.
* Bad, because H.264 HLG streams with the message on key frames alone get no verdict, although
  on one thread every frame gets the message's transfer function.

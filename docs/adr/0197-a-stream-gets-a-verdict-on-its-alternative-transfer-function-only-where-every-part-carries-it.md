---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A stream gets a verdict on its alternative transfer function only where every part carries it

Narrowed by [ADR 0201](0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md):
since the decoder runs on one thread, a part of an H.264 stream is a coded video sequence, as for
HEVC, not a packet, and a message of an unspecified or unknown transfer function counts as a
transfer function of its own.

Narrowed by [ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md): the decoder can
have frame threads again. With them it refuses an H.264 stream that carries such a message, and the
command reads the file again on one thread.

## Context and Problem Statement

An H.264 or HEVC stream can carry an alternative transfer characteristics message, an SEI
message of payload type 147 that names a transfer function in place of the one its sequence
parameter sets state. HLG broadcasts carry one that names HLG, with sets that state the BT.2020
transfer function, so that a display without HLG still shows a picture. FFmpeg gives the frames
the transfer function of the message, and seizurecheck took it from the frames. But FFmpeg keeps a
message in force until the decoder is closed, for frames whose own part of the stream has none
(`h264_init_ps` in `libavcodec/h264_slice.c`, `export_stream_params_from_sei` in
`libavcodec/hevc/hevcdec.c`), so a frame can get the transfer function of another part
([issue 170](https://github.com/martinfrancois/seizurecheck/issues/170)). Should seizurecheck refuse
streams with the message, or read them, and which?

## Decision Drivers

* No verdict on frames read with a transfer function they do not have, as in
  [ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md).
* An ordinary HLG broadcast is read with the transfer function an HLG display applies.
* The same file gets the same outcome on every computer.

## Considered Options

* Read the messages, and refuse a stream where they do not come with every part FFmpeg reads on
  its own
* Refuse every stream with the message
* Decode an H.264 stream with the message on one frame thread
* Keep the reading as it is

## Decision Outcome

Chosen option: "Read the messages, and refuse a stream where they do not come with every part
FFmpeg reads on its own", because it keeps the ordinary HLG broadcast read as HLG, which a
refusal would cost, and refuses the streams where FFmpeg gives a frame the message of another
part, or gives frames other transfer functions by the thread that decodes them. It costs the
H.264 stream as x264 writes it, with the message on key frames alone: such a stream gets no
verdict ([issue 185](https://github.com/martinfrancois/seizurecheck/issues/185)).

The decoder reads the messages of the SEI units of the stream that FFmpeg reads, and those of an
HEVC decoder configuration. It passes over a message that names the unspecified transfer
function or one FFmpeg has no name for, as FFmpeg does. What counts as a part follows how FFmpeg's
frame threads hand the message on:

* HEVC: FFmpeg's decoder hands the message from one frame thread to the next in decoding order
  (`hevc_update_thread_context`), so every frame gets the last message before it. A part is a
  coded video sequence: it starts with an IDR or BLA picture, or with a clean random access
  picture that comes first or after the end of a sequence. Every such picture must come after a
  message, or the last decoder configuration before it must have one: FFmpeg keeps the message
  of an earlier configuration in force after a new one without it, so a sequence after that new
  one would take a message of another part. x265 writes the message before each picture that can
  start a sequence.
* H.264: FFmpeg's decoder does not hand the message on (`ff_h264_update_thread_context` copies
  other SEI state and leaves it out), so each frame thread keeps the message of the last packet
  it decoded itself. A part is a packet: every packet with a picture must have the message
  before it. x264 writes the message with key frames alone, and such a stream of nine frames with
  a key frame every third gave the frames HLG with one thread and BT.2020 for some frames with
  four or sixteen. seizurecheck runs one thread per processor, so it refused the stream on one
  computer at the first frame whose tags changed and gave a verdict on another.

A stream whose messages name two transfer functions, whose pictures come before the first
message, or with a part without the message after another with it, ends with the error that it
does not read the video (`DecodeError::NotRead`), before FFmpeg decodes the packet. A stream
without the message is read as before.

### Analysis versions

No version moves, as in
[ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md).
The change alters no verdict that it lets stand: the fixtures, the reference set and the real
footage have no stream with the message, and a stream with the message in every part is read as
before.

### Consequences

* Good, because an HLG broadcast that carries the message with every sequence, or an H.264 one
  with every packet, is read as HLG, as before.
* Good, because a stream whose frames FFmpeg gives a message of another part, or other
  transfer functions on other computers, gets no verdict.
* Bad, because an H.264 stream with the message on key frames alone, as x264 writes it, gets no
  verdict, also on a computer with one processor where FFmpeg gave every frame HLG.
* Bad, because a display without HLG shows such a stream with the BT.2020 transfer function,
  and the verdict is on the HLG picture. The page of what a pass does not cover names this.
* Neutral, because a join of two HLG streams that both carry the message is read, where a join
  of HLG and BT.2020 streams with the same sets gave every frame HLG before and is refused now.

### Confirmation

`crates/seizurecheck-decode/tests/decode/alternative_transfer.rs` reads the HLG fixtures of
`generate.sh` with the message in every sequence (HEVC) or every packet (H.264), and a join of
two such HEVC streams, as HLG. It refuses an HEVC join of a stream with the message and one
without, in both orders, a join of streams whose messages name HLG and PQ, and an H.264 stream
with the message on key frames alone. The unit tests in
`crates/seizurecheck-decode/src/alternative_transfer.rs` read the messages and the parts.

## Pros and Cons of the Options

### Read the messages, and refuse a stream where they do not come with every part FFmpeg reads on its own

The decoder reads each message and refuses the stream when a part lacks it or another message
names another transfer function.

* Good, because it is the rule of ADR 0192, for the message.
* Good, because the outcome no longer depends on the number of processors.
* Bad, because H.264 streams with the message on key frames alone get no verdict.

### Refuse every stream with the message

The decoder would refuse every H.264 and HEVC stream with an alternative transfer
characteristics message.

* Good, because it needs no rule of parts.
* Bad, because it refuses every HLG broadcast that carries the message: the fixture
  `hevc-hlg-message-every-sequence.mp4`, which x265 writes as such a broadcast, is read as HLG
  today and would get no verdict.

### Decode an H.264 stream with the message on one frame thread

seizurecheck would open the decoder of an H.264 stream with the message on one thread and hold it
to the rule of HEVC, a message before every IDR picture. On one thread FFmpeg gives every frame
after a message its transfer function, so a stream with the message on key frames alone would
get HLG frames on every computer.

* Good, because x264's HLG output would get a verdict.
* Bad, because seizurecheck opens the decoder with one thread per processor
  ([ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md)) before it reads a packet, so
  it would have to read ahead or open the decoder again, and such streams would decode slower.
  Issue 185 holds it.

### Keep the reading as it is

The decoder would go on taking the transfer function FFmpeg gives each frame.

* Good, because nothing changes.
* Bad, because a stream whose second part has no message gets a verdict on HLG for frames whose
  sets state BT.2020.
* Bad, because an H.264 stream with the message on key frames alone gets a verdict on one
  computer and none on another.

## More Information

FFmpeg 9.0.2, with the fixtures made by FFmpeg 8.1.3 in `generate.sh`. On `main` before this
change, `unproven-no-transfer-message-after-one.hevc` decoded to six frames tagged HLG,
`unproven-transfer-message-after-none.hevc` and `unproven-other-transfer-message.hevc` ended
at the first frame of the second part, whose tags changed, and
`unproven-h264-hlg-message-in-key-frames.mkv` ended at the second frame, tagged BT.2020 after
an HLG frame. The three files read as HLG gave the same frames.

FFmpeg's own sample `hevc/atc-sei-reset.hevc` has a sequence with the message and sets that
state BT.2020, then one without either. FFmpeg 8.1.3 gives all eight frames HLG. seizurecheck
refuses it already by ADR 0192, as its sets describe the colours in two ways.

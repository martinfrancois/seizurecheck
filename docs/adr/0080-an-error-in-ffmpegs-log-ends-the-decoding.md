---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An error in FFmpeg's log ends the decoding

Narrowed by [ADR 0191](0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md):
a message of one of FFmpeg's own decoders for an audio, a subtitle or an attached stream no
longer ends the decoding, and by
[ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md):
neither do the messages of FFmpeg's own video decoders while a file opens, when its MPEG video
starts inside a sequence and seizurecheck leaves out the packets they are about. Narrowed by
[ADR 0202](0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md): AV1 is
decoded in strict mode, and damage in the coded data of most other codecs leaves no sign.
Narrowed by [ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md): when the H.264 or HEVC video of a
file starts inside a longer stream, the messages of FFmpeg's own video decoders and parser while
the file opens that a packet names a picture parameter set they do not hold, or gave no picture,
do not end the decoding either, and neither do three messages about reference pictures from before
the first random access picture of such an H.264 stream.

## Context and Problem Statement

A damaged file must never get a verdict: a decoder that hides the damage shows grey or repeated
blocks where the flash was, and the analysis would pass a video nobody checked
([ADR 0027](0027-command-defaults-exit-codes-and-report.md) gives such a file exit code 2). FFmpeg
is built to keep playing. With the fixtures of this crate, a slice of FFV1 with a wrong checksum
and a GIF frame with broken compressed data both come back as ordinary frames from calls that
report success, with no flag set. The only trace is a line in FFmpeg's log. How does the decoder
find damage?

## Decision Drivers

* Damage must end the decoding with an error that names the place.
* The check must cover the demuxer and every decoder, also ones no fixture exercises.
* Several files can be open in one process, in tests and later in the command.

## Considered Options

* Treat every log message at error level as damage, next to the return codes and flags
* Return codes and frame flags only
* FFmpeg's `explode` option
* Decode every file twice and compare

## Decision Outcome

Chosen option: "Treat every log message at error level as damage, next to the return codes and
flags", because FFmpeg defines that level as something that went wrong and cannot be recovered
without loss, and it is the one signal every part of FFmpeg gives.

Damage is any of these:

* a call into FFmpeg that returns an error;
* a packet the demuxer marks as corrupt, a frame the decoder marks as corrupt, or a frame with
  decode error flags;
* an index entry that places a frame beyond the end of the file;
* a log message at error level or worse;
* a packet without data in a stream of any codec but Theora;
* a frame number that an H.264 stream skips. FFmpeg gives no sign of that, so the decoder
  reads the numbers itself:
  [ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md).

The decoders run with the error detection options `crccheck`, `bitstream` and `buffer`, so that
they check what their format lets them check.

A packet without data has a meaning only in Theora, which stores a frame that repeats the one
before this way. FFmpeg's Theora decoder takes no such packet, and the ffmpeg program leaves it
out, so the decoder does the same and counts the packets in `Notes::packets_without_data`. The
frame before stays on screen until the time of the next frame. Repeats after the last frame of
a file add no time to it: `VideoFile::end` is the end of the last decoded frame. In any other
codec nothing gives an empty packet a meaning, and FFmpeg would take it for the end of the
stream, so it is damage.

Some damage leaves none of these signs, and the decoder reads such a file as it is:

* A stream without an index and without a stated length that ends at a frame boundary: a bare
  H.264, HEVC, AV1 or MPEG video stream, or an MPEG transport or program stream. What is left is
  a shorter stream that is well formed. The fixtures show two containers that give such a cut
  away: MP4, whose index still lists the frames that are gone, and Matroska when it states the
  size of its segment. No test covers the other containers on the list, so the decoder promises
  nothing for them.
* A whole frame that is missing from a stream that is otherwise well formed, in a codec whose
  decoder does not notice it. A trial with FFmpeg 9.0.2 on 40 frames that each depend on the
  one before, written without the 21st, gave an error from FFmpeg for HEVC and AV1 and none
  for H.264, MPEG-2, MPEG-4 part 2, Theora, VP8 and VP9. H.264 has a rule of its own since,
  the one of ADR 0085, and only H.264 has fixtures. MPEG-2 numbers the pictures of a group
  (`temporal_reference`), and FFmpeg's decoder does not check the number.
* A frame missing from an H.264 stream in one of the cases in which the rule for frame numbers
  reports nothing.
  [ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md) lists
  them.

FFmpeg has one log callback per process. The callback finds the file a message belongs to in two
ways: a decoder context carries a pointer to the file's message list, which FFmpeg copies to its
worker threads, and any other message goes to the file the calling thread is working on. A message
that neither way places is counted, and every open file treats a new one as its own damage.

### Consequences

* Good, because the damaged fixtures of every kind are refused: cut-off files, a lost transport
  packet, wrong lengths, broken compressed data in FFV1, H.264, APNG, GIF and WebP.
* Good, because a decoder nobody tested here is covered as long as it logs.
* Bad, because a file that players show with a small glitch is refused as a whole. That is
  intended: failing to analyse is never a pass.
* Bad, because a message at error level that is not about damage would refuse an undamaged
  file. None was seen on the fixtures that must decode.
* Bad, because the damage named above that leaves no sign gets a verdict. A report cannot say
  that a file is complete, only that nothing showed damage.
  [Issue 12](https://github.com/martinfrancois/seizurecheck/issues/12) is about noticing a missing
  frame in more cases and [issue 13](https://github.com/martinfrancois/seizurecheck/issues/13)
  about a stream that ends early.
* Bad, because with frame threads the number of frames handed out before the error, and the byte
  offset in the error, depend on how far the reader was ahead. The offset is the one of the last
  packet read, so the damage is in that packet or in one read shortly before it.
* Bad, because an error message that cannot be placed fails every file open in the process.
  Refusing an undamaged file is the smaller harm.

### Confirmation

`crates/seizurecheck-decode/tests/decode/refusals.rs`:
`a_file_cut_off_at_or_inside_a_frame_is_damaged`, `damaged_container_structure_is_reported` and
`damaged_frame_data_is_reported_also_when_ffmpeg_only_logs_it`. The last one holds the two
fixtures that only the log gives away.
`a_bare_stream_cut_at_a_frame_boundary_reads_as_a_shorter_video` pins a cut the decoder cannot
notice. `a_packet_without_data_is_damage_outside_theora` holds the packet without data, and
`packets_without_data_are_left_out_and_counted` in `tests/decode/facts.rs` the ones of Theora.

## Pros and Cons of the Options

### Treat every log message at error level as damage, next to the return codes and flags

A log callback collects error messages per file, and the decoder checks them after every call.

* Good, because the error can quote FFmpeg's own words, such as "slice CRC mismatch".
* Bad, because it needs a process-wide callback and unsafe code to route the messages.

### Return codes and frame flags only

The decoder would trust what the calls return and what the frames carry.

* Good, because it needs no callback.
* Bad, because the FFV1 and GIF fixtures pass through it as undamaged frames.

### FFmpeg's `explode` option

The error detection option `explode` makes a decoder return an error where it would otherwise
conceal.

* Good, because it is FFmpeg's own switch for strictness.
* Bad, because only some decoders and some findings honour it, and the demuxers do not. The log
  covers those cases and the rest, so the option is left out.

### Decode every file twice and compare

Two decoders with different settings would have to agree.

* Good, because it would also catch a decoder that hides damage without logging.
* Bad, because it doubles the decoding time, and two runs of the same decoder hide the same
  damage in the same way.

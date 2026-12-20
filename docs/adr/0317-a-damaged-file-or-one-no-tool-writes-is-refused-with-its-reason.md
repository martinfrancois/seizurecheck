---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: []
informed: [coding agents working on seizurecheck]
---

# A damaged file, or one no tool writes, is refused with its reason

Narrowed by [ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md): an H.264 or HEVC recording
that starts inside a longer stream is analysed from its first random access picture, as ADR 0198
reads an MPEG recording that starts inside a sequence.

## Context and Problem Statement

seizurecheck refuses a file when FFmpeg logs an error while it decodes it
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)), and it adds checks of its own
where FFmpeg reads damage without a word, such as a cut at a frame boundary
([ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)) or
a gap in the frame numbers of H.264
([ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md)). Work on
both kinds kept growing in two ways that did not converge.

First, readings that give a verdict on what is left of a damaged file. Three issues asked for a
verdict on the whole frames before a cut inside a packet:
[issue 190 on AVI, MXF, Matroska, NUT and fragmented MP4](https://github.com/martinfrancois/seizurecheck/issues/190),
[issue 239 on Matroska and fragmented MP4](https://github.com/martinfrancois/seizurecheck/issues/239)
and [issue 175 on an MPEG picture cut in its last slice or its headers](https://github.com/martinfrancois/seizurecheck/issues/175).
The attempt for Matroska and fragmented MP4 went through six review rounds, each of which found a
new way for damage in the middle of the file to pass as a cut.
[Pull request 327, the attempt for AVI and MXF](https://github.com/martinfrancois/seizurecheck/pull/327),
went through six rounds too. Rounds 3, 4 and 5 each found a damaged length that hid a picture
behind the note of a cut, and the last round's finding took two fields raised so that they agree.

Second, checks that follow bytes written to look clean. The frame-number check of H.264 reads the
parameter sets with a reader of its own next to FFmpeg's. A differential test decoded 35,833
streams with damaged or unusual parameter sets and found 5,691 that the reader on `main` reads
otherwise than FFmpeg
([issue 343](https://github.com/martinfrancois/seizurecheck/issues/343)). Issues 27, 330, 334, 336,
337 and 339 each name one such case, and each needs a stream that breaks a rule of H.264 or uses
a feature FFmpeg does not decode. Issue 352 needs a file replaced at its path while seizurecheck
opens it.

Which files must seizurecheck handle, what does it do with a damaged file or one that no tool writes,
and what does it say when it refuses one?

## Decision Drivers

* A verdict on pictures a player does not show, or one that misses pictures that were lost, is the
  error to avoid.
* A file that a real tool wrote and finished without trouble must get a verdict. Refusing one is a
  defect.
* Real faults damage files: a recorder stopped by a crash or a full disk, a copy that stopped
  early, a lost packet, bytes zeroed or flipped on a disk or in a transfer.
* martinfrancois's rule, in his words: "any video file that would be refused as unplayable by video
  players or platforms, or would have playback issues when played by video players, should be
  refused by seizurecheck with a reason explaining what is wrong (this doesn't have to be fancy, but
  it also shouldn't frustrate the user by just rejecting with a generic error message that doesn't
  allow them to understand what is wrong), and any attempts within reason (and where possible
  without huge engineering efforts) that we can detect to trick seizurecheck should be refused too,
  again with explanation. If a file has something in it that no tool reasonably produced and is
  only possible through crafting it this way, where there's no good reason for doing so, it
  should be refused." Earlier the same day: "we don't need to buy tons of logic to work around
  those kinds of things".
* Code that reads damaged containers, or a second reader that follows FFmpeg into damaged
  headers, has to be reviewed against every kind of damage, and those reviews did not converge.

## Considered Options

* Refuse detected damage and the contradictions a simple check finds, with their reason, and
  document the rest
* Give a verdict on what is left of a damaged or cut file, container by container
* Follow every crafted byte pattern with a reading of its own

## Decision Outcome

Chosen option: "Refuse detected damage and the contradictions a simple check finds, with their
reason, and document the rest", because it is martinfrancois's decision, no new reading can
give a verdict on a damaged file, and it bounds the work by what real tools and real faults
produce and by checks that stay simple.

### What seizurecheck analyses

Files as real tools write them. A finished file from a common tool must get a verdict, and a
refusal of one is a defect to fix, such as the refusal of a complete NUT file written without its
index
([ADR 0234](0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md)).

### What seizurecheck refuses, with a reason

* A file that players or platforms would refuse as unplayable, or that would play with problems.
  This covers every message of FFmpeg that ADR 0080 and the records that narrow it count as
  damage, and the damage real faults cause, such as a cut or truncated file, lost frames
  or packets, and zeroed or flipped bytes, where seizurecheck can detect it. Work that detects more of
  it stays wanted:
  [issue 12, a missing frame the decoder does not report](https://github.com/martinfrancois/seizurecheck/issues/12),
  [issue 193, damage the decoder gives no sign of](https://github.com/martinfrancois/seizurecheck/issues/193)
  and [issue 328, container damage FFmpeg reads past](https://github.com/martinfrancois/seizurecheck/issues/328)
  stay open.
* Structure that no tool reasonably writes and that only crafting gives, such as lengths, counts
  or times that contradict each other or the file, and attempts to trick seizurecheck that it can
  detect within reason. A contradiction is refused where the check is simple: a few lines and no
  new parser. Crafting that only a new parser or deep logic of a format could detect is a known
  limitation, named on [What a pass does not cover](../what-a-pass-does-not-cover.md). One such
  limit is a file built so that its container hides pictures from FFmpeg while its lengths, names
  and counts still agree, such as an AVI file in which the chunk of one picture is renamed `JUNK`.
  Three general checks were measured against it and none was adopted, because each refuses
  valid files that `main` analyses; More Information has the numbers.

Every refusal gives enough for someone to investigate and fix the file: the message of FFmpeg or
of seizurecheck's check, and where in the file it happened. That is enough; the message need not
explain the format to the user, and a better message is worth minutes of work, never hours. A
refusal that gives neither what went wrong nor where is a defect:
[issue 370, a usable reason for every refusal](https://github.com/martinfrancois/seizurecheck/issues/370)
and [issue 368, the reason for a cut AVI, MXF or NUT file](https://github.com/martinfrancois/seizurecheck/issues/368).

### What seizurecheck does not build

* No reading that gives a verdict on what is left of a damaged or cut file. Issues 190, 239 and
  175 are closed as not planned, and pull request 327 is closed without merging.
* No reading per crafted pattern, such as a second reader of H.264 parameter sets that follows
  FFmpeg into every damaged set. Issues on damaged H.264 parameter sets that hide or invent a
  gap,
  [issue 343, frame numbers from FFmpeg](https://github.com/martinfrancois/seizurecheck/issues/343),
  [issue 27, five rare cases](https://github.com/martinfrancois/seizurecheck/issues/27),
  [issue 330, a start code inside a unit](https://github.com/martinfrancois/seizurecheck/issues/330),
  [issue 334, bytes after a picture parameter set](https://github.com/martinfrancois/seizurecheck/issues/334),
  [issue 336, the last 3 bytes of a packet](https://github.com/martinfrancois/seizurecheck/issues/336),
  [issue 337, 00 00 02 after an escape](https://github.com/martinfrancois/seizurecheck/issues/337) and
  [issue 339, data partitions](https://github.com/martinfrancois/seizurecheck/issues/339), and
  [issue 352, a file replaced while it is read](https://github.com/martinfrancois/seizurecheck/issues/352),
  are closed as not planned.

### Reviews

A reviewer of a decoder or input change judges it against files that real tools write and the
damage real faults cause. A finding about bytes no real tool writes is answered in one of two
ways: where a refusal of the contradiction is simple, the author adds it with a test and a message
that says what is wrong and where; where it needs a new parser or deep logic of a format, the
author declines it in one line as a known limitation, and it does not reopen the review.

### What stays on `main`

The readings on `main` that give a verdict on a file that may be cut stay as they are until a
separate decision, and a fault in one of them is fixed as before. Among them:

* A file whose video has an unstated length gets a verdict on the frames it holds and the note on
  an unstated length
  ([ADR 0217](0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md)): an
  H.264, HEVC, AV1, MPEG-1, MPEG-2 or MPEG-4 Part 2 elementary stream, an MPEG transport or
  program stream, an AVI, IVF, FLV or ASF file written to a pipe
  ([ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)),
  also an ASF file written to a pipe and cut inside a frame, of which FFmpeg hands on the whole
  frames
  ([ADR 0230](0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md)),
  an MXF file whose header gives no footer location
  ([ADR 0242](0242-mxf-stated-footers-must-fit-the-file.md)), and fragmented MP4 cut between whole
  fragments ([ADR 0236](0236-fragmented-mp4-box-sizes-show-cuts.md)). Where a hole in display
  order near the end meets the conditions of ADR 0217, the note says how many frames it leaves
  out.
* An MPEG-1 or MPEG-2 recording cut out of a longer stream is analysed from its first sequence
  header to its last whole picture. An MPEG-2 last picture that stops before its last row, with no
  sequence end code after its slices, is left out, and the zero bytes of the stream's last packet
  end the stream; the report names what was left out
  ([ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md),
  from [issue 133](https://github.com/martinfrancois/seizurecheck/issues/133)).
* Zero bytes after the last slice of an MPEG picture, before the last packet or before a sequence
  end code, count as stuffing where the pictures shown around them are numbered without a gap
  ([ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)).
* An error that FFmpeg's own decoder for an audio, subtitle or attached stream reports does not
  end the decoding of the video
  ([ADR 0191](0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md)).
* A run with `--from` or `--to` decodes up to the end of the margin after the range and the few
  frames the decoder reads ahead, so damage later in the file does not end it
  ([ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md)).
* The frame-number check of H.264 keeps its own reader of the parameter sets (ADR 0085).

The rows of [What a pass does not cover](../what-a-pass-does-not-cover.md) list the rest, such as
the files of ADR 0222 that a cut leaves looking whole.

### Consequences

* Good, because no new reading gives a verdict on a damaged file, and no new code has to be proven
  against every pattern of bytes a reviewer can build.
* Good, because a refusal that gives what went wrong and where lets the user find what to fix.
* Good, because reviews of decoder changes end at the faults of real files and at simple checks.
* Bad, because a recording stopped by a crash inside a packet, where no reading listed under
  "What stays on `main`" covers it, gets no verdict until someone repairs or rewrites it, also
  where its whole frames could have been analysed.
* Bad, because a file crafted with effort to hide pictures can get a pass on the pictures it
  shows. The limits page says so.
* Neutral, because the readings listed under "What stays on `main`" give verdicts on files that
  may be cut, and stay until martinfrancois decides about them.

### Confirmation

A pull request that adds a reading that gives a verdict on a file that FFmpeg or seizurecheck finds
damaged or cut, or a reading aimed at one crafted byte pattern, needs a new record that supersedes
or narrows this one. The refusals are pinned by the decoder tests, for example
`damaged-truncated.mkv` in `crates/seizurecheck-decode/tests/decode/refusals.rs`, and the limits page
has the row for crafted files.

## Pros and Cons of the Options

### Refuse detected damage and the contradictions a simple check finds, with their reason, and document the rest

seizurecheck refuses a file whose decoding reports damage, whose container shows a cut, or whose
structure contradicts itself in a way a simple check finds, with a message that says why. The
work goes into detecting the damage real faults cause and into clear messages, and crafting that
only a large effort could detect is named as a limit.

* Good, because no new reading can give a verdict on a damaged file.
* Good, because it needs no reading of each container's damaged structure and no second reader
  that agrees with FFmpeg on damaged headers.
* Bad, because a user with a recording cut inside a packet has to repair or rewrite it first,
  where no existing reading covers it.
* Bad, because a file crafted with effort can pass where no simple check refuses it.

### Give a verdict on what is left of a damaged or cut file, container by container

seizurecheck reads the container itself up to the element the file ends inside, leaves that element
out, and analyses the frames before it, with a note that the file was cut, as pull request 327 did
for AVI and MXF.

* Good, because a recording stopped by a crash gets a verdict on most of its frames.
* Bad, because each container needs its own reading, and the reviews of two attempts kept finding
  damage that passed as a cut.
* Bad, because some damage cannot be told from a cut at all, such as a raised length of the last
  whole element, so such a verdict covers one picture fewer than the file holds.

### Follow every crafted byte pattern with a reading of its own

Each pattern a reviewer builds gets a check of its own, however large: a second reader that
follows FFmpeg into every damaged parameter set, or a check of every length against every chunk
it could hide.

* Good, because each pattern found is refused.
* Bad, because the patterns do not end: the differential test of issue 343 found thousands of
  streams that two readers read differently, and each fix opened new ones.
* Bad, because each such reading is code to keep in step with FFmpeg, and a mistake in it can
  refuse a finished file from a real tool.

## More Information

The attacks on the AVI and MXF attempt, its 168 honest cuts and its six review rounds are
described in [pull request 327](https://github.com/martinfrancois/seizurecheck/pull/327), and its
code stays on the branch `fix/cut-inside-a-packet-avi-mxf`. The Matroska and fragmented MP4
attempt and its six rounds are described in
[issue 239](https://github.com/martinfrancois/seizurecheck/issues/239), and its code stays on the
branch `wip/cut-inside-a-packet-matroska-mp4`. The differential test of the H.264 reader is
described in [issue 343](https://github.com/martinfrancois/seizurecheck/issues/343).

The three general checks against hidden pictures were measured on 1 December 2026 on `main` at
c42af22c, with the FFmpeg 9.0.2 build (`v9.0.2-3`) that `crates/seizurecheck-decode/ffmpeg-pin.toml`
pins there, through seizurecheck's own decoder. The set was 419 files that `main` analyses: 286
decoder fixtures without the `damaged-` and `unnoticed-` ones, 10 MPEG samples and 4 H.264
conformance streams of FFmpeg's test suite, 84 AVI and MXF files of that suite, the 29 clips of
the real footage, and 6 plain encodes of FFmpeg 8.1.3.

* Refusing on any warning in FFmpeg's log refused 23 of them, most for "Estimating duration from
  bitrate" on MPEG-1 and MPEG-2 elementary streams. Warnings of the decoders alone refused none.
* Refusing where a run of bytes that no packet covers is longer than a threshold refused 154 of
  them over 64 bytes, 97 over 512, 15 over 4,096 and 1, a real clip, over 32,768.
* Comparing what the container states with what the decoder gives refused 24 where the frame
  count differs, 43 where the duration times the frame rate differs by more than 1.5 frames, and
  27, 7 of them real clips, where a step between frame times is more than 1.5 times the median.

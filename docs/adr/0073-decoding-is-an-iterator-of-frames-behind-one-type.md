---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Decoding is an iterator of frames behind one type

Narrowed by [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md):
the command also has unsafe code, in `crates/seizurecheck-cli/src/memory.rs`, for its calls to the
allocator of the C library.

## Context and Problem Statement

[ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md) asks for FFmpeg behind a small
interface, so that the binding can be replaced and so that its unsafe code stays in one place. The
analysis core takes frames one at a time, needs the frame format before the first frame, and
refuses a frame whose format differs or whose timestamp does not rise. The command and the report
also need what the file says about itself. Which interface does `seizurecheck-decode` offer?

## Decision Drivers

* The command must be able to build the analyser before it pushes the first frame.
* An error in the middle of a file must reach the caller and can never look like the end of the
  video.
* Nothing of FFmpeg's types may show in the interface.
* A video is far larger than memory, so frames are handed over one at a time.

## Considered Options

* One type that opens a file and is an iterator of frames
* The decoder pushes frames into a callback
* A decoder thread that sends frames through a channel
* Re-export the types of `ffmpeg-next`

## Decision Outcome

Chosen option: "One type that opens a file and is an iterator of frames", because the caller
keeps control of the loop, an error is an item it cannot skip by accident, and the interface has
no type of FFmpeg in it.

* `VideoFile::open(path)` and `VideoFile::open_with(path, &Options)` open a file. `Options` holds
  the stream to decode, the backdrop for transparent pixels and the loop tail of animated images.
* Opening decodes the first frame. `info()` then returns the `VideoInfo` with the frame format
  and the time base every yielded frame has, taken from that frame and not from the header.
* `VideoFile` is an `Iterator` of `Result<Frame, DecodeError>` in presentation order. After an
  error or the last frame it closes the file and yields nothing more.
* `notes()` counts what the decoder had to decide: estimated timestamps, transparent frames,
  frames with another field order, and repeated passes of a looping image. `end()` gives the time
  at which the last yielded frame ends, when the file states it.
* `DecodeError` names the file position, as a frame number and the byte offset of the last
  packet read. Every variant means that the file was not analysed, which the command maps to
  exit code 2 ([ADR 0027](0027-command-defaults-exit-codes-and-report.md)).
* All unsafe code is in the module `ffi` and its children. The workspace denies unsafe code,
  and only that module allows it.

### Consequences

* Good, because `for frame in video` with `?` is the whole decoding loop of the command.
* Good, because the frame format is known before the analyser is built.
* Good, because another binding or a second decoder can replace the module `ffi` without a
  change to the callers.
* Bad, because opening a file costs the decoding of one frame, also for a caller that only wants
  the facts.
* Bad, because the field order of the frame format is the one of the first frame. A video that
  mixes interlaced and progressive frames keeps that order, and `notes()` counts the others.
* Neutral, because a file with a single picture yields one frame. Refusing still images is the
  command's job ([ADR 0026](0026-version-1-scope-files-in-verdicts-out.md)).

### Confirmation

`crates/seizurecheck-decode/src/lib.rs` re-exports the whole interface, and no item in it names a type
of `ffmpeg-next`. `grep -rlE "unsafe (fn|extern|\{)" crates/seizurecheck-decode/src` lists only files
under `src/ffi/`. The tests `an_mp4_file_reports_its_container_stream_and_frame_format` and
`every_frame_carries_the_format_of_the_info` in `crates/seizurecheck-decode/tests/decode/facts.rs`
use the interface as the command will.

## Pros and Cons of the Options

### One type that opens a file and is an iterator of frames

The caller opens a `VideoFile`, reads its facts and pulls frames with `next()`.

* Good, because the caller can stop early, for example at the first error of the analysis.
* Good, because it needs no thread and no lifetime that ties a frame to the decoder.
* Bad, because each frame is a new allocation that the caller owns.

### The decoder pushes frames into a callback

`decode(path, |frame| ...)` would call a closure for every frame.

* Good, because the decoder could lend each frame without copying it.
* Bad, because the closure would need the frame format before it is called, so the facts would
  need a second call or a second closure.
* Bad, because stopping early and passing an error out of the closure need extra rules.

### A decoder thread that sends frames through a channel

A thread would decode ahead and the caller would receive frames.

* Good, because decoding and analysis would overlap in time.
* Bad, because FFmpeg's frame threads already decode ahead
  ([ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md)), and a queue of 1080p frames
  costs memory for no measured gain.

### Re-export the types of `ffmpeg-next`

The crate would hand out FFmpeg's frames and its error type.

* Good, because nothing is copied.
* Bad, because every caller would depend on the binding, which
  [ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md) set out to prevent.

---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 787, raw DV files refused with a memory estimate far above what the analysis needs](https://github.com/martinfrancois/seizurecheck/issues/787)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A raw DV file has the frame rate FFmpeg finds on its frames

## Context and Problem Statement

The command refused every raw DV file before the analysis
([issue 787](https://github.com/martinfrancois/seizurecheck/issues/787)). A two-second PAL clip
of 720 by 576 pixels needed "about 99.7 GB" under WCAG 2.3.1 and an NTSC clip of 720 by 480 about
83.1 GB. The same pictures in AVI or MOV got a verdict, and the raw file did too with
`--memory-mb 200000`.

`VideoInfo::frame_rate` came from FFmpeg's `avg_frame_rate` for every reader that is not an
elementary stream. FFmpeg's raw DV reader sets the video time base to 1/60,000 s for both DV
systems (`DV_TIMESCALE_VIDEO` in `libavcodec/dv.h`) and then sets `avg_frame_rate` to the
inverse of that time base (`dv_extract_video_info` in `libavformat/dv.c`, FFmpeg 9.0.2). Every
raw DV file therefore stated 60,000 frames per second. The memory estimate of
[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)
adds 4 bytes per pixel for each frame per second above 60, so 414,720 pixels gained about 99.5 GB.

The same rate reached the parallel analysis reserve, the expected frame count of a time range and
the decoder's clock, which took a frame of 1 tick of 1/60,000 s. Each packet of the reader lasts
one frame of its system, 2,400 ticks at 25 frames per second and 2,002 at 30,000/1,001, and
FFmpeg's `r_frame_rate` for the stream is 25/1 or 30,000/1,001 for DV25, and 50/1 or
60,000/1,001 for DVCPRO HD at 720 lines. What rate does a raw DV file get?

## Decision Drivers

* A raw DV file gets the same estimate as the same pictures in AVI or MOV, since the analysis
  holds the same pictures.
* The rate comes from something FFmpeg reads in the file, not from a number seizurecheck makes up.
* The frames and their times stay the same, so no verdict that a raw DV file got moves.

## Considered Options

* Take FFmpeg's `r_frame_rate` for a raw DV file
* Read the DV system from the first DIF block and take its rate
* Ignore a stated average rate that equals one over the time base, for every reader
* Leave the rate alone and cap the memory estimate at a rate such as 1,000 frames per second

## Decision Outcome

Chosen option: "Take FFmpeg's `r_frame_rate` for a raw DV file", because it is the rate FFmpeg
finds from the frames of the file, it is already the grid of the frame slots for this reader
([ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md)), and it needs one
branch in `stream_facts` in `crates/seizurecheck-decode/src/ffi/mod.rs`.

`stream_facts` takes `r_frame_rate` as both the stated rate and the grid of the frame slots when
FFmpeg's reader is `dv`. Raw DV in AVI and MOV keeps the rate those readers state, which was right
already. The memory estimate, the parallel reserve and the expected frame count of a time range
now count the rate of the DV system, for DV25 25 or 30,000/1,001 frames per second.

### Analysis versions

No version moves. A raw DV file stores a time on every frame and never repeats one, so the clock
uses its frame duration for no frame, and the frames and their times are the same as before. The
decoder digests of `dv25-pal.dv` are unchanged. A raw DV file that got a verdict before, which took
a `--memory-mb` above about 100 GB, keeps it.

### Consequences

* Good, because a raw DV file of 720 by 576 or 720 by 480 pixels gets a verdict on a machine with
  the memory its pictures need, as the same pictures in AVI do.
* Good, because the clock's frame of a raw DV file is one frame of its system, which is what
  [ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md) expects of a
  stated rate.
* Bad, because the rate of one reader depends on a list of reader names in the decoder. A new
  reader with the same habit needs its own line.
* Neutral, because `r_frame_rate` is a guess where a file's frames are not evenly spaced. Raw DV
  stores every frame one frame of its system after the one before.

### Confirmation

`a_raw_dv_file_has_the_frame_rate_of_its_dv_system` in
`crates/seizurecheck-decode/tests/decode/facts.rs` checks 25 for `dv25-pal.dv` and
`dv25-pal.avi` and 30,000/1,001 for `dv25-ntsc.dv`.
`a_raw_dv_file_has_the_memory_estimate_of_the_same_pictures_in_avi` in
`crates/seizurecheck-cli/tests/cli.rs` runs the command with `--memory-mb 600` on both raw DV files
and the AVI file and checks the figures of the memory warning and that the analysis starts.

## Pros and Cons of the Options

### Take FFmpeg's `r_frame_rate` for a raw DV file

The decoder reads `r_frame_rate` for the stream in place of `avg_frame_rate` when FFmpeg's reader
is `dv`.

* Good, because FFmpeg gives it from the frames: 25/1 for both `dv25-pal.dv` and the two-second
  PAL clip of issue 787, and 30,000/1,001 for `dv25-ntsc.dv` and the NTSC clip, with FFmpeg 8.1.2's
  `ffprobe` and FFmpeg 9.0.2 in the decoder.
* Good, because the decoder already takes it as the grid of the frame slots of this reader.
* Bad, because it rests on FFmpeg's reading of the first frames, which a file of one frame also
  gives: both fixtures hold one frame.

### Read the DV system from the first DIF block and take its rate

The decoder would read the header of the first DIF sequence and take 25 for the 625-line system
and 30,000/1,001 for the 525-line one.

* Good, because the rate would come from the file's own bytes.
* Bad, because it is a parser of seizurecheck's own for a fact FFmpeg already gives, against the
  rule of [ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)
  that a new parser needs a reason of its own.

### Ignore a stated average rate that equals one over the time base, for every reader

The decoder would treat an `avg_frame_rate` equal to one over the stream's time base as no
statement, in any container.

* Good, because another reader with the habit would be covered too.
* Bad, because a file whose time base is one frame, such as a stream at 25 frames per second in
  ticks of 1/25 s, states its true rate that way, and the rule would drop it.

### Leave the rate alone and cap the memory estimate at a rate such as 1,000 frames per second

The estimate would count no more than a fixed rate, whatever the file states.

* Good, because no reader could make the estimate run away.
* Bad, because the cap would be a number nobody measured, and a raw DV file would still be
  estimated at 1,000 frames per second, 1.6 GB more than its pictures need at 720 by 576.
* Bad, because the clock and the time range count would keep the wrong rate.

## More Information

The memory check of [ADR 0421](0421-read-the-memory-allowance-before-hashing-the-video.md) reads
the allowance before the hash and leaves the estimate as it was, so it neither caused nor hides
this.

`dv25-ntsc.dv` is new in `crates/seizurecheck-decode/tests/fixtures/generate.sh`. FFmpeg 8.1.2
with the script's options and source picture writes the committed `dv25-pal.dv` byte for byte,
and it wrote `dv25-ntsc.dv` the same way.

Look at this record again if FFmpeg's raw DV reader starts to state the rate of its system as the
average, or if another reader states one over its time base as its rate.

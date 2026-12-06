# Design

## Where the delays come from

`crates/seizurecheck-decode/src/apng.rs` reads the file's chunks when `VideoFile::open_with` opens an
APNG file: it reads the 26 bytes of each `fcTL` chunk and skips every other chunk by its length.
FFmpeg's APNG reader takes the same chunks as frames, one packet per `fcTL` chunk, so the n-th
delay belongs to the n-th frame of a pass.

## The time base

`timing_of` takes each delay as FFmpeg does and reduces it. When every denominator divides
100,000, FFmpeg's times are exact and the clock is made as before. Otherwise the time base is one
over the least common multiple of the denominators, and the clock gets no frame rate, so the grid
of ADR 0077 stays out of it. A multiple that does not fit `i32`, which `Clock::new` takes, keeps
FFmpeg's times and counts the delays FFmpeg rounded.

## The check

`VideoFile::stored_time` replaces FFmpeg's time and duration of frame n of the pass with the exact
ones only when FFmpeg's time and duration are the rounded sum and delay that `timing_of` computed.
Any other frame ends the decoding with `TimestampProblem::DelayNotAsRead`. A loop opens the file
again and counts the pass's frames from 0, and FFmpeg's times start from 0 again too.

# Tasks

## 1. Tests first

- [x] 1.1 Fixtures: MPEG audio whose first packet starts inside a frame, in a transport and a
      program stream, and the transport stream with a video packet overwritten too
- [x] 1.2 Unit tests of which decoder contexts' messages are dropped

## 2. Implementation

- [x] 2.1 Drop the messages of FFmpeg's own audio, subtitle and attachment decoder contexts
- [x] 2.2 Mark every stream but the video after the pick, and a stream added later at its first
      packet
- [x] 2.3 Measure marking the streams before FFmpeg looks at the file, and drop it

## 3. Records

- [x] 3.1 ADR 0191, the note in ADR 0080, `docs/README.md` and the fixtures' README
- [x] 3.2 Frames, times and facts of every fixture, the real footage and 223 files with other
      streams before and after
- [x] 3.3 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.

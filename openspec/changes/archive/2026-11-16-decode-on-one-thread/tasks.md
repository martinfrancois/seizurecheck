# Tasks

## 1. Tests first

- [x] 1.1 Every fixture decoded five times ends the same way, and the damaged FFV1 fixture stops
      at its third frame in each of twenty runs
- [x] 1.2 Fixture: fifty FFV1 frames with the 21st damaged; a range before it gets the same
      verdict in eleven runs of the command
- [x] 1.3 Fixture: two chained Theora streams in one Ogg file; the header among the packets is
      refused as not read

## 2. Implementation

- [x] 2.1 The decoder runs on one thread
- [x] 2.2 The VVC decoder runs with low delay, measured on 1, 4 and 24 processors
- [x] 2.3 A Theora header among the packets of the frames is refused as not read

## 3. Records

- [x] 3.1 ADR 0200, notes in ADRs 0083, 0125 and 0196, `docs/README.md`,
      `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`, `docs/agents/testing.md`,
      the fixtures' README
- [x] 3.2 FFmpeg's test samples, the fixtures and the real footage before and after
- [x] 3.3 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.

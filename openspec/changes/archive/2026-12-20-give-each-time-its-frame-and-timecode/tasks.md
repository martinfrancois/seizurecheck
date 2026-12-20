## 1. Tests

- [x] 1.1 Pin the start timecode an MXF file, two MOV files and a transport stream state, and
  where they state it.
- [x] 1.2 Pin the frame and the timecode of a failure in the MXF and the MOV file, in a
  drop-frame file and in a transport stream, in the JSON, the HTML report and the summary.
- [x] 1.3 Pin frames without a timecode for a file that states none.
- [x] 1.4 Pin `--from` and `--to` with a timecode and a frame number, and the refusals.
- [x] 1.5 Pin the count of timecode labels, drop frame included.

## 2. Implementation

- [x] 2.1 Read the start timecode in the decoder.
- [x] 2.2 Add `frame` and `timecode` to `Time` and `timecode` to `video`, and fill them from the
  grid of the frame rate.
- [x] 2.3 Write the times in the HTML report and the summary.
- [x] 2.4 Take timecodes and frame numbers in `--from` and `--to`.
- [x] 2.5 Regenerate the schema and the example reports.

## 3. Docs

- [x] 3.1 Record ADR 0437 and add the terms to `CONTEXT.md`.
- [x] 3.2 Explain in `docs/reading-the-output.md` where the timecode comes from and when it is
  absent, and the new forms of TIME.

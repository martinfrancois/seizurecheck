## Decision review

This change makes one lasting decision, recorded in
[ADR 0437](../../../../docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md):
which frame a time names, where the start timecode comes from, which rates a timecode counts in,
and how `--from` and `--to` take timecodes and frames, which narrows ADR 0154. The schema stays
at 1.1, the version ADR 0430 raised it to, because no release carries 1.1 without these fields.

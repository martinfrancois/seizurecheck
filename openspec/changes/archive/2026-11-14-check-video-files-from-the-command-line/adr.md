# Decision review

## Does this change make a lasting decision?

Yes. It fixes the options of the command, which scripts will rely on, the cases that end with
exit code 2, how still frames and the report's gaps are handled, and how the command is tested.

## Decision records of this change

- Added docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md:
  one file, `--standard` by the core's identifiers, the viewing condition in millimetres, the
  report options, and `--help` and `--version` only alone, parsed with clap.
- Added docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md:
  one error type for every unfinished run, outputs written last and removed on a failure, a
  panic caught, and no report over the input file.
- Added docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md: the stills are read
  in a second pass, checked against the first, scaled by a whole factor to at most 960 pixels
  wide.
- Added docs/adr/0109-command-tests-write-animated-png-inputs.md: the end-to-end tests write
  lossless animated PNG files with delays that keep the frame grid.
- Added docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md: counts for the
  failures only, a lower bound, no per-failure interpretations, no warnings.
- Added docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md: the
  decoder's choices for a file appear among the interpretations of every rule set.
- Added docs/adr/0112-ffmpeg-is-named-in-the-help-with-its-licence.md: FFmpeg's version and the
  LGPL are in `--help`, and `--version` stays one line.
- Added docs/adr/0113-only-the-selected-rule-sets-are-analysed.md: the selection goes to the
  analyser.
- Added docs/adr/0114-the-summary-uses-the-words-of-the-html-report.md: the report crate words
  each value, the command lays out the summary.

## Records in force that this change relies on

- docs/adr/0013-command-line-program-with-a-library.md: the command is a thin layer over the
  libraries.
- docs/adr/0021-viewing-condition-default-with-override.md and
  docs/adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md: the
  default display and the stated screen.
- docs/adr/0022-pattern-viewing-distance-default.md: the pattern viewing distance the report
  records with the default.
- docs/adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md: the FFmpeg build linked into the
  program.
- docs/adr/0027-command-defaults-exit-codes-and-report.md: every rule set by default, exit codes
  0, 1 and 2, the summary and the reports on request.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the versions the summary and
  the reports give.
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md: schema 1.2 as a
  minor version.
- docs/adr/0061-report-crate-has-its-own-input-model.md and
  docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md: the mapping
  and the stills.
- docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md and
  docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md: what a failure and an evidence note
  hold.
- docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md to
  docs/adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md: what the decoder decides for a
  file.

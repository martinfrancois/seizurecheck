# Proposal

## Why

The decoder, the analysis core and the report exist as three crates that nothing joins. The
`seizurecheck` command still refuses every file with "analysis is not implemented yet", so nobody can
check a video. This change makes `seizurecheck <file>` decode the file, analyse it under the selected
rule sets, print the verdicts, write the reports on request and exit with 0, 1 or 2, as
martinfrancois decided in ADR 0027.

## What Changes

- **BREAKING** for the command-line skeleton: `seizurecheck <file>` analyses the file instead of
  exiting with 2. The requirement "No verdict before analysis exists" goes.
- The command takes one video file or animated image, `--standard` to select rule sets by their
  identifiers, `--screen-mm` and `--viewing-distance-mm` to state the viewing condition, `--json`
  and `--html` to write the reports, and `--help`. `--version` keeps its output.
- Exit code 0 when every selected rule set passes, 1 when any selected one fails, 2 when the file
  was not analysed in full, whatever the reason: a missing, unreadable, damaged or unsupported
  file, a still image, a report that could not be written, or an internal error.
- Standard output gets a plain-text summary: one line per rule set with its verdict, each failure
  with its time span, clause, measurement against the limit and area, then warnings,
  interpretations, evidence notes and what seizurecheck does not check yet. Standard error gets errors
  and, on a terminal, one line of progress.
- The JSON report gains, in schema version 1.2: the evidence notes of each rule set, the window
  each rule set measured in, whether a measured count is a lower bound, which stretches of the
  transition count the report holds, and what seizurecheck does not check yet. The HTML report shows
  them, says "lenient reading" where it said "lenient interpretation", and words a limit so that the
  limit and the failing condition both show.
- What the decoder had to decide for a file (untagged colour, estimated timestamps, transparency,
  looping, mixed field order, packets without data, several video streams, rotation and pixel
  shape) is listed among the interpretations of every verdict.
- `seizurecheck-core` gives each rule set a stable identifier and says whether it is a proposal, and
  holds the default viewing distance for regular patterns and the list of what seizurecheck does not
  check yet, so that the command lists none of these by hand.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the command analyses a file, selects rule sets, states a viewing condition,
  writes reports and returns the verdict exit codes.
- `report`: schema version 1.2 with evidence notes, windows, lower bounds, the scope of the
  transition counts and the list of what seizurecheck does not check; the reworded HTML copy.

## Impact

- `crates/seizurecheck-cli`: the command, its mapping from the core's result to the report, still
  frames, the fingerprint and end-to-end tests. New dependencies `clap` (argument parsing) and
  `sha3` (fingerprint, already in the lock file).
- `crates/seizurecheck-report`: the model, schema, template and example files.
- `crates/seizurecheck-core`: rule set identifiers and two constants, no change to any verdict.
- `README.md` and a new page `docs/reading-the-output.md`.

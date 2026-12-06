# Proposal

## Why

Nine of the 24 harmless clips of the reference media fail at least one rule set because seizurecheck
counts the transitions that motion makes as flashing
([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)). A fourth attempt to keep
motion out of the count, a flash measured on the luminance of a region, was measured and not
adopted (ADR 0288). So a user will keep meeting a failure on a video in which nothing flashes,
and the report has to say what that failure can be.

Today it does not. On the credits crawl of Tears of Steel the summary's line for the ITU-R
failure ends "96.9% of the transitions of this failure are balanced, and seizurecheck counts them as
flashing whatever makes them". The line does not name motion. The words of
`motion-counts-as-flashing` say that motion makes such transitions and that "the verdict is a
fail either way", and stop there. Neither says that the failure may be a false alarm.

The words were written for the opposite reader, who sees "motion" on a real flash and dismisses
it ([issue 123](https://github.com/martinfrancois/seizurecheck/issues/123)). They have to serve both.

## What Changes

- The words of `motion-counts-as-flashing` give examples of motion, say that seizurecheck cannot tell
  the sources of balanced transitions apart, that a failure from motion alone may be a false
  alarm, and that the flashing is real where an area lights up and goes dark in place.
- The summary's line for a failure with the note says that the failure may be a false alarm if
  motion alone made the balanced transitions and is real if an area flashes.
- `docs/reading-the-output.md` says what to do with such a failure.
- The fourth attempt is recorded: a research page, ADR 0288, and the row for flashes on a moving
  object in `docs/what-a-pass-does-not-cover.md`.

No verdict, number, result digest, analysis version or schema version changes. When the note
appears stays as ADR 0158 set it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the words of `motion-counts-as-flashing`.
- `command-line`: what the summary adds to the share of balanced transitions on a failure's line.

## Impact

- `seizurecheck-core`: the words of `motion-counts-as-flashing`.
- `seizurecheck-cli`: the summary's line for a failure with balanced transitions.
- `seizurecheck-report`: the checked-in example reports. The model and the schema stay.
- `xtask`: nothing. The report of the smoke test names no failure with the note, so its pinned
  digest stays.
- Docs: `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`,
  `docs/research/motion-fourth-attempt.md`, ADR 0288, ADR 0289, and the lines that narrow ADR 0158
  and ADR 0166.

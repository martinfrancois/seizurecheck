## MODIFIED Requirements

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity as exact fractions of integer tristimulus values, areas in pixels, window sizes
from whole millimetres or CSS pixels, time as products of timestamps and the time base. A test
SHALL pin, per rule set, a SHA3-256 digest of its verdicts, failures, warnings, windows and
interpretations on the Trace Center test videos of its sets, next to its analysis version. See
ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure, warning, window or interpretation on those
  videos
- **THEN** the digest test fails until the new digest is pinned, with the rule set's analysis
  version as ADR 0032 and ADR 0329 say

#### Scenario: The videos behind each digest

- **WHEN** the digests are computed
- **THEN** those of ITU-R BT.1702-3, Ofcom and ISO 9241-391 cover 138 videos, the one of
  WCAG 2.3.1 covers 52 and the one of the Trace Center 2024 proposal 176

## Why

On a stated screen both rule sets with a window measured a square with the area of a 10 degree
circle (ADR 0070). For WCAG, technique G176 gives its own field for a display of known size and
distance: a rectangle 10 degrees wide and 7.5 high. On a 1920 by 1080 frame on 508 by 286 mm seen
from 711 mm, a white band across the whole width flashing 5 times a second passed WCAG from 88 to
104 rows, while G176's rectangle fails it from 88 rows and the default from 65
([issue 403](https://github.com/martinfrancois/seizurecheck/issues/403)). The docs also told every
user to state their screen, though a 14-inch laptop at 50 cm gives WCAG a window 2.5 times the
default's area, and a phone at 30 cm 6.5 times.

## What Changes

- Under WCAG and a stated viewing condition the window is `floor(0.1745 * d * s)` by
  `floor(0.1309 * d * s)` pixels, G176's factors. On the screen above that is 468 by 351 pixels,
  with a limit of 41,067, against 416 by 416 and 43,264 before.
- Under WCAG and a stated viewing condition 0.1 degree is a hundredth of that rectangle's width,
  `0.001745 * d`, for the fine pattern test.
- The Trace Center 2024 proposal keeps the square with the area of a 10 degree circle.
- A WCAG verdict under a stated viewing condition lists the new interpretation
  `ten-degree-field-as-the-known-display-rectangle` in place of `ten-degree-field-as-a-square`.
- `docs/reading-the-output.md` and `seizurecheck --help` say that web content keeps the default
  WCAG verdict and that a stated screen is for a known display, from the closest distance a viewer
  can be. `docs/what-a-pass-does-not-cover.md` says that the default is the WCAG verdict
  to use for web content, and has a row for the field on a stated screen.
- The analysis versions stay 1 (ADR 0329). No pinned digest and no recorded real-footage result
  moves: they are all taken under the default viewing condition.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewing-condition`: the window and the size of 0.1 degree on a stated screen differ by rule
  set.

## Impact

`crates/seizurecheck-core` (viewing condition, rule sets, interpretation, counting),
`crates/seizurecheck-cli` (help text), ADR 0049, ADR 0070, ADR 0165, the architecture page, the
WCAG digest, `docs/reading-the-output.md` and `docs/what-a-pass-does-not-cover.md`.

---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An ICC profile is recognised by its primaries and curves

## Context and Problem Statement

[ADR 0424](0424-png-icc-profiles-are-recognised-by-their-contents.md) recognises two ICC profiles by a digest of
all their bytes. This record narrows it. The same colours exist in many other bytes: the profile that Windows
and many photo programs embed for sRGB, the one Little CMS writes, Apple's Display P3, and a copy of any of them
with another licence text. A file with one of those got no verdict
([issue 935](https://github.com/martinfrancois/seizurecheck/issues/935)), although seizurecheck measures sRGB and
Display P3. When does a profile mean one of the two?

## Decision Drivers

* A profile with other colours must never be measured as sRGB or Display P3.
* A file whose profile means sRGB or Display P3 gets a verdict, whoever wrote the profile.
* The answer is the same on every platform.

## Considered Options

* Compare the primaries and curves with those of sRGB and Display P3, within a tolerance
* List the digests of more profiles
* Measure every profile with its own primaries and curves
* Use a colour management library

## Decision Outcome

Chosen option: "Compare the primaries and curves with those of sRGB and Display P3, within a tolerance", because
these numbers are what a viewer takes from such a profile, and the profiles in use that mean the same colours lie
close together with a wide gap to the next one.

A profile is recognised when all of this holds:

* It leads from RGB to XYZ, and holds none of the tags that a viewer can follow in place of the primaries and
  curves: the tables `A2B0` to `A2B2` and `D2B0` to `D2B3`, and the tone mapping `HAGC`.
* A colour code `cicp`, where the profile has one, is there once and states the same primaries, the sRGB curve,
  no matrix and the full range. libjxl writes such a code into each profile of sRGB and Display P3 it makes. A
  profile with another code is not recognised, as a viewer can follow the code.
* It holds each of the tags below once, within its first 1,048,576 bytes. Readers can differ in which of two they
  take.
* Each of the nine numbers of `rXYZ`, `gXYZ` and `bXYZ` is within 32 / 65,536 of the number in the Compact ICC
  Profiles sRGB v4 or Display P3 v4.
* Each of the three curves is the sRGB curve to within half of the step between two values of 8 bits. It is
  checked at the 4,096 values of 12 bits and at each value of its table.

The curve can be a table of at least two values, joined by straight lines, or one of the two formulas of the ICC
specification that have a straight part and a power (ICC.1:2022, 10.6 and 10.18). seizurecheck then measures with
its own sRGB curve and its own primaries, not with the numbers of the profile.

The tolerances come from a measurement of 72 profiles: those of Compact ICC Profiles, the test profiles of Skia,
which collect profiles found in pictures and displays, and those that Little CMS and other programs write.

| Profiles | Largest difference of a primary | Largest difference of a curve |
| --- | ---: | ---: |
| 17 of sRGB and Display P3, from HP, the ICC, Little CMS, Apple and Compact ICC Profiles | 15 / 65,536 | 0.14 steps |
| 2 of sRGB made as small as possible, one of them by Facebook | 11 / 65,536 | 0.48 steps |
| The nearest one with other colours, for a display | 96 / 65,536 | 4.3 steps |

Half of a step is what rounding a picture to 8 bits can move a value, so each value shown by such a profile and
by the sRGB curve differs by no more than that. A limit of a quarter of a step would refuse the two small
profiles, which their authors made for sRGB. The limit for the primaries also leaves room for profiles whose
primaries a program calculates from the chromaticities, which can be off by 20 / 65,536. The powers come from the
crate `libm`, which the core uses for the same reason: they are the same on every platform.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c, as for the
profiles of ADR 0424.

### Consequences

* Good, because pictures and videos with the usual sRGB and Display P3 profiles get a verdict.
* Good, because the text, the name and the order of a profile do not matter.
* Bad, because sRGB in tables of colours gets no verdict. The "sRGB v4 ICC preference" profile is one. Its tables
  do more than the primaries and the curve of sRGB say.
* Bad, because the measured light can differ from what such a profile states by half a step of 8 bits, and the
  change between two values by a whole step. A flash just over a limit can then pass: with the smallest sRGB
  profile a change from the grey 0 to 89 is 0.1001 of the brightest white by the profile and 0.0999 as measured.
  The primaries can add up to 0.15% of the brightest white, though those of the measured profiles hardly do.
* Neutral, because the analysis versions stay
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): the two profiles that were recognised
  give the same colours, and other files go from no verdict to one.

### Confirmation

The tests in `crates/seizurecheck-decode/src/icc.rs` check both sides of the tolerance of each primary and of
the curve, each tag that makes a profile unknown, colour codes that say the same and others, a tag that is
there twice, a different curve in one channel alone, and every length a damaged profile can be cut to. They
read four published sRGB and Display P3 profiles. The tests with `icc_profile` in their names in
`crates/seizurecheck-cli/tests/reports.rs` check the report of a PNG, a WebP, an AVIF, an MP4 and a MOV file
with an sRGB curve in a table.

## Pros and Cons of the Options

### Compare the primaries and curves with those of sRGB and Display P3, within a tolerance

The numbers of the profile decide, and the colours are still two that the core knows.

* Good, because a file from any program is treated alike.
* Bad, because a tolerance needs evidence and a test on both sides.

### List the digests of more profiles

Each known profile of sRGB and Display P3 would get a line in a table.

* Good, because nothing is interpreted.
* Bad, because the list never ends: a program that writes its own profile can put the date into it.

### Measure every profile with its own primaries and curves

The core would take any three primaries and any curve in place of the ones it knows.

* Good, because Adobe RGB and the profiles of displays would get a verdict too.
* Bad, because the colour tags of a report, the display models and the red share all work with known colours, and
  each would need a rule for unknown ones. Few files need it.

### Use a colour management library

Little CMS or another library would read the profile and convert the pictures.

* Good, because it reads every form of profile.
* Bad, because it brings a large dependency that parses untrusted files, for two colour spaces that a short
  comparison recognises.

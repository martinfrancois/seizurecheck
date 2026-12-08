---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for the default value, picked at martinfrancois's request"]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# WCAG verdicts assume a stated default screen, which the user can override

Narrowed by [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md): besides a
stated screen, the user can state the size in CSS pixels at which a web page shows the file, and
WCAG's 341 by 256 rectangle is then scaled from that size.

## Context and Problem Statement

ITU-R, Ofcom, ISO and NHK/JBA measure flash area as a share of the screen, so any video file works.
WCAG limits flashing to 0.006 steradians, 25% of any 10° field of the viewer's vision, which depends
on screen size and viewing distance. A video file knows neither. WCAG gives a rule of thumb, a 341 x
256 CSS pixel rectangle, and says to judge video at the largest size a user may view it. How does
seizurecheck turn that into something it can measure on a file of any resolution?

What other tools do (18:44:37 UTC):

| Tool or source | How it sizes the WCAG flash area |
| --- | --- |
| WCAG's own note | A 341 x 256 rectangle as the estimate of the 10° field, a quarter of it as the limit |
| Trace's WCAG test videos | The same rectangle on a 1920 x 1080 frame |
| Trace 2024 proposal | A 416 x 416 rectangle, for a 23-inch 1920 x 1080 screen at 71.1 cm |
| PEAT | WCAG's 341 x 256 rectangle |
| Luma | One third of the frame's width by one third of its height |
| IRIS | 25% of the whole frame, which is the broadcast rule and not WCAG's |

## Decision Drivers

* The same film as a 720p and a 4K file should get the same WCAG verdict.
* The default should be testable against Trace's WCAG area videos.
* A user who knows the real screen should get a verdict for it.
* The user must see what the verdict assumed.

## Considered Options

* Assume full screen on a 1920 x 1080 reference display, with overrides
* Count video pixels directly
* A fixed fraction of the frame
* A reasonable default, with the user encouraged to state the real screen and warned when they do
  not

## Decision Outcome

Chosen option: "A reasonable default, with the user encouraged to state the real screen and warned
when they do not", because martinfrancois proposed it as a better form of the first option.

How it works:

- **Default:** video shown full screen on a 1920 x 1080 CSS-pixel display, with WCAG's 341 x 256
  rectangle scaled to the file's resolution (682 x 512 on a 3840 x 2160 file). A flash fails when it
  covers more than 25% of any such rectangle: 21,824 pixels at 1920 x 1080, which is 1.05% of the
  frame.
- **Stated viewing condition:** the user can give screen size and viewing distance. seizurecheck then
  computes the real 10° field for that setup and no longer uses the rule of thumb.
- **Warning:** without those values, the command-line output and the report say which assumption the
  WCAG verdict used and how to supply real values. The JSON result records the viewing condition
  either way.

Origin: the approach is martinfrancois's proposal in the interview, Q11, 2026-11-13. He did not pick
one of the offered options; he wrote
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:43:39 UTC):

> Couldn't we provide a reasonable default that corresponds to what other tools do for this or what
> they/you might recommend but also allow and even encourage the user of our tool to specify viewing
> distance and screen size? Maybe show a warning if they don't provide it saying we use
> assumption x?

The default value itself is the agent's pick at his request (18:44:37 UTC): WCAG's own figure, which
Trace's 36 WCAG area test videos (3 sets of 12) expect, and the cautious end, with a limit of 21,824
pixels against 43,264 for Trace's larger rectangle. martinfrancois did not object.

The agent said at the time that the other five rule sets "need no viewing condition, so they carry
no warning". The pattern research later showed that pattern checks need one too;
[ADR 0022](0022-pattern-viewing-distance-default.md) extends the mechanism to them.

### Consequences

* Good, because the default verdict is reproducible and testable against Trace's videos.
* Good, because a user with a cinema screen or a phone can get a verdict for it.
* Bad, because the default is strict: a flash over 1.05% of the frame can fail WCAG, against 25% for
  the broadcast rules, so many videos pass the broadcast rule sets and fail WCAG.
* Neutral, because the 416 x 416 window belongs to the Trace 2024 rule set only
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).

### Confirmation

Trace's WCAG area test videos match their expected results under the default. A test gives a screen
size and distance and checks the computed field. The report and command-line tests check the warning
text when no viewing condition is given and its absence when one is. The JSON schema has a required
viewing-condition field.

## Pros and Cons of the Options

### Assume full screen on a 1920 x 1080 reference display, with overrides

The agent's recommendation: the scaled 341 x 256 rectangle, with options for another display or a
physical screen size and distance, and the viewing condition printed in the report.

* Good, because it matches Trace's WCAG videos.
* Bad, because it did not ask the user to state the real screen or warn when the default applied.

### Count video pixels directly

A 341 x 256 rectangle in the file's own pixels.

* Good, because it is the simplest.
* Bad, because the same film as a 720p and a 4K file would get different WCAG verdicts.

### A fixed fraction of the frame

One third of the width by one third of the height, from WCAG's original 1024 x 768 reference; what
Luma does.

* Good, because it is simple and independent of resolution.
* Bad, because it is about 2.6 times more lenient (2.78% of the frame against 1.05%) and disagrees
  with Trace's test videos.

### A reasonable default, with the user encouraged to state the real screen and warned when they do not

martinfrancois's proposal, as described above.

* Good, because the default is honest about itself and the user is pushed toward the real setup.
* Bad, because every report without a stated setup carries a warning.

## More Information

- WCAG's wording and notes: [WCAG digest](../standards/wcag-2-3-1.md).
- "Viewing condition" is defined in `CONTEXT.md`.
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q11.

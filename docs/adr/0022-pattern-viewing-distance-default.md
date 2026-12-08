---
status: "superseded by [ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)"
date: 2026-11-13
decision-makers: ["implementing coding agent, announced to martinfrancois on 2026-11-13 and not confirmed on its own"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pattern checks assume 3.2 picture heights unless the user states the viewing condition

[ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) replaces this
decision: the default keeps its override and its warning and takes the coarse end of the band
from 9 picture heights, because 3.2 picture heights is the lenient end for coarse stripes.

## Context and Problem Statement

Whether stripes are hazardous depends on their width as the viewer sees it, in cycles per degree of
vision. Wilkins, Emmett and Harding (2005) give a risk curve that peaks near 2 to 3 cycles per
degree and is zero below 0.41 or above 18.5. A video file gives stripe widths in pixels only.
Turning pixels into degrees needs a viewing distance, which no pattern rule states. Ofcom and ITU-R
name only the BT.500 "home viewing environment" for luminance. ITU-R BT.500-15 Table 1-1 gives a
design viewing distance of 3.2 picture heights for a 1920 x 1080 picture.

[ADR 0021](0021-viewing-condition-default-with-override.md) gave WCAG a default with an override and a warning,
and said the other rule sets need no viewing condition. That holds for flash area but not for
patterns. What viewing condition do pattern checks assume?

## Decision Drivers

* The pattern verdict must not change with the file's resolution for the same picture.
* The default should be the strict end, since the tool exists to protect people.
* One mechanism for every viewing condition: a stated default, an override, and the assumption
  printed in the report.

## Considered Options

* 3.2 picture heights by default, with the same override and warning as WCAG
* A longer distance from older pattern papers, such as 5 or 7 picture heights
* Count stripes in pixels, with no viewing condition

## Decision Outcome

Chosen option: "3.2 picture heights by default, with the same override and warning as WCAG", because
it is the published design viewing distance for HD and the closest, so strictest, of the published
distances.

Origin: agent choice. The agent announced it twice without asking, at 19:14:21 UTC after the pattern
research ("The default would be ITU's design viewing distance for 1080p, 3.2 times the picture
height, which is the strict end") and in the summary at 19:19:45 UTC ("Pattern checks use a viewing
condition too. The default is 3.2 times the picture height, with the same override and warning as
Q11. Say so if any is wrong."). martinfrancois answered only "go ahead" (19:24:21 UTC); he did not
confirm this point on its own.

### Consequences

* Good, because pattern verdicts are independent of resolution for the same picture.
* Good, because the user can state the real setup, as for WCAG.
* Bad, because the close distance makes stripes look wider in degrees, so more fine patterns fall
  inside the risk curve. At 3.2H the WCAG area of 0.006 sr is 3.6% of the screen, about 7 times
  stricter than the broadcast 25%; how the pattern area is measured is still open.
* Bad, because pattern reports without a stated setup carry a warning.

### Confirmation

The pattern rule sets' specs state the default and the override. Generated pattern tests at known
stripe widths check the conversion to cycles per degree at 3.2H and at a stated distance. The report
test checks the warning.

## Pros and Cons of the Options

### 3.2 picture heights by default, with the same override and warning as WCAG

Convert stripe widths to cycles per degree for a viewer at 3.2 times the picture height, unless the
user states screen size and distance; say so in the report when the default is used.

* Good, because it is a published value for HD and the strict end.
* Bad, because many living rooms are further away, so some patterns fail that would not provoke a
  viewer at home.

### A longer distance from older pattern papers, such as 5 or 7 picture heights

Wilkins 2005 assumed 20 to 24 inch screens at 7H and 60 to 73 inch screens at 5H.

* Good, because it matches the papers the pattern rules grew from.
* Bad, because those were standard-definition screens, and a longer distance is more lenient.

### Count stripes in pixels, with no viewing condition

Apply the pattern rules to stripe widths measured in the file's own pixels.

* Good, because nothing is assumed.
* Bad, because the same picture would get different verdicts at different resolutions, and the risk
  curve cannot be applied.

## More Information

- The distances and the calculation: [pattern hazards](../research/pattern-hazards.md).
- The regularity limit and the area method have no published value and go to step 2 of
  [ADR 0015](0015-four-step-procedure-for-interpretations.md); the change that implements patterns settles them.
- martinfrancois can reverse this choice; a new record would supersede this one.

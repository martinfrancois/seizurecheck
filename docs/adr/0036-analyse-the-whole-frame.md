---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# seizurecheck analyses the whole frame and trims no overscan border

## Context and Problem Statement

Old televisions hid a border of the picture, called overscan. Ofcom Annex 1 footnote 3 assumes
overscan "in the range 3.5% ± 1%" (EBU R95-2000); ITU-R BT.1702-3 Annex 1 Note 4 prints "3.5% to
±1%", which looks like a typo for the same figure. Neither says whether the 3.5% is per edge or in
total. Their source does: the 2001 ITC guidance, as Binnie et al. 2002 print it
([doi 10.5594/J15330](https://doi.org/10.5594/J15330), p. 327), gives the overscan per picture
edge, as a share of the picture's width or height (fact added 2026-12-07; the decision stands).
Both measure flash area as a share of the "displayed" screen. Modern screens and players
usually show the whole frame. Tools: IRIS, Luma and PEAT analyse the whole frame; Harding's "Active
Area" options are aspect-ratio crops, not overscan. No tool was found that trims an overscan border.
Tektronix Cerify, found on 2026-12-03, lets the user crop an even number of lines before the
analysis to match the lines that carry VITC data, which is not an overscan trim
([Cerify user manual 7.7, page 110](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122)).
Does seizurecheck trim a border before measuring area?

## Decision Drivers

* Viewers today mostly see the whole frame.
* A border trim changes the denominator of every area share.
* A flash in the border can still reach a viewer on a screen without overscan.

## Considered Options

* Analyse the whole frame
* Trim the 3.5% overscan border for ITU-R and Ofcom
* Trim a border only when the user asks

## Decision Outcome

Chosen option: "Analyse the whole frame", because modern displays show it, every tool found does the
same, and a flash in the border is still seen by many viewers.

Origin: agent choice under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)). The research only reported what tools do;
nothing was decided in the interview. It is easy to change.

### Consequences

* Good, because the area share is the same on every screen type, and matches the other tools.
* Bad, because for ITU-R and Ofcom the share of the displayed screen is slightly understated when a
  flash sits in the middle of a screen that does overscan: the same flash area is divided by the
  full frame instead of the smaller displayed area.

### Confirmation

The area rules in each rule set's spec divide by the full frame area. A generated test with a flash
covering exactly the share at the limit of the full frame gets the expected verdict.

## Pros and Cons of the Options

### Analyse the whole frame

Every pixel of the decoded frame counts, and area shares are taken of the full frame.

* Good, because it is simple and matches every tool found.
* Bad, because it ignores the texts' overscan assumption.

### Trim the 3.5% overscan border for ITU-R and Ofcom

Drop a border of the frame before measuring, for the two rule sets that assume overscan.

* Good, because it follows the texts' assumption.
* Bad, because the texts do not say whether 3.5% applies per edge or in total, so the trim itself
  would be an interpretation. Only their 2001 source gives it per edge (see the context).
* Bad, because flashes near the edge would be ignored for viewers who see them.

### Trim a border only when the user asks

Analyse the whole frame by default, with an option to trim a border the user sets.

* Good, because it serves broadcasters with overscan monitors.
* Bad, because it adds an option nobody has asked for.

## More Information

Sources: [flash measurement details](../research/flash-measurement-details.md), section 9; [Ofcom
digest](../standards/ofcom-annex-1-2017.md); [ITU-R digest](../standards/itu-r-bt-1702-3.md).
martinfrancois can reverse this choice; a new record would supersede this one.

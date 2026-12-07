---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The HTML report meets WCAG AAA contrast, has light and dark themes, and makes links look clickable

## Context and Problem Statement

The HTML report ([ADR 0027](0027-command-defaults-exit-codes-and-report.md)) is read by editors, compliance staff
and developers, some of whom have low vision or read in a dark room. seizurecheck is an accessibility
tool; a report that fails accessibility guidance itself would undercut it. martinfrancois has
standing UI standards for his projects: WCAG AAA contrast, light and dark themes checked on every
screen, and links that are obviously clickable. The first two were announced in the interview
summary; the links were not. How should the report look?

## Decision Drivers

* An accessibility tool's own output should meet strict accessibility guidance.
* The report must be readable in light and dark surroundings.
* Readers must find the links to clauses, frames and decision records.
* The report never animates ([ADR 0027](0027-command-defaults-exit-codes-and-report.md)).

## Considered Options

* WCAG AAA contrast, light and dark themes, obviously clickable links
* WCAG AA contrast and one theme
* Leave the look to whoever builds the report

## Decision Outcome

Chosen option: "WCAG AAA contrast, light and dark themes, obviously clickable links", because these
are martinfrancois's standing UI standards and suit an accessibility tool.

Origin: agent choice under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)). Part of it was announced: the summary at
19:19:45 UTC listed "The HTML report follows your UI standards: AAA contrast, light and dark themes"
among four assumptions, "Say so if any is wrong", and martinfrancois answered "go ahead" (19:24:21
UTC) without confirming it on its own. The clickable-links part was not announced; it comes from the
same standing UI standards.

### Consequences

* Good, because text and controls meet a 7:1 contrast ratio for normal text.
* Good, because the report follows the reader's light or dark setting.
* Bad, because every colour, including the outlines drawn on still frames, must be checked in both
  themes, and AAA limits the palette.

### Confirmation

The change that builds the HTML report adds a test that checks the contrast of every text and
background colour pair in both themes against 7:1 (4.5:1 for large text), and its review inspects
every part of the report in both themes.

## Pros and Cons of the Options

### WCAG AAA contrast, light and dark themes, obviously clickable links

Text contrast of at least 7:1 (4.5:1 for large text), a light and a dark theme that follow the
reader's setting, and links styled so they look clickable.

* Good, because it serves readers with low vision and readers in any lighting.
* Bad, because it costs design and test effort.

### WCAG AA contrast and one theme

Text contrast of at least 4.5:1 (3:1 for large text) in a single light theme.

* Good, because it is less work.
* Bad, because it falls below martinfrancois's standards.

### Leave the look to whoever builds the report

No rule on contrast, themes or links until the report is built.

* Good, because nothing is fixed early.
* Bad, because the result depends on who builds it.

## More Information

martinfrancois can reverse or extend this choice; a new record would supersede this one.

---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 591](https://github.com/martinfrancois/seizurecheck/issues/591), for martinfrancois to confirm or change"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A portrait or square video keeps the landscape default display

## Context and Problem Statement

Without `--shown-at`, `--screen` and `--distance`, seizurecheck fits every frame inside a
landscape display of 1920 by 1080 CSS pixels: the flash windows scale by
`max(width / 1920, height / 1080)`
([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)) and the pattern band takes its
distances in heights of that display
([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)). A portrait
or square video then has bars at the sides. Many people watch such a video full screen on a phone
held upright. [Issue 591](https://github.com/martinfrancois/seizurecheck/issues/591) asked whether
the default should stay, with the docs telling phone viewers to state their screen, or change.
Should a portrait or square video get another default?

## Decision Drivers

* A missed hazard is the worse error.
* A default must not loosen any verdict that a file gets today.
* The same file gets the same verdict on every run, and the report says which verdicts rest on the
  default.
* The screens of a file's viewers are unknown to seizurecheck.

## Considered Options

* Keep the landscape default and document the phone's settings
* Judge a portrait or square video on an upright phone by default
* Judge a portrait or square video on both and fail when either fails

## Decision Outcome

Chosen option: "Keep the landscape default and document the phone's settings", because neither
display is stricter for every rule, so switching to the phone would pass flashes that fail today,
and judging both changes the report of every portrait and square video, and the verdicts of some,
on a choice martinfrancois has not made. The tests of issue 591 show the split on a 1080 by 1920 frame, with
the phone at `--screen 70x150mm --distance 300mm`:

| Content | Default display | Upright phone |
| --- | --- | --- |
| A band of 114 full-width rows flashing 5 times a second | WCAG fails: the window is 606 by 455 pixels, and the band covers just over 25% of it | every rule set passes: the WCAG window is 807 by 605 pixels |
| Still upright stripes over the whole frame, 2 white and 3 black pixels a pair | every rule set passes: 20.1 cycles per degree is finer than the band | ISO, ITU-R, Ofcom and NHK/JBA fail: 16.2 cycles per degree |

`docs/reading-the-output.md` gives the phone's settings in the section on the viewing condition,
and the README links it from the list of what seizurecheck reads.

### Consequences

* Good, because no verdict changes.
* Good, because a creator who publishes for phones gets the phone's verdicts with two options.
* Bad, because a creator who does not read the docs gets no verdict for an upright phone, where
  stripes finer than the default band can be in it.

### Confirmation

`a_portrait_flash_fills_a_quarter_of_the_default_wcag_window_but_less_on_the_phone` and
`fine_portrait_stripes_enter_the_pattern_band_on_the_phone` in
`crates/seizurecheck-cli/tests/reports.rs` hold the table above. A change of the default changes
their expected verdicts and needs a record that supersedes this one.

## Pros and Cons of the Options

### Keep the landscape default and document the phone's settings

Leave ADR 0049 and ADR 0339 as they are, and tell phone viewers in the guide to pass
`--screen 70x150mm --distance 300mm`, or their own phone's size.

* Good, because every verdict stays as it is.
* Good, because the default is the same for every frame shape, so a portrait video and its
  landscape crop are judged on the same display.
* Bad, because the phone's verdicts need the user to ask for them.

### Judge a portrait or square video on an upright phone by default

Use a stated phone screen, such as 70 by 150 mm at 300 mm, whenever the frame is at least as high
as it is wide.

* Good, because it matches how many such videos are watched.
* Bad, because the phone's 10 degree window holds more pixels, so a flash that fails WCAG on the
  default display passes, as the table shows.
* Bad, because the phone's size and distance would be a guess that no standard gives.

### Judge a portrait or square video on both and fail when either fails

Run the flash and pattern rules under the default display and under an upright phone, and fail a
rule set when either fails.

* Good, because it misses neither the default's flashes nor the phone's fine stripes.
* Bad, because a portrait video with stripes like those of the table would turn from pass to
  fail, a change of verdicts martinfrancois has not asked for.
* Bad, because each window, failure and note in the report would need to say which display found
  it.

## More Information

Look at this record again if martinfrancois decides that phones should be the default for
portrait video, or if a standard gives a viewing condition for handheld screens.

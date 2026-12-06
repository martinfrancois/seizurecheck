# Design

## Context

The report's input model (`seizurecheck-report`, ADR 0061) and the core's result (`seizurecheck-core`)
are two models, and `crates/seizurecheck-cli/src/mapping.rs` turns one into the other. Today the
mapping refuses three things the core gives: a failure of another limit than the flash limit, a
warning, and a pattern finding. ADR 0088 kept the NHK/JBA guideline out of the command for the
first two, and the third ends a run on a striped video with exit code 2.

The core's analysis is not changed by this design. Only `#[non_exhaustive]` goes from the enums
the mapping matches. The neighbouring packages (time ranges, motion, performance) change the
core's analysis; this change stays at its result types.

## Goals / Non-Goals

**Goals:**

- Every failure and warning the core gives for any of the six rule sets reaches the JSON report,
  the HTML report and the summary, with the limit it broke and what was measured.
- A mapping mistake still ends the run with exit code 2 and no report, never with a wrong one.

**Non-Goals:**

- Warnings the core does not give yet, such as extended flashing, the count over the whole
  video, the interpretations of each failure and the outline of a Trace 2024 failure. They are
  issues of their own and come with the next change.
- Still frames for warnings. A warning does not change the verdict, and the timeline shows
  where it is.

## Decisions

### The report names the limit of each failure

A failure gets a field `limit`, tagged by `type`: `flash_limit`, `relaxed_flashes`,
`relaxed_strength` with the strength limit for the content's transfer function (`change_cd_m2`,
`comparison`, and for a PQ or HLG video the share of the darker state from 160 cd/m2 on),
`relaxed_duration` with `since` and `until`, `scene_changes`, and `pattern_area`. `Report::new` refuses a limit that does not fit the kind:
a tier limit on anything but a luminance flash, scene changes on anything but a scene change,
the pattern area on anything but a pattern.

Considered: deriving the limit from the measurements (11 against 10 means the tier's flashes).
Rejected because the strength failure measures no strength and the duration failure has the same
count as the strength one, so a reader could not tell them apart.

### What each failure measures

| Core limit | Kind | Measurements | Area |
| --- | --- | --- | --- |
| flash limit | luminance or red flash | transitions, at least limit + 1, more than the limit | flash area against the area limit |
| tier flashes | luminance flash | transitions, at least 11, more than 10 | pixels with more than 10 runs, more than 25% |
| tier strength | luminance flash | transitions, at least 7, more than 6 | pixels with a strong run, more than 25% |
| tier duration | luminance flash | transitions, at least 7, more than 6; duration from `since` to `until`, more than 2 s | flash area, more than 25% |
| scene changes | scene change | scene changes, at least 4, more than 3 | most pixels in one scene change, 80% or more |
| pattern | stationary or changing pattern | stripe pairs, the pairs that count or more | pattern area against the rule's limit, with the periods, the even pixels and the onset |

The duration is exact: the ticks between the two transitions times the time base, not a lower
bound.

### A pattern failure carries what the pattern check found

The core gives each pattern failure its onset, the shortest and the longest stripe period in
pixels and in cycles per degree, and the pixels with even stripes. The pattern model says a
reader must see the bounds, the pair count and the period, so the failure gets `pattern` with all
four, null on any other kind. The report refuses an onset after the start and more even pixels
than the pattern area. An uncounted pattern warning gets `uncounted` with the pixels dropped by
the coherence test and by the checkerboard test, null on any other warning.

### Warnings carry an area

A warning gets `area`, an area on the whole frame against the limit the warning's pixels are
over: the flash area against 25% for the relaxed tier, and the warning's pixels against its own
limit for a pattern warning. A pattern warning takes the clause of its rule set's pattern rule.
A warning gets no still frame.

### Count limits have an effect

A count limit gets `effect`: `fails`, or `relaxed_tier` for the count above which a relaxed tier
takes over. The report refuses two limits with the same kind and effect. NHK/JBA gives luminance
6 with `relaxed_tier` and 10 with `fails`, red 6 with `fails`, scene changes 3 with `fails`.

### Overlapping failures in the count stretches

The stretches stay the failures while the core gives the count only there (ADR 0110). Two
failures of one kind can overlap under a tier, so the mapping cuts the failures of one kind at
every start and end and gives each piece the highest count of the failures that cover it. Every
cut lies on a frame time, so no new time is invented.

### Still frames follow the report's failures

The report lists a rule set's flash failures, then its pattern failures, each group in the
order it began. The command keeps, next to each report failure, the core's first frame and
outline for its still frame, so the still frames can't drift from the failures they belong to.

### The mapping matches the core's enums without a wildcard arm

The core drops `#[non_exhaustive]` from the enums of its result and rule data that the mapping
matches, and the mapping matches every variant by name. A new variant then stops the build of
the command until it is mapped. The test that compares the variants with the core's source stays.
Recorded in ADR 0148.

### Words

- Limit: "Limit: the flashes of the relaxed tier", "Limit: the strength of the relaxed tier, a
  run of more than 40 cd/m2, or from a darker state of 160 cd/m2 on more than 1/4 of it",
  "Limit: the duration of the relaxed tier, flashing from 0:00.50 to 0:02.75", "Limit: scene
  changes". The flash limit and the pattern area need no line: the measurements say it.
- Area label: "Flash area", "Area with a stronger run", "Largest scene change", "Pattern area".
- A recommendation: "The clause is a recommendation; seizurecheck reports a pattern over its limits
  as a failure."
- Chart: one line per count. Where the tier's start and a limit that fails have one count, as 6
  has under the NHK/JBA guideline, the line says both: "Relaxed tier for luminance flashes above
  6; limit for red flashes: 6; more than 6 fails".
- Pattern: "Stripe period: 10 pixels, 2.01 cycles per degree", "Even stripes: 100% of the pattern
  area", "On screen from 0:00.00; a pattern counts once it has been on screen for 0.5 s".
- The summary prints the same limit sentence and each warning in the words of the HTML report.

## Risks / Trade-offs

- A run without `--standard` now analyses six rule sets. The NHK/JBA guideline adds a pattern
  detector on sRGB and SDR video, about 46 bytes per pixel, and the measurement of strengths.
- A run without `--standard` that passed the five can now fail the NHK/JBA guideline and exit 1.
- The time-range change raises the schema version too; whichever merges second takes the next
  number.

## Migration Plan

Readers of schema 2.0 keep working: every change adds a field or a value.

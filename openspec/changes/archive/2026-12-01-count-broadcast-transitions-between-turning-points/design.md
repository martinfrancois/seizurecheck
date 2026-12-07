# Design

## Context

A rule set chooses how a luminance transition finds its earlier state with `LuminanceTransition`: `WithinLookback` compares the frames of the last 66 ms, and `AdjacentExtrema` follows the pixel's last turning point (ADR 0235). Red transitions have the sampled reading within 66 ms and two gradual readings, switched on by `single_channel_extrema` and `red_share_extrema` (ADRs 0280 and 0291). Until now only WCAG used the turning points, and its gradual red counts admit coarse blocks through its fine-pattern filter. NHK/JBA reads its scene changes from the detection of its flash rule.

## Goals / Non-Goals

**Goals:**

- The slow flickers of issue 181 fail the four rule sets at every frame rate.
- Triangle waves of the same swing at three flashes a second and fewer, fades and dissolves still pass.
- NHK/JBA scene changes keep their agreement with Trace's scene-change set.
- No pinned verdict on Trace's media changes, and no frame that failed within 66 ms alone passes.

**Non-Goals:**

- The Trace Center 2024 proposal, which states its 66 ms.
- Counting gradual red changes of pixels that change at different times. The cohorts of ADR 0280 stay.

## Decisions

The four rule sets set `luminance_transition: Either` and both gradual red switches. An analysis gives such a rule set two states: the first reads turning points, the gradual red changes, the scene changes and the patterns; the second reads luminance within 66 ms and red by sampled comparisons, as the four did before. Each state holds its count against the rule set's limits, relaxed tier and warning for extended flashing, frame by frame. At the end the second joins the first: failures of the same limit whose frames overlap or follow each other become one, warnings of a kind likewise, a tier warning goes where a tier limit failed under either, and the count timeline takes the larger count at every moment. Joining whole states, rather than two counts inside one, leaves the counting, the tier and the per-frame work as they are. Detection stages are shared by their key, so ITU-R, Ofcom, ISO and WCAG share one luminance detection between turning points on sRGB content, ITU-R, Ofcom and ISO one within 66 ms, and the gradual red detection stages too.

The gradual red counts get an admission of their own, `CohortAdmission`. Under `Admission::All` every pixel with a transition takes part, because these rule sets count the flash area per pixel. Under `Admission::FinePattern` the count admits the coarse blocks of the filter, as before. A synchrony gate reads no gradual red change. Two rule sets whose area limits state the same share in other numbers, such as ITU-R's 25/100 and Ofcom's 1/4, share one count.

`SceneChangeRule` names its own `luminance_transition`. NHK/JBA sets `WithinLookback` there, and the scene changes get their own detection stage with origins measured, so rule 2 reads changes within 66 ms while rule 1 reads turning points.

## Risks / Trade-offs

- A rise over 750 ms followed by exactly three flashes fails the four. martinfrancois accepted this.
- Between turning points, a slow rise less than a second before a burst whose first change goes the same way dates a run before the burst (ADR 0263); the count within 66 ms still fails the burst.
- Where both counts fail the same frames, the failure takes the larger area, and the balanced transitions of the reading with more transitions.
- NHK/JBA reads luminance transitions twice on SDR content, once for each rule.
- Each of the four keeps more state per pixel, and a time range is read from the start of the file. ADR 0325 gives the measured cost.

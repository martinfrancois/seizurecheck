# Design

Keep the existing run rings and their capacity. Expose queries for all retained places and
binary-search the largest count whose pixels pass `RuleState::measure`. Reuse the ordinary
failure qualification within the same rule, kind and arrival when its run count equals the
reporting cap; a proven cap needs no search. NHK luminance still searches to eleven. This reuses the
whole-frame or densest-window test. Trace admission continues to decide which transitions
enter the rings. NHK luminance retains counts through its relaxed count limit; red retains
only its ordinary limit. Scene counts use the existing admitted one-pixel run counter.

Coalesce adjacent equal counts per kind. Omit zero stretches, clip by the existing reporting
gate, and finish the final stretch at a supplied end. Counts describe frame judgements; they
do not interpolate subframe expirations. Tiers and pacing still decide verdicts independently.

The CLI maps measured stretches directly. Schema 2.8 adds `lower_bound`; HTML explains count
qualification and uses "at least" for a capped highest count. Remove overlap splitting used
only to reconstruct the old failure-only timeline.

Reference verdict digests retain their documented scope. Focused count tests cover the new
field; regenerate report schema/example pins and the smoke report digest from actual output.

A requested range includes frames starting exactly at its end, as the analysis already does.
Clip count stretches to that end, rounded up to a frame-time-base tick. A count first reached
at the endpoint has a zero-duration stretch. This prevents later analysis margins extending
the chart beyond the requested range.

The CLI clips the mapped end to the exact requested fraction before report validation,
so an endpoint between frame-time-base ticks does not extend the chart outside the range.

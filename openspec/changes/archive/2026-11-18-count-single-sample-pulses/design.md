# Design

The frame-map trace over a full cycle finds a stationary one-sample light stripe with no level
in each reproduction. Keep them as separate public regressions, since their sampled shapes differ.

At width one, admit the sample only when both adjacent scan samples are in the frame and their
luminance difference is below the rule set's critical difference. Leave the width-two gate intact.
Weight a pulse of a single sample by half the detected period in scan samples, rounded down and
at least one. The existing tile threshold and propagation from stripe ends then apply. ADR 0244
records the interpretation and the rejected unweighted trial.

No new temporal plane or motion search is needed. Analysis versions increase for the four
pattern rule sets. Historical footage versions remain recorded facts; final integration must
measure any new recordings rather than relabel old ones.

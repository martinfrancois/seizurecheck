# Design

Collect current pixel movement, pulse history and edge observations once. Complete neighbourhood
sums and motion marks, then read stripe endpoints against immutable completed marks in a second
band pass. Reduce private per-band readings in band order before classifying tiles.

Turns use their observation frame when checking the timestamp-derived cutoff. AGREED describes
the completed current window. Support invalidation still precedes accepting new observations.
The second pass adds no persistent per-pixel buffer and never updates tracks, pending movement,
observations or retained events.

Changing expiry alone fixes the sparse/dense witness but loses the qualified three-second
oscillation. The two-stage prototype fixes the witness and preserves that positive. Existing
following-frame expiry pins require deliberate fixture changes. Exact generated failure spans
must follow event and support timing; original reference expectations remain unchanged.

Qualification includes actual observation-time boundary tests, stopped and replacement controls,
finite-range behavior, existing exposure tests, performance comparison and the ordinary checks.
Previous footage recordings keep their measured versions until an actual rerun.

# Design

`find_edges` in `scan.rs` keeps finding edges as before and now also records, for each edge, the
extreme of the stripe that starts there: its lightest sample when it is light, its darkest when
it is dark. `move_to_the_middle` then walks each edge between two stripes, but not the two that
the frame's edges add. A sample is past the middle when `2v >= a + b` for a rising edge and
`2v <= a + b` for a falling one, with `a` and `b` the extremes on either side. When the sample at
the edge is past the middle, the edge walks back while the sample before it is too; otherwise it
walks forward to the first sample that is. The extreme before lies before the edge and is not
past the middle, and the new extreme lies at or after it and is past it, so the walk stays
between the two and the edges keep their order. Everything after the scan reads the moved edges.

ADR 0207 has the reason, the square-root middle that was measured and not adopted, and the
counts.

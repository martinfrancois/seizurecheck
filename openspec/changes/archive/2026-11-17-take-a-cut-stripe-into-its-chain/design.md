# Design

`write_chains` in `scan.rs` splits a line's edges into chains. It now lets a chain take one
stripe more at each end whatever its width, when the side of a pattern cuts that stripe:

- A chain that starts after another stripe, not at the frame's edge, takes its first stripe when
  that stripe is no wider than the next stripe of its sense, even where the period that holds it
  is outside the tolerance of 3/8.
- Where the next period is outside the tolerance because it is shorter, the chain takes the
  stripe that ends that period as its last, when it is no wider than the one before of its
  sense, and then ends; the next chain starts two edges back as before.

Such a stripe adds its samples to the chain and nothing else: `keep` takes the pairs, the mean
period and evenness from the other stripes, so a sliver does not add half a pair. The frame's
edges keep their own rule, so a margin of surround at the frame's edge counts as before. ADR 0219 has the reason and the counts.

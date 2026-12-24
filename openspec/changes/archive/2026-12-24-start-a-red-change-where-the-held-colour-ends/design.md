# Design

## Context

The count of gradual red changes follows the turning points of each pixel's red share and keeps
the frame at which the current change starts. While a pixel holds a colour, the fast code skips
it. A mark on the pixel says that it holds its turning point. At the next change of the pixel the
start then moves to the frame before.

The mark was written only when the pixel's state changed. When the colour of the turning point
comes back, no field of the state changes but the frame. In the path for pixels whose distance from
the red needs an exact calculation, the mark was then missing, and the start stayed at the first
frame of the hold.

## Decisions

The mark is written whenever the pixel shows its turning point, whether or not the state changed.

Moving the start at every frame of a hold was the alternative. It ends the skipping of unchanged
pixels, which most of the speed comes from.

### How it was found

Comparing the ways of analysis with each other did not show it, because analysing one frame at a
time uses the same fast code. A plain analysis in the tests now follows each pixel by itself and
keeps its runs in a list. It uses no blocks, bits, sharing between rule sets, kept totals or early
exits. The tests hold the transitions, the start of each red change, the runs and the counts
against it, after every frame and after every batch.

Its turning points of the red share come from the scalar code that `red::detect_share_extrema`
already had. Writing them a second time was the alternative. The scalar code is the definition of
the reading, 10-bit video uses it, and it shares nothing with the fast code.

## Risks / Trade-offs

The plain analysis follows neither patterns nor moving flashes, nor the parts of ISO 9241-391
that count without merging. `docs/agents/testing.md` lists what it covers.

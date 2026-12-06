# Proposal

Pin the public behavior for zero MPEG-2 macroblock quantiser updates from
[issue 166](https://github.com/martinfrancois/seizurecheck/issues/166). The existing
helper accepts these updates in three branches; the corrected helper rejects them.
Add deterministic fixtures, decoder and CLI tests, and measured digest rows.
Helper implementation, release pinning and the remaining inventory stay separate.

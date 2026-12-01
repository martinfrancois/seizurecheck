## Decision review

No new decision: the change makes the check keep
[ADR 0304](../../../../docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md),
which refuses an animated PNG without its `IEND` chunk. ADR 0304 now says that the chunk counts
only when it states no data and the file holds all of it, names the clauses of both specifications, and corrects its
statement about cuts inside a frame.

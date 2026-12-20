# Design

Measure the stated display first. Reuse the frame check's selection of rule sets for
each additional display. Run the passes in sequence so the analyzers need no shared
pixel history. Convert a finished analysis to report entries before the next pass.

Combine the field results in display order before joining them to the frames. The single
presentation record can describe both passes only when they saw the same fields and
stopped at the same point. Keep the source transfer tag and apply the stated-display
reading after the join.

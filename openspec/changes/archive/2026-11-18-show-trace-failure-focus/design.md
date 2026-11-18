# Design

## Selection

`Failure.focus` is separate from `window` and `bounds`. The former is the measured WCAG
window; the latter is the union of failing bounds over the span. Neither changes meaning.
When a reported Trace span opens, fill the existing scratch pixel set from the counter's
pixels over the transition-count limit. Reuse `densest_window` with the Trace window scaled
by the viewing condition. It picks the greatest count, ties in row order, and clips its
size to the frame. Both luminance and red failures use their own counter.

Compute focus only after the reporting gate accepts the frame and only for a new span.
`Failure::extend_by` retains that first focus even when a later frame increases the peak area
or adds remote failing pixels. An analysis of a time range selects at its own first reported
failing frame, after the existing look-behind and synchrony processing.

## Output

Report `Failure.focus` is an optional rectangle with x, y, width and height in source pixels.
Schema 2.8 adds it; other rule sets serialize null. CLI mapping passes the same focus to the
still, which continues to show `failure.start`. HTML calls the outline a display focus.
The flash area's whole-frame region, numerator, denominator and limit retain their meaning.

## Cost and compatibility

Only a reported failure's first frame needs the extra integral-image scan. Scratch memory
is reused. No image or per-pixel history is retained for reporting. Existing result digests
continue to cover the verdict, area and span fields. A separate Trace focus digest pins
this descriptive metadata without changing the old hashes or analysis versions.

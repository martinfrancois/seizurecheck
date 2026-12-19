## Approach

Keep one estimate across decoder retries, detailed replay and the field measurement.
Count each pass separately. Reserve part of the remaining estimate for later passes.
For a time range include the frames decoded before it and the trailing margin.
Show elapsed time while waiting for work without a frame count, including report output.
Clear the line before printing the summary. Signal completion only after the writer returns.

## Risks

Workers finish stretches out of order. Count work across workers instead of using the
last frame position. Keep terminal writes separate from analysis and report data.

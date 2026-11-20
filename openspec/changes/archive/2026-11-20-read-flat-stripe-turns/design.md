# Design

Read adjacent exact luminance plateaus on rows and columns. For two boundaries at sample positions b and c, separated by n stripe intervals, the open bounds on pitch are (c − b − 1)/n and (c − b + 1)/n. Intersect those constraints with integer arithmetic. Keep an observed edge history per comparable run. Unknown end stripes and single edges furnish no reading. A recent line reversal supports only the bounded stripes whose own edges moved.

Record the two axis memberships at each pixel. Separate mature local pixels while collecting the existing per-tile statistics. Native component search still includes both sets. Add local pixels to the changing class at each native pair threshold.

The historical 1120×720 stop test distinguishes the original tile spans, the additional moving prefix, and expiry after stopping. The separate true-geometry calculation uses physical stripe indices and observed raster crossings, then native component admission. Its generated coordinates are absent from the estimator.

Read the original photometric samples before any dot-row projection. Preserve the per-pair counts under tile motion alone for the lenient reading. Evaluate the applicable tile counts alongside the combined counts for every reported pattern failure, including combinations with the other area readings. Report the interpretation only when a reported component gains changing pixels at a threshold used by its rule.

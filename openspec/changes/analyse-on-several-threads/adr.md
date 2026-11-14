# Decision review

## Does this change make a lasting decision?

Yes. It decides how the work on a frame splits over threads and how many threads the core and the
command use.

## Decision records of this change

- Added docs/adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md: fixed bands of 16 rows, results
  combined in band order, rayon.
- Added docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md: the
  defaults, `--threads`, and the decoding thread.

## Records in force that this change relies on

- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integer arithmetic,
  so the order of combination is the only way the threads could reach a result.
- docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md: the decoder's own threads.
- docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md: how
  the command's options are parsed.

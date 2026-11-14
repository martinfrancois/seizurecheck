# Tasks

## 1. Bands in the core

- [x] 1.1 Write `every_number_of_threads_gives_the_same_analysis` and the unit tests of the band
      layout, and see them fail to build without `Analyzer::with_threads`
- [x] 1.2 Add rayon, the bands module and `Analyzer::with_threads`, run the conversion,
      photometry and transition detection on bands, and see the tests and both digest tests pass
- [x] 1.3 Record the bands in ADR 0124 and measure 1, 8 and 24 threads in `docs/performance.md`

## 2. The command

- [x] 2.1 Write the command tests for `--threads 1` against `--threads 3` and for refused values,
      and see them fail
- [x] 2.2 Add `--threads` with its default and decode on a thread of its own, and see the tests of
      the command pass
- [x] 2.3 Record the defaults in ADR 0125 and the option in `README.md` and
      `docs/reading-the-output.md` where the options are listed

## Workflow follow-up

- Archive the change in the pull request that implements it.

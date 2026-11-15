# Tasks

## 1. Core

- [x] 1.1 Write the tests of the balanced transitions on generated frames: a flash of the whole
      frame, lights in two groups that are lit in turn, a pan across a texture, new noise, a box
      at the balance limit and past it, a failure at one eighth and just under it, boxes across
      bands on 1, 2, 3 and 16 threads, a time range, a red flash and a scene change. See them
      fail against a measurement that finds nothing
- [x] 1.2 Count the transitions of the flash area per box on the bands of rows, carry the numbers
      with the frame's flash area, add them up in a failure, and see the tests pass
- [x] 1.3 Add the interpretation `motion-counts-as-flashing` to the six rule sets, listed when a
      failure names it

## 2. Report

- [x] 2.1 Write the tests of the field in the JSON, of the refusal on another kind, of the words
      in the HTML report and of the rounding of the share
- [x] 2.2 Add `balanced_transitions` to the model with its check, raise the schema to 2.2, and
      write the paragraph of the HTML report

## 3. Command

- [x] 3.1 Write the tests of the mapping and of a run on lights that are lit in turn and on a
      flash of the whole frame, into JSON, HTML and the summary, and see them fail
- [x] 3.2 Map the numbers and the interpretation a failure names, and print the share on the
      failure's line of the summary

## 4. Measurements, records and docs

- [x] 4.1 Measure the share on the public clips of the reference footage and the time of the
      analysis with and without the change
- [x] 4.2 ADR 0158
- [x] 4.3 `CONTEXT.md`, `docs/README.md`, `docs/reading-the-output.md`,
      `docs/architecture/analysis-model.md`

## Workflow follow-up

- Run `ci/run` on the pull request before it merges.
- Archive the change in the pull request that implements it.

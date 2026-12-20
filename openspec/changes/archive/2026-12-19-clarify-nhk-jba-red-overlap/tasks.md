# Tasks

## 1. Correct the description of the relaxed tier

- [x] 1.1 Specify both failures and no warning when the same pixels exceed both flash limits.
- [x] 1.2 Describe the overlap check in the glossary, analysis model, guides and ADR 0407.
- [x] 1.3 Specify gradual red transitions, expiry during a batch and the BT.709 test alone.

## 2. Check the implementation

- [x] 2.1 Add regression tests for the three cases in 1.3 and identify any discrepancies.
- [x] 2.2 Check each frame's window for overlapping red transitions under either test.
- [x] 2.3 Run the affected tests, including a batch of several planar YCbCr frames.
- [x] 2.4 Run `openspec validate clarify-nhk-jba-red-overlap --strict`.

## Workflow follow-up

Archive the change in this pull request after the focused checks pass. Check the merged
requirements in both capabilities, then run `ci/run` on the archived tree.

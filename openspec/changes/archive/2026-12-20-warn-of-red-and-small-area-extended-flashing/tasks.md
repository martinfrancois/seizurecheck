# Tasks

## 1. Test and implement

- [x] 1.1 Run the timed tests of the warning on red flashes as well as luminance flashes, and add
  tests of a small area over the count limit, and see them fail.
- [x] 1.2 Add the share over the count limit to `ExtendedFlashing`.
- [x] 1.3 Keep one extended-flashing state per kind of flash, ask the red counting stages about
  the runs near the limit, and join the warnings of both kinds.
- [x] 1.4 Measure the area near the limit in the batched paths for red stages and under the
  smaller share.
- [x] 1.5 Record the decision and update the glossary, the docs and the limits page.

## 2. Verify

- [x] 2.1 Run the flash tests and the workspace tests. The real-footage comparison was left to
  hosted CI under the storage limit; no verdict changes.
- [x] 2.2 Validate and archive the change.

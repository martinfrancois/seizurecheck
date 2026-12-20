# Tasks

## 1. Tests first

- [x] 1.1 Command tests in `crates/seizurecheck-cli/tests/reports.rs` on animated PNGs that state
      55,556, 50,994, 45,554 and 33,333, failing before the change
- [x] 1.2 The luminances of the PNG gamma model and the digests of its tables for three values
- [x] 1.3 The decoder's frames of the three fixtures that state 55,556 and of 45,455

## 2. Implementation

- [x] 2.1 `Transfer::PngGamma`, `PngGamma`, `PhotometricModel::PngGamma` and its table
- [x] 2.2 The interpretation of the PNG gamma model in the six rule sets
- [x] 2.3 The decoder's gamma beside the frame's tag and `VideoInfo::png_gamma_tag`
- [x] 2.4 The other displays of a file and their passes in the command
- [x] 2.5 The curve `png_gamma`, `stated_gamma`, the words of the HTML report and the summary,
      schema 1.1
- [x] 2.6 The analysis versions of the six rule sets

## 3. Records

- [x] 3.1 ADR 0441 and the notes in ADR 0346, ADR 0332 and ADR 0433
- [x] 3.2 `CONTEXT.md` and the page of what a pass does not cover
- [x] 3.3 The real-footage results with the new analysis versions

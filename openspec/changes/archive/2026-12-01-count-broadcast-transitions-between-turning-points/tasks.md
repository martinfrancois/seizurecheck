# Tasks

## 1. Evidence and tests first

- [x] 1.1 Measure the reading on the slow flickers, the controls, Trace's media and the real footage (issue 181)
- [x] 1.2 Analyzer: the slow flickers fail the four and pass the Trace proposal, at every frame rate
- [x] 1.3 Analyzer: triangle waves on both sides of three flashes a second, one slow change among fast ones, a slow full swing, and a slow rise before three flashes
- [x] 1.4 Analyzer: gradual red flashes fail the four where they fail WCAG, and NHK/JBA keeps the 66 ms for scene changes
- [x] 1.5 Analyzer: every frame that fails within 66 ms alone still fails, on the slow rise before a burst and the pinned generated videos

## 2. Implementation

- [x] 2.1 Turning points and the gradual red readings for ITU-R, Ofcom, ISO and NHK/JBA, next to the count within 66 ms, and the join of both counts
- [x] 2.2 Per-pixel admission of the gradual red counts under `Admission::All`, and one count for equal area limits
- [x] 2.3 A detection stage for NHK/JBA scene changes with the 66 ms
- [x] 2.4 Raise the analysis versions and refresh the pinned digests; the pinned verdicts stay

## 3. Records and docs

- [x] 3.1 ADR 0325, the narrowing lines in ADRs 0194, 0211 and 0287, and the docs index
- [x] 3.2 The interpretations, their rows in ADR 0165, and the pages that name the 66 ms
- [x] 3.3 The controls of ADR 0287 and the broadcast evidence

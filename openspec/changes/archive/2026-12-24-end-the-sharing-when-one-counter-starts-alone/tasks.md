# Tasks

## 1. Test and implement

- [x] 1.1 Compare the kept histograms with a recount of the runs after every frame, on random clips
  and on clips whose first change only one rule set counts, and see the tests fail.
- [x] 1.2 End the sharing when either counter of a pair starts outside the shared pass.
- [x] 1.3 Compare clips with fewer than nine frames in a second together and alone, and see them
  differ.
- [x] 1.4 End the sharing before either counter unpacks its runs.
- [x] 1.5 Count the balanced transitions of a failure from the shared runs at every width.
- [x] 1.6 Compare each rule set alone with all six together on random clips, from 5 to 240 frames per
  second and with even and uneven times.

## 2. Verify

- [x] 2.1 Run the tests of the batches and the counters.
- [x] 2.2 Check the video that stopped the check, on one thread and on eight.
- [x] 2.3 Validate and archive the change.

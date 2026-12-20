# Tasks

## 1. Test and implement

- [x] 1.1 Generate H.264 fixtures whose pictures state each turn and mirror, an HEVC fixture with a
  hand-written message, and four files that ask for two turns, and pin their digests.
- [x] 1.2 Compare each turned fixture with the picture the `ffmpeg` program 9.0.2 shows for the
  container's matrix that turns the same way.
- [x] 1.3 Read every display matrix of each decoded frame, apply the turn and refuse two turns.
- [x] 1.4 Judge the portrait fixtures whose stream states the turn as the same pictures stored
  upright.
- [x] 1.5 Record the decision, remove the limit and raise the analysis versions.

## 2. Verify

- [x] 2.1 Run the decode, CLI and report tests and the real-footage comparison.
- [x] 2.2 Validate and archive the change.

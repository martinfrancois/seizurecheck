## 1. Test first

- [x] 1.1 Add clips at 100, 120,000/1,001 and 120 frames per second to `generate.sh` and their
  digests.
- [x] 1.2 Test the frame bursts in the core, the rate and every frame time in the decoder, and the
  verdicts of every rule set through the command, and watch the decoder test fail on the Matroska
  and MXF clips at 120,000/1,001.

## 2. Take the rate the codec states

- [x] 2.1 Take the codec's rate where FFmpeg's Matroska or MXF reader approximates it, and record
  the choice in ADR 0446.
- [x] 2.2 Run the decoder, core and command tests, Clippy, the formatting check and the
  specification check.

## 3. Document the rates

- [x] 3.1 Name the rates in `docs/what-it-reads.md` and the README, and record the memory and time
  of an analysis at 120 frames per second in `docs/performance.md`.

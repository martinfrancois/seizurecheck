# Proposal

## Why

The fuzzer found an AVIF sequence of three frames that last 92 µs together. seizurecheck repeated it
about 54,000 times to fill the 5 s loop tail, where Chromium, Firefox and Safari show each of its
frames for 100 ms. A GIF of 10 ms frames was analysed at 100 frames per second, which no browser
shows.

Issue: [A looping animated image with frames microseconds long takes minutes to
decode](https://github.com/martinfrancois/seizurecheck/issues/225).

## What Changes

- A frame delay that all three browsers show for 100 ms is analysed for 100 ms: under 11 ms in a
  GIF, an APNG or an animated WebP, at most 10 ms in an AVIF sequence. A delay of 0 lasts 100 ms
  in a GIF, an APNG or an animated WebP; FFmpeg's APNG reader gave it 1/15 s before.
- A loop whose tail would take more than 1,000 passes is refused.
- The report lists an interpretation with the number of delays that were 0 or lengthened.
- Every rule set's analysis version goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: short frame delays of an animated image, the bound on passes, and a zero APNG delay.
- `command-line`: the interpretation that names the delays shown for 100 ms.

## Impact

- `crates/seizurecheck-decode/src/shown_delays.rs`, `video_file.rs`, `apng.rs`, `plays.rs`,
  `ffi/mod.rs`, `error.rs`, `info.rs`, `timing.rs`
- `crates/seizurecheck-cli/src/decoder.rs`
- The analysis versions in `crates/seizurecheck-core/src/rule_set/`
- Fixtures `*-delays-of-*`
- ADR 0224, ADR 0078, ADR 0170, `docs/README.md`, `CONTEXT.md`,
  `docs/what-a-pass-does-not-cover.md`

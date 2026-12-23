# The clips of the self-test

`seizurecheck --self-test` checks these clips. They are built into the program.
`src/self_test/clips.rs` lists them with their expected verdicts, and
[ADR 0551](../../../docs/adr/0551-the-self-test-runs-the-program-on-encoded-reference-clips.md)
says why they are encoded files.

## Where they come from

- `<set>-<test>.mp4` shows a video of the
  [Trace Center's test media](https://github.com/traceRERC/pse-test-media), rendered from the
  definitions in `crates/seizurecheck-testgen/vendor/pse-test-media/` at the commit its README
  names. Copyright (c) 2025, TRACE RERC, under the BSD 3-Clause License in
  `LICENSE-pse-test-media`. The expected verdicts are those of Trace's lists.
- `pattern-<id>.mp4` shows a test of the pattern set in
  `docs/research/data/pattern-synthetic-set.json`, which is seizurecheck's own, under the
  repository's licence. The expected verdicts are those of the set.

## How they were chosen

- Each of the six rule sets has a clip that passes and one that fails.
- Most clips lie just inside or just over one limit: the number of flashes, the area, the change of
  the luminance, the luminance of the darker image, the saturation, the change of the chromaticity,
  the number of stripe pairs, their area and their contrast. So a small error shows.
- Not every rule set has a clip for each limit. WCAG 2.3.1 has clips for the number and the area of
  luminance flashes only, because Trace's lists have no red flash for it. NHK/JBA has stripes only,
  because no published list gives verdicts on flashes for it.
- Each has the verdict its source lists. The videos on which seizurecheck and Trace's lists disagree
  are in
  [the list of disagreements](../../../docs/reference-set/trace-disagreements.md), and none is here.
- Three clips store Y'CbCr with the BT.709 matrix, as most video does, so the conversion of the
  colours is tested too: two in 4:2:0 and one, a red flash barely over the limit on the area, in
  4:4:4, because 4:2:0 mixes the colours along its edge. The others are lossless RGB.

## Regenerate them

```sh
crates/seizurecheck-cli/self-test/generate.sh
```

It needs podman or docker. To add or change a clip, edit the list in the script and the one in
`src/self_test/clips.rs`, and run it. The tests in `src/self_test/tests.rs` fail when the lists
differ, when an expected verdict is not the one of its source, and when a frame of a clip is not the
rendered original.

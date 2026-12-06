# The 66 ms of a transition start at the first frame that shows the change

## Why

A flicker with one blended frame on each side passes all six rule sets whatever its swing: at 30
frames per second, the sRGB greys 0, 77, 110, 77 in turn flash 7.5 times a second with a swing of
31 cd/m2 and pass, while the same swing as a square wave fails
([issue 165](https://github.com/martinfrancois/seizurecheck/issues/165)). Frame blending in a
standards conversion, motion blur and a strobe sampled off its phase all have that shape. The
cause is how the 66 ms of ADR 0043 are measured: from the last frame at the old level, which at 30
frames per second leaves room for one step only. The source of the 66 ms measures them from the
first frame that shows the change, and counts a change over two frames at 24, 25 and 30 frames
per second.

## What Changes

- **BREAKING** A change counts as a transition when it reaches the critical difference at most
  66 ms after the first frame that shows it. The earlier samples a frame is compared with are the
  frames at most 66 ms old and the frame they replaced on screen. A change can take two frames at
  24 to 30 frames per second, four at 50 and 60 and eight at 120, where it could take one, three
  and seven.
- The same holds for red transitions and for the strength of a scene change, which use the same
  earlier samples.
- The rule that the frame before is always compared becomes a case of the new rule and stops
  being an interpretation of its own. The identifier `consecutive-frames-are-always-compared`
  leaves the reports.
- Twelve of Trace's expectations that were met are listed as not met: eight videos with a rise or
  a fall over two frames whose steps are each just under the critical difference, and four with a
  red change over two frames. The agreement becomes 131 of 138 for ITU-R BT.1702-3, Ofcom and ISO
  9241-391 each, and 166 of 176 for the Trace Center 2024 proposal. WCAG 2.3.1 stays at 48 of 52.
  Four more videos of the combined sets keep their listed verdict and now fail for red as well
  as for luminance.
- The analysis version of every rule set rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: when a luminance transition, a red transition and a scene change are found,
  the agreement with Trace's lists, and the requirement on the frame before, which is removed.

## Impact

- `seizurecheck-core`: the frames a detection stage reaches (in `analysis.rs`), the
  interpretations of the six rule sets, the analysis versions.
- Reports: the reading of `transition-within-66-ms` is worded anew, and
  `consecutive-frames-are-always-compared` is no longer listed.
- Verdicts: videos with changes over two frames at 24 to 30 frames per second, or over four at 50
  and 60, can fail where they passed. A video can also pass where it failed, when such a change
  now starts the run that the first change of a later burst continues. The pinned results of
  Trace's media, of generated content and of the real footage are recorded again.
- Cost: one more frame of each photometric model is kept, 21 to 31 MiB at 1920 by 1080, and the
  analysis takes up to 6% more instructions per frame.
- Docs: ADR 0194, which supersedes ADR 0043 and ADR 0064; the analysis model; the pages of the
  six rule sets; the page of what a pass does not cover; the Trace media page.

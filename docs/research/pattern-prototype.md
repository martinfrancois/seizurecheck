# Pattern prototype

Measured on 2026-11-14, before any pattern code existed in `seizurecheck-core`. A throwaway
prototype of the [pattern model](../architecture/pattern-model.md) ran over generated videos and
over the clips of harmless footage in the reference media repository. This page holds what it
measured: the candidate values that were tried, the results per clip, the cost, and the
definition of every generated test. The prototype itself is not in the repository. The pattern
model defines everything it did.

How it was run: Python 3.13.16, NumPy 2.5.4, Numba 0.68.1. The scan is integer
code compiled by Numba. The stages after it are array code. Clips were decoded with FFmpeg to
8-bit RGB. Luminance came from the sRGB table for RGB sources and from BT.1886 for Y'CbCr
sources, both with white at 200 cd/m2, with the luminance weights of the analysis model. Ofcom's
table model for SDR video was not run. Every number on this page is for the default viewing
condition unless a test states one.

Every figure on this page was measured on that prototype, which no longer exists, so none of them
can be run again. What holds today: the four tests
`every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_<n>` in
`crates/seizurecheck-core/tests/pattern/synthetic.rs` run every test of the synthetic set through
`seizurecheck-core` and check its expected verdicts,
[real-footage-results.toml](../reference-set/real-footage-results.toml) pins the verdicts of the
reference clips, and [Performance](../performance.md) has the cost of the pattern check in Rust.

The prototype missed `dots-square-turned-12`. The current detector finds those rows and the
synthetic set now expects four failures. [ADR 0237](../adr/0237-follow-the-rows-of-a-turned-dot-lattice.md)

## Results in short

- 118 generated tests, each with an expected verdict per rule set: 118 right.
- 24 reference clips: 23 decoded, and all 23 pass ITU-R, Ofcom, ISO and
  NHK/JBA. FFmpeg could not decode `simple-animated-clock.webp`.
- The largest pattern in any sampled frame of a clip is 1.17% of the frame. The nearest
  limit is 25%.
- No public pattern test video exists, so the expected verdicts of the generated tests are
  seizurecheck's own. They show that the method does what the design says. They cannot show that
  the design is what the standards' authors meant.

## Regularity tolerance

The scan joins edges into a chain while neighbouring periods differ by at most `r / 8` of the
longer one. No source gives a value
([ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). The clips were
sampled at every fourth frame, and at every eighth above 4 megapixels, and each sampled frame
was scanned on its own, without the time on screen. A full run analyses every frame with the
whole model.

| Tolerance | Largest pattern in a sampled frame | Largest counted share of a sampled frame | Clip | Noise, text and irregular-bar tests that fail | Clips that fail in a full run |
| --- | --- | --- | --- | --- | --- |
| 1/8 | 0.77% | 0.77% | `tears-of-steel-street-pan.mov` | none | not run |
| 2/8 | 0.91% | 1.07% | `arctic-ice-graphics-50fps.webm` | none | not run |
| 3/8 | 1.17% | 2.41% | `tears-of-steel-street-pan.mov` | none | none of 23 |
| 4/8 | 10.79% | 18.18% | `tears-of-steel-bridge-daylight.mov` | `bars-unlike-widths`, `noise-cell-8`, `noise-cell-16` | none of 6 |
| 5/8 | 45.12% | 51.38% | `sea-waves-pier.webm` | `bars-unlike-widths`, `noise-cell-2`, `noise-cell-4`, `noise-live-cell-4`, `text-page-30`, `text-page-30-dark-on-light`, `text-page-60`, `text-page-60-dark-on-light` | `sea-waves-pier.webm`, of 6 |

Verdicts change between 3/8 and 4/8, where the first negatives of the synthetic set fail. A
wider tolerance finds more patterns and is the stricter value, so the strictest one that gets
every video right is 3/8 (step 3 of the four-step procedure). The first clip fails at 5/8, the
sea. The synthetic column is not monotone: at 5/8 the checkerboard rule drops the coarse noise
that fails at 4/8.

Two pairs of tests pin the tolerance: periods that alternate between 20 and 32 pixels differ by
exactly 3/8 of the longer and count, and 20 and 33 pixels do not.

## Coherence, checkerboard and tile candidates

Each variant ran over the 90 tests of the synthetic set that have no motion layer, at
a tolerance of 3/8. The column counts the tests whose verdict differs from the design's. The
last column is from the sampled frames of the clips, for the variants that were run there.

| Variant | Tests whose verdict changes | Which | Largest pattern in a sampled frame of the clips |
| --- | --- | --- | --- |
| as designed: coherence 7/10, checkerboard shares 1/2 | 0 | none | 1.17% in `tears-of-steel-street-pan.mov` |
| no coherence rule | 8 | `checker-3`, `noise-cell-2`, `noise-cell-4`, `noise-cell-8`, `noise-cell-16`, `noise-grey-cell-12`, `noise-live`, `noise-live-cell-4` | 14.43% in `sea-waves-pier.webm` |
| coherence 5/10 | 3 | `checker-3`, `noise-grey-cell-12`, `noise-live-cell-4` | not run |
| coherence 6/10 | 1 | `noise-grey-cell-12` | not run |
| coherence 8/10 | 0 | none | not run |
| coherence 9/10 | 5 | `angle-30-period-5`, `dots-square-10-of-20`, `dots-hex-10-of-20`, `dots-rows-12-by-30`, `dots-square-45` | not run |
| no checkerboard rule | 8 | `dots-square-16-of-20`, `grid-3-of-24`, `checker-8`, `checker-20`, `checker-60`, `checker-73`, `checker-diamond-20`, `noise-grey-cell-12` | 1.22% in `tears-of-steel-street-pan.mov` |
| checkerboard shares 1/4 | 2 | `dots-square-10-of-20`, `dots-square-45` | not run |
| checkerboard shares 3/4 | 3 | `dots-square-16-of-20`, `grid-3-of-24`, `noise-grey-cell-12` | not run |
| checkerboard period tolerance 1/8 | 2 | `grid-3-of-24`, `noise-grey-cell-12` | not run |
| checkerboard period tolerance 1/2 | 1 | `dots-hex-10-of-20` | not run |
| tiles of 8 pixels at 1920 x 1080 | 0 | none | not run |
| tiles of 32 pixels at 1920 x 1080 | 1 | `noise-grey-cell-12` | not run |

A lower coherence share drops fewer tiles and so finds more patterns. 7/10 is the lowest tenth
that changes no verdict
([ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). The checkerboard
values are in [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) and the tile size in
[ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md).

## Motion constants

Each variant ran over 20 motion tests of the synthetic set: every test with a motion
layer except those whose pattern is under both area limits whatever its class. One constant
changes per row
([ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md)). "Moved" is the share of
a tile's pattern pixels that must flip within the window for flow or change. "Sided" is the
share of the flips that must have a side in the main direction, "against" the flips against the
main direction as a share of those with it, and "deep" the share of all flips that may be deep.

| Variant | Tests whose verdict changes | Which |
| --- | --- | --- |
| as designed: moved 1/2, sided 1/4, against 1/4 of with, deep 1/4, window 0.5 s | 0 | none |
| moved 1/4 | 1 | `drift-coarse-half-period-per-second` |
| moved 1/1 | 2 | `drift-1-period-per-second`, `drift-thin-lines-slow` |
| sided 1/8 | 0 | none |
| sided 1/2 | 2 | `drift-thin-lines`, `drift-thin-lines-slow` |
| against 1/8 of with | 0 | none |
| against 1/2 of with | 0 | none |
| deep 1/8 | 1 | `drift-4-of-20-per-frame` |
| deep 1/2 | 1 | `drift-5-of-20-per-frame` |
| window 0.25 s | 3 | `drift-1-period-per-second`, `drift-thin-lines-slow`, `drift-coarse-1-period-per-second` |
| window 1 s | 0 | none |
| every flip has a side, also from the narrower stripe | 1 | `drift-thin-lines` |

The generated tests are seizurecheck's own, so this table shows which constants the tests pin. It
cannot show that a value is right for real footage.

### The fast end of flow at seven frame rates

The two tests that define the fast end are a drift of 4 and of 5 pixels a frame at a period of
20 pixels, over the whole frame. Both ran at seven frame rates with the same number of frames
and the tolerance of 3/8. "Changing" is the share of the frame's pixels that are pattern pixels
in changing tiles. The first counted frame is the first at which the pattern has been on screen
for 0.5 s.

| Frames per second | Periods of drift in 0.5 s | 4 pixels a frame | Changing at the first counted frame | Changing at later frames | 5 pixels a frame |
| --- | --- | --- | --- | --- | --- |
| 20 | 2 | pass | 20.0% | 0.0% | fail, 100.0% changing |
| 24 | 2.4 | pass | 20.0% | 19.2% to 20.0% | fail, 100.0% changing |
| 25 | 2.5 | pass | 20.0% | 19.2% to 20.0% | fail, 100.0% changing |
| 30 | 3 | pass | 20.0% | 0.0% | fail, 100.0% changing |
| 48 | 4.8 | pass | 21.6% | 20.7% to 21.7% | fail, 100.0% changing |
| 50 | 5 | pass | 21.7% | 1.6% to 1.7% | fail, 100.0% changing |
| 60 | 6 | pass | 21.7% | 1.6% to 1.7% | fail, 100.0% changing |

The drift of 4 pixels passes at every rate, and the drift of 5 fails at every rate. At 20, 30,
50 and 60 frames per second the drift covers a whole number of periods in 0.5 s, and the
changing share falls under 2% after the first counted frame. At 24, 25 and 48 it stays at
about a fifth of the frame. The largest share at any rate is 21.7%, under the 25% limit.

## Square arrangements and the checkerboard rule

One frame each at 1920 x 1080, light on black, tolerance 3/8. "Dots 6 of 20" are dots 6 pixels
wide every 20 pixels in a square arrangement, and "grid 3 of 24" is a grid of lines 3 pixels
wide every 24 pixels. Bricks are given as length x height with the width of the joint.
"Counted" is the share of the frame in pattern pixels with 6 or more pairs, and "largest
pattern" the largest connected one. A stationary pattern fails above 40%.

| Picture | Chains of 6 pairs | In two-directional tiles | Counted | Largest pattern |
| --- | --- | --- | --- | --- |
| round dots 6 of 20 | 94.9% | 0.0% | 94.2% | 94.2% |
| square dots 6 of 20 | 99.7% | 0.0% | 99.5% | 99.5% |
| round dots 8 of 20 | 99.5% | 0.0% | 99.0% | 99.0% |
| square dots 8 of 20 | 100.0% | 0.0% | 100.0% | 100.0% |
| round dots 10 of 20 | 100.0% | 0.0% | 99.9% | 99.9% |
| square dots 10 of 20 | 100.0% | 0.0% | 100.0% | 100.0% |
| round dots 12 of 20 | 100.0% | 16.0% | 84.0% | 84.0% |
| square dots 12 of 20 | 100.0% | 16.0% | 84.0% | 84.0% |
| round dots 13 of 20 | 100.0% | 16.0% | 84.0% | 84.0% |
| square dots 13 of 20 | 100.0% | 16.0% | 84.0% | 84.0% |
| round dots 14 of 20 | 100.0% | 63.9% | 36.1% | 0.1% |
| square dots 14 of 20 | 100.0% | 20.4% | 58.5% | 18.2% |
| round dots 15 of 20 | 100.0% | 63.9% | 36.0% | 0.1% |
| square dots 15 of 20 | 100.0% | 20.4% | 58.5% | 18.2% |
| round dots 16 of 20 | 100.0% | 99.9% | 0.1% | 0.0% |
| square dots 16 of 20 | 100.0% | 40.2% | 55.5% | 1.4% |
| round dots 18 of 20 | 100.0% | 99.9% | 0.1% | 0.0% |
| square dots 18 of 20 | 100.0% | 93.1% | 6.8% | 2.9% |
| grid 3 of 24 | 100.0% | 64.6% | 35.2% | 4.6% |
| grid 6 of 24 | 100.0% | 0.0% | 99.9% | 99.9% |
| grid 12 of 24 | 100.0% | 11.3% | 88.7% | 88.7% |
| grid 3 of 48 | 100.0% | 42.7% | 57.3% | 5.9% |
| grid 6 of 48 | 100.0% | 42.7% | 57.3% | 5.9% |
| grid 2 of 12 | 100.0% | 0.0% | 0.1% | 0.0% |
| grid 4 of 16 | 100.0% | 0.0% | 0.2% | 0.1% |
| grid 10 of 40 | 100.0% | 15.6% | 84.4% | 84.4% |
| grid 8 of 60 | 100.0% | 38.5% | 61.5% | 54.0% |
| checkerboard 4 px turned 0 degrees | 100.0% | 100.0% | 0.0% | 0.0% |
| checkerboard 4 px turned 10 degrees | 96.2% | 65.0% | 0.8% | 0.0% |
| checkerboard 4 px turned 20 degrees | 13.4% | 4.5% | 0.0% | 0.0% |
| checkerboard 4 px turned 30 degrees | 61.6% | 59.9% | 0.0% | 0.0% |
| checkerboard 8 px turned 0 degrees | 100.0% | 100.0% | 0.0% | 0.0% |
| checkerboard 8 px turned 10 degrees | 91.9% | 90.7% | 0.0% | 0.0% |
| checkerboard 8 px turned 20 degrees | 24.7% | 24.3% | 0.0% | 0.0% |
| checkerboard 8 px turned 30 degrees | 13.7% | 13.6% | 0.0% | 0.0% |
| checkerboard 20 px turned 0 degrees | 100.0% | 100.0% | 0.0% | 0.0% |
| checkerboard 20 px turned 10 degrees | 98.9% | 97.2% | 0.0% | 0.0% |
| checkerboard 20 px turned 20 degrees | 0.6% | 0.6% | 0.0% | 0.0% |
| checkerboard 20 px turned 30 degrees | 17.7% | 17.6% | 0.0% | 0.0% |
| checkerboard 40 px turned 0 degrees | 100.0% | 99.8% | 0.2% | 0.1% |
| checkerboard 40 px turned 10 degrees | 98.3% | 94.3% | 2.1% | 0.1% |
| checkerboard 40 px turned 20 degrees | 0.3% | 0.3% | 0.0% | 0.0% |
| checkerboard 40 px turned 30 degrees | 3.7% | 3.6% | 0.0% | 0.0% |
| bricks 60 x 24 joint 3 | 100.0% | 0.0% | 100.0% | 100.0% |
| bricks 30 x 30 joint 3 | 100.0% | 38.7% | 61.3% | 53.1% |
| bricks 48 x 16 joint 4 | 100.0% | 0.0% | 100.0% | 100.0% |

## Band

The same sampled frames with the band of NHK's detector of 1998, 0.5 to 4 cycles per degree, in
place of 0.41 to 18.5
([ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)). The largest
pattern is 1.17% with the wide band and 1.07% with the narrow one. No clip comes
near a limit with either, so no verdict changes.

| Clip | Largest pattern, 0.41 to 18.5 cycles per degree | Largest pattern, 0.5 to 4 cycles per degree |
| --- | --- | --- |
| `arctic-ice-graphics-50fps.webm` | 1.07% | 1.07% |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 0.84% | 0.69% |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 0.57% | 0.57% |
| `big-buck-bunny-forest-2160p60.mp4` | 0.17% | 0.18% |
| `big-buck-bunny-meadow-1080p60.mp4` | 0.28% | 0.20% |
| `bird-720p.webm` | 0.04% | 0.01% |
| `bouncing-beach-ball.png` | 0.00% | 0.00% |
| `car-park-portrait-25fps.mpg` | 0.69% | 0.69% |
| `cosmos-laundromat-4k-10bit.mp4` | 0.41% | 0.41% |
| `dog-cart-1947-4x3.mpg` | 0.33% | 0.12% |
| `fence-line-prairie.webm` | 0.04% | 0.04% |
| `iss-lab-interlaced-sd.mpg` | 0.11% | 0.11% |
| `jwst-structure.gif` | 0.02% | 0.02% |
| `lucy-dinkinesh-approach-10fps.mp4` | 0.00% | 0.00% |
| `lucy-dinkinesh-approach.avif` | 0.00% | 0.00% |
| `lucy-spacecraft-portrait.mp4` | 0.22% | 0.00% |
| `sea-waves-pier.webm` | 0.77% | 0.76% |
| `sintel-cave-dark.mkv` | 0.00% | 0.00% |
| `sintel-credits-slow-fade.mkv` | 0.15% | 0.15% |
| `tears-of-steel-bridge-daylight.mov` | 1.00% | 0.99% |
| `tears-of-steel-credits-crawl.mov` | 0.49% | 0.49% |
| `tears-of-steel-dark-interior.mov` | 0.13% | 0.13% |
| `tears-of-steel-street-pan.mov` | 1.17% | 0.86% |

## Reference clips

Full runs at a tolerance of 3/8, every frame, two detectors: the critical difference of ITU-R,
Ofcom and ISO, and that of NHK/JBA for SDR content. The table shows the larger value of the
two. "Chains of 6 pairs" is before the band, coherence and checkerboard tests. The last two
columns are the areas the verdict uses: the largest `S + Cs` of one pattern, which meets the
40% limit, and the largest `C`, which meets the 25% limit.

| Clip | Frame | Frames per second | Frames | Verdict under the four rule sets | Chains of 6 pairs, largest share of a frame | Counted, largest share | Largest area against the 40% limit | Largest area against the 25% limit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `arctic-ice-graphics-50fps.webm` | 1280 x 720 | 50 | 400 | pass | 4.11% | 2.01% | 0.96% | 0.05% |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 1920 x 1080 | 30 | 242 | pass | 2.44% | 1.44% | 0.25% | 0.25% |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 1920 x 1080 | 30 | 242 | pass | 7.89% | 1.81% | 0.38% | 0.38% |
| `big-buck-bunny-forest-2160p60.mp4` | 3840 x 2160 | 60 | 386 | pass | 5.28% | 0.66% | 0.15% | 0.06% |
| `big-buck-bunny-meadow-1080p60.mp4` | 1920 x 1080 | 60 | 482 | pass | 2.32% | 0.71% | 0.10% | 0.10% |
| `bird-720p.webm` | 1280 x 720 | 30000/1001 | 255 | pass | 1.49% | 0.10% | 0.04% | 0.04% |
| `bouncing-beach-ball.png` | 100 x 100 | 40/3 | 20 | pass | 0.00% | 0.00% | 0.00% | 0.00% |
| `car-park-portrait-25fps.mpg` | 720 x 1280 | 25 | 130 | pass | 2.13% | 0.69% | 0.29% | 0.27% |
| `cosmos-laundromat-4k-10bit.mp4` | 4096 x 2160 | 24 | 204 | pass | 2.02% | 1.51% | 0.10% | 0.10% |
| `dog-cart-1947-4x3.mpg` | 352 x 240 | 30000/1001 | 127 | pass | 7.03% | 0.79% | 0.03% | 0.03% |
| `fence-line-prairie.webm` | 1920 x 1080 | 30000/1001 | 180 | pass | 3.62% | 0.22% | 0.04% | 0.04% |
| `iss-lab-interlaced-sd.mpg` | 720 x 512 | 30000/1001 | 120 | pass | 9.26% | 0.41% | 0.12% | 0.12% |
| `jwst-structure.gif` | 500 x 332 | 4 | 40 | pass | 7.24% | 0.10% | 0.00% | 0.00% |
| `lucy-dinkinesh-approach-10fps.mp4` | 1600 x 700 | 10 | 98 | pass | 0.21% | 0.00% | 0.00% | 0.00% |
| `lucy-dinkinesh-approach.avif` | 1600 x 700 | 10 | 80 | pass | 0.00% | 0.00% | 0.00% | 0.00% |
| `lucy-spacecraft-portrait.mp4` | 1080 x 1920 | 30 | 241 | pass | 3.26% | 0.31% | 0.03% | 0.03% |
| `sea-waves-pier.webm` | 1920 x 1080 | 30 | 179 | pass | 14.50% | 3.44% | 0.24% | 0.24% |
| `sintel-cave-dark.mkv` | 1280 x 544 | 24 | 194 | pass | 0.08% | 0.00% | 0.00% | 0.00% |
| `sintel-credits-slow-fade.mkv` | 1280 x 544 | 24 | 194 | pass | 2.20% | 0.55% | 0.14% | 0.14% |
| `tears-of-steel-bridge-daylight.mov` | 1280 x 534 | 24 | 193 | pass | 11.88% | 3.96% | 0.72% | 0.50% |
| `tears-of-steel-credits-crawl.mov` | 1280 x 534 | 24 | 193 | pass | 14.66% | 2.06% | 0.18% | 0.18% |
| `tears-of-steel-dark-interior.mov` | 1280 x 534 | 24 | 193 | pass | 1.34% | 0.28% | 0.06% | 0.06% |
| `tears-of-steel-street-pan.mov` | 1280 x 534 | 24 | 193 | pass | 9.63% | 2.46% | 0.24% | 0.24% |

Full runs at 4/8 and 5/8 covered 6 clips, among them the three with the largest patterns in
the sampled frames, and the detector of ITU-R, Ofcom and ISO only. Clips that fail at 4/8:
none. At 5/8: `sea-waves-pier.webm`, under ITU-R, Ofcom and ISO.

| Clip | Largest `S + Cs` at 3/8 | at 4/8 | at 5/8 | Largest `C` at 3/8 | at 4/8 | at 5/8 |
| --- | --- | --- | --- | --- | --- | --- |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 0.34% | 3.17% | 16.94% | 0.34% | 0.56% | 1.93% |
| `car-park-portrait-25fps.mpg` | 0.29% | 1.28% | 4.14% | 0.26% | 1.28% | 4.13% |
| `fence-line-prairie.webm` | 0.04% | 0.58% | 1.96% | 0.04% | 0.23% | 0.46% |
| `sea-waves-pier.webm` | 0.24% | 9.56% | 40.28% | 0.24% | 9.56% | 40.27% |
| `tears-of-steel-bridge-daylight.mov` | 0.72% | 9.25% | 18.42% | 0.50% | 3.16% | 4.40% |
| `tears-of-steel-street-pan.mov` | 0.24% | 1.63% | 13.83% | 0.24% | 1.63% | 13.83% |

## Cost

One thread of a machine that ran other work at the time
(Intel Core Ultra 9 285), median of 7 runs, one detector, tolerance 3/8. The scan is
compiled integer code and does the work per sample that the Rust code will do. The total of
the four directions includes the allocation of the maps, which the columns per direction leave
out. The frame map is array code in NumPy that makes many passes over whole arrays. "Whole
prototype" is one frame through every stage for one detector: scan, frame map, time on screen,
motion and areas, the median of 5 frames. The last two columns say what the prototype costs and
little about Rust, where the stages after the scan are one more pass over the maps.

| Frame | Scan H | Scan V | Scan D1 | Scan D2 | Scan, four directions | Frame map in NumPy | Whole prototype | Counted share |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| uniform grey | 3 ms | 6 ms | 13 ms | 10 ms | 22 ms | 136 ms | 249 ms | 0.0% |
| stripes, period 20 px | 8 ms | 5 ms | 29 ms | 28 ms | 72 ms | 127 ms | 275 ms | 100.0% |
| stripes at 30 degrees, period 5 px | 10 ms | 15 ms | 20 ms | 15 ms | 68 ms | 121 ms | 286 ms | 100.0% |
| checkerboard, 8 px | 8 ms | 15 ms | 17 ms | 17 ms | 61 ms | 122 ms | 282 ms | 0.0% |
| binary noise per pixel | 25 ms | 29 ms | 31 ms | 31 ms | 124 ms | 134 ms | 348 ms | 0.0% |
| text-like blocks | 7 ms | 14 ms | 17 ms | 16 ms | 64 ms | 127 ms | 274 ms | 5.0% |
| frame 120 of big-buck-bunny-meadow-1080p60.mp4 | 5 ms | 8 ms | 8 ms | 7 ms | 33 ms | 114 ms | 243 ms | 0.1% |
| frame 60 of fence-line-prairie.webm | 7 ms | 14 ms | 13 ms | 13 ms | 55 ms | 116 ms | 275 ms | 0.0% |
| frame 60 of sea-waves-pier.webm | 5 ms | 15 ms | 26 ms | 22 ms | 71 ms | 112 ms | 285 ms | 1.2% |

Frames of other sizes:

| Frame | Size | Scan, four directions |
| --- | --- | --- |
| frame 60 of tears-of-steel-street-pan.mov | 1280 x 534 | 17 ms |

## The synthetic set

The set is in [`pattern-synthetic-set.json`](data/pattern-synthetic-set.json). The table gives,
per test, the expected verdict and the two areas of one pattern that the prototype measured
under ITU-R, as shares of the frame: `S + Cs`, which fails above 40% and holds the stationary
and the changing tiles, and `C`, the changing tiles, which fails above 25%. "pass" and "fail"
alone mean all four rule sets.

| Test | What it shows | Expected | `S + Cs` | `C` | Notes |
| --- | --- | --- | --- | --- | --- |
| `pairs-5` | 5 light stripes on black, 50.0% of the frame | pass | 0.00% | 0.00% |  |
| `pairs-6` | 6 light stripes, 50.9% | ITU-R fail, Ofcom fail, ISO pass, NHK/JBA fail | 51.16% | 0.00% |  |
| `pairs-8` | 8 light stripes, 52.1% | ITU-R fail, Ofcom fail, ISO pass, NHK/JBA fail | 52.17% | 0.00% |  |
| `pairs-9` | 9 light stripes, 51.9% | fail | 52.04% | 0.00% |  |
| `pairs-5-dark-on-white` | 5 dark stripes on white | pass | 0.00% | 0.00% |  |
| `pairs-6-dark-on-white` | 6 dark stripes on white | ITU-R fail, Ofcom fail, ISO pass, NHK/JBA fail | 51.16% | 0.00% |  |
| `pairs-6-from-frame-edge` | 6 light stripes, the first at the left edge of the frame, 41.3% up to the last falling edge | ITU-R fail, Ofcom fail, ISO pass, NHK/JBA fail | 41.25% | 0.00% | the frame's edge ends the first stripe |
| `pairs-5-from-frame-edge` | 5 light stripes, the first at the left edge of the frame | pass | 0.00% | 0.00% |  |
| `pairs-6-to-frame-edge` | 6 light stripes, the last cut to 59 px by the right edge of the frame, 40.6% | ITU-R fail, Ofcom fail, ISO pass, NHK/JBA fail | 40.57% | 0.00% | the frame's edge ends the last stripe |
| `area-stationary-40.00` | vertical stripes, 1024 x 810 = exactly 40% | pass | 40.00% | 0.00% |  |
| `area-stationary-40.04` | 1025 x 810 = 40.04% | fail | 40.04% | 0.00% |  |
| `area-changing-25.00` | contrast reversal every 8 frames, 648 x 800 = exactly 25% | pass | 25.00% | 25.00% |  |
| `area-changing-25.04` | 649 x 800 = 25.04% | fail | 25.04% | 25.04% |  |
| `iso-changing-6-pairs` | 6 pairs reversing over 50.9%: changing needs more than 5 pairs under every rule set | fail | 43.68% | 43.54% |  |
| `changing-5-pairs` | 5 pairs reversing over 50% | pass | 0.00% | 0.00% |  |
| `contrast-19.998` | greys 32 and 95: 2.889 and 22.887 cd/m2 | pass | 0.00% | 0.00% |  |
| `contrast-20.002` | greys 161 and 180: 71.280 and 91.282 cd/m2 | fail | 100.00% | 0.00% |  |
| `dark-159.82` | greys 231 and 255: darker stripe 159.82 cd/m2 | fail | 100.00% | 0.00% |  |
| `dark-161.39` | greys 232 and 255: darker stripe 161.39 cd/m2, no limit on the darker stripe under NHK/JBA for SDR | ITU-R pass, Ofcom pass, ISO pass, NHK/JBA fail | 0.00% | 0.00% |  |
| `sine-full` | sine profile, period 20 | fail | 100.00% | 0.00% |  |
| `band-period-3` | period 3 px = 18.8 cycles per degree from 3 picture heights, the nearest default distance | fail | 0.00% | 0.00% | by default the fine limit is taken from 3 picture heights and widened for the rounding of the period; the prototype took it from 3.2, where the period is 20.1 cycles per degree |
| `band-period-4` | period 4 px = 14.1 cycles per degree | fail | 100.00% | 0.00% |  |
| `band-period-23-over-7` | runs of 2 and 1 px five times, then 2 and 2 px twice: mean period 23/7 px = 17.2 cycles per degree | fail | 100.00% | 0.00% | a mean period between two sixteenths of a pixel counts when its upper end is inside the band |
| `band-period-147` | period 147 px = 0.385 cycles per degree from 3 picture heights, the nearest default distance | fail | 99.53% | 0.00% |  |
| `band-period-159` | period 159 px = 0.379 cycles per degree from 3.2 picture heights and 1.07 from 9, the farthest default distance | fail | 99.38% | 0.00% | by default the coarse limit is taken from 9 picture heights; the prototype took it from 3.2 and widened it by 277/256 to 159.2 px |
| `band-period-160` | period 160 px = 0.377 cycles per degree from 3.2 picture heights and 1.06 from 9: past the coarse limit of 3.2 picture heights, inside the default's | fail | 0.00% | 0.00% | by default the coarse limit is taken from 9 picture heights ([ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)); the prototype took it from 3.2, measured no pattern and expected a pass |
| `viewing-6.4h-period-6` | period 6 px seen from 6.4 picture heights = 20.1 cycles per degree | pass | 0.00% | 0.00% | stated viewing condition |
| `viewing-6.4h-period-8` | period 8 px from 6.4 picture heights = 15.1 cycles per degree | fail | 100.00% | 0.00% | stated viewing condition |
| `viewing-1.6h-period-2` | period 2 px seen from 1.6 picture heights = 15.1 cycles per degree | fail | 100.00% | 0.00% | stated viewing condition |
| `viewing-1.6h-period-79` | period 79 px from 1.6 picture heights = 0.382 cycles per degree: inside the widened coarse limit | fail | 100.00% | 0.00% | stated viewing condition; the coarse limit is widened by 277/256 |
| `viewing-1.6h-period-80` | period 80 px from 1.6 picture heights = 0.377 cycles per degree | pass | 0.00% | 0.00% | stated viewing condition |
| `uhd-period-6` | 3840 x 2160, period 6 px = 18.8 cycles per degree | pass | 0.00% | 0.00% | 3840 x 2160 |
| `uhd-period-8` | 3840 x 2160, period 8 px | fail | 100.00% | 0.00% | 3840 x 2160 |
| `hd720-period-2` | 1280 x 720, period 2 px = 18.8 cycles per degree | fail | 0.00% | 0.00% | 1280 x 720; by default the fine limit is taken from 3 picture heights and widened for the rounding of the period; the prototype took it from 3.2, where the period is 20.1 cycles per degree |
| `hd720-period-3` | 1280 x 720, period 3 px = 12.6 cycles per degree | fail | 100.00% | 0.00% | 1280 x 720 |
| `angle-15` | stripes turned by 15 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-22.5` | stripes turned by 22.5 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-30` | stripes turned by 30 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-45` | stripes turned by 45 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-60` | stripes turned by 60 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-75` | stripes turned by 75 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-90` | stripes turned by 90 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-120` | stripes turned by 120 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-135` | stripes turned by 135 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-157.5` | stripes turned by 157.5 degrees, period 20 px | fail | 100.00% | 0.00% |  |
| `angle-30-period-5` | stripes at 30 degrees, period 5 px | fail | 100.00% | 0.00% |  |
| `concentric` | concentric rings, period 20 px | fail | 94.64% | 0.00% |  |
| `radial-60` | 60 light spokes | fail | 98.73% | 0.00% |  |
| `spiral` | spiral, 24 px between turns | fail | 95.23% | 0.00% |  |
| `dots-square-10-of-20` | round dots 10 px wide every 20 px, square arrangement | fail | 99.91% | 0.00% |  |
| `dots-hex-10-of-20` | round dots, rows offset by half a pitch | fail | 99.79% | 0.00% |  |
| `dots-rows-12-by-30` | dots 8 px wide, 12 px apart in rows 30 px apart | fail | 98.59% | 0.00% |  |
| `dots-square-16-of-20` | dots 16 px wide every 20 px: reads as a checkerboard | pass | 0.04% | 0.00% | warning: uncounted-pattern |
| `dots-square-45` | square arrangement turned by 45 degrees | fail | 99.97% | 0.00% |  |
| `dots-square-turned-12` | square arrangement turned by 12 degrees: a known limit, the lines of the analysis miss the rows | pass | 0.00% | 0.00% | known limit: Ofcom paragraph 5 counts rows of repeated elements in any orientation |
| `grid-3-of-24` | light lines 3 px wide every 24 px in both directions | pass | 4.57% | 0.00% | a square grid of lines is two-directional in most tiles; warning: uncounted-pattern |
| `bricks` | brick bond, light joints 3 px wide, courses 24 px | fail | 100.00% | 0.00% |  |
| `checker-2` | checkerboard, squares of 2 px | pass | 0.00% | 0.00% | below the band along the diagonals, so nothing is counted or warned about |
| `checker-3` | checkerboard, squares of 3 px | pass | 0.00% | 0.00% | warning: uncounted-pattern |
| `checker-4` | checkerboard, squares of 4 px | pass | 0.00% | 0.00% | warning: uncounted-pattern |
| `checker-8` | checkerboard, squares of 8 px | pass | 0.00% | 0.00% | warning: uncounted-pattern |
| `checker-20` | checkerboard, squares of 20 px | pass | 0.01% | 0.00% | warning: uncounted-pattern |
| `checker-60` | checkerboard, squares of 60 px | pass | 0.12% | 0.00% | warning: uncounted-pattern |
| `checker-73` | checkerboard, squares of 73 px | pass | 1.24% | 0.00% | warning: uncounted-pattern |
| `checker-diamond-20` | checkerboard turned by 45 degrees | pass | 0.06% | 0.00% | warning: uncounted-pattern |
| `stationary-50` | stationary, 50.4% | fail | 50.42% | 0.00% |  |
| `stationary-30` | stationary, 30.6% | pass | 30.63% | 0.00% |  |
| `shown-14-frames` | 50.4% for 14 frames (0.467 s), then black | pass | 0.00% | 0.00% | warning: short |
| `shown-15-frames` | 50.4% for 15 frames (0.500 s), then black | fail | 50.42% | 0.00% |  |
| `drift-3-periods-per-second` | whole frame drifting 2 px a frame in one direction | pass | 0.00% | 0.00% | warning: flowing |
| `drift-quarter-period-per-second` | whole frame drifting 1 px every 6 frames: counted as stationary | fail | 100.00% | 0.00% | a drift slower than half a period per second counts as stationary |
| `drift-1-period-per-second` | whole frame drifting 2 px every 3 frames | pass | 0.00% | 0.00% | warning: flowing |
| `drift-4-of-20-per-frame` | whole frame drifting 4 px a frame at a period of 20 px: the largest step that still counts as smooth flow, with exactly a quarter of the flips deep; 6 periods a second, which the flash check judges on its own | pass | 20.00% | 20.00% | warning: flowing |
| `drift-5-of-20-per-frame` | whole frame drifting 5 px a frame at a period of 20 px: two of five flips are deep, too coarse a step for smooth flow; 7.5 periods a second, which the flash check judges on its own | fail | 100.00% | 100.00% | a drift in steps above about a sixth of a period per frame, a fifth at this period, is a changing pattern |
| `drift-thin-lines` | lines 3 px wide every 32 px drifting 3 px a frame, 2.8 periods a second | pass | 1.67% | 1.67% | warning: flowing |
| `drift-thin-lines-slow` | lines 3 px wide every 12 px drifting 3 px every 10 frames, 0.75 periods a second: flow, as stripes of equal width are at that speed | pass | 0.00% | 0.00% | warning: flowing |
| `drift-coarse-1-period-per-second` | stripes 48 px wide, three tiles, drifting 16 px every 5 frames: an edge crosses every tile within 0.5 s | pass | 3.33% | 3.33% | warning: flowing |
| `drift-coarse-half-period-per-second` | the same stripes drifting 8 px every 5 frames: the tiles that no edge crosses within 0.5 s are stationary | fail | 68.33% | 2.50% | motion is judged per tile, so stripes wider than a tile flow as a whole only when their edges cross every tile within 0.5 s |
| `oscillate-30` | 30.6% moving 5 px to and fro, 3 cycles a second | fail | 30.63% | 30.63% |  |
| `oscillate-20` | 20.2% moving to and fro | pass | 20.22% | 20.22% |  |
| `reverse-1hz-30` | 30.6% reversing contrast every 15 frames; 2 transitions a second, fewer than any flash rule counts | fail | 30.63% | 30.00% |  |
| `reverse-7.5hz-30` | 30.6% reversing contrast every 2 frames, 15 transitions a second, which the flash check judges on its own | fail | 30.63% | 30.63% |  |
| `flash-pattern-30` | 30.6% shown 6 frames, hidden 6 frames, repeatedly | fail | 30.63% | 30.63% |  |
| `flash-once-12-frames` | 50.4% shown once for 12 frames | pass | 0.00% | 0.00% | warning: short |
| `direction-change-30` | 30.6% drifting 2 px a frame, turning back after one second | fail | 30.63% | 30.63% |  |
| `rings-flowing-out` | concentric rings growing by 2 px a frame | pass | 1.67% | 1.67% | warning: flowing |
| `reverse-20` | 20.2% reversing contrast every 8 frames | pass | 20.22% | 20.21% |  |
| `reverse-1hz-20` | 20.2% reversing contrast every 15 frames | pass | 20.22% | 19.17% |  |
| `reverse-7.5hz-20` | 20.2% reversing contrast every 2 frames | pass | 20.22% | 20.22% |  |
| `flash-pattern-20` | 20.2% shown 6 frames, hidden 6 frames, repeatedly | pass | 20.22% | 20.22% |  |
| `direction-change-20` | 20.2% drifting 2 px a frame, turning back after one second | pass | 20.22% | 20.22% |  |
| `two-patterns-22-each` | two patterns of 22.3% each, 372 px apart: each is measured on its own | pass | 22.30% | 0.00% | warning: patterns-add-up |
| `one-pattern-44` | one pattern of 44.2% | fail | 44.18% | 0.00% |  |
| `occluder-8` | 44.2% with a grey bar 8 px wide across it: still one pattern | fail | 44.18% | 0.00% |  |
| `occluder-64` | 44.2% with a grey bar 64 px wide across it: two patterns of 20.4% | pass | 20.63% | 0.00% | warning: patterns-add-up |
| `text-over-pattern` | whole frame of stripes under text-like blocks | fail | 89.43% | 0.00% |  |
| `regular-20-32` | periods alternate 20 and 32 px: neighbouring periods differ by exactly 3/8 of the longer | fail | 99.06% | 0.00% |  |
| `regular-20-33` | periods alternate 20 and 33 px | pass | 0.00% | 0.00% |  |
| `bars-unlike-widths` | bars 5 to 33 px wide in a fixed order | pass | 0.00% | 0.00% |  |
| `bars-irregular` | bars 4 to 90 px wide | pass | 0.00% | 0.00% |  |
| `noise-cell-1` | binary noise in cells of 1 px | pass | 0.00% | 0.00% |  |
| `noise-cell-2` | binary noise in cells of 2 px | pass | 0.00% | 0.00% |  |
| `noise-cell-4` | binary noise in cells of 4 px | pass | 0.07% | 0.00% |  |
| `noise-cell-8` | binary noise in cells of 8 px | pass | 2.24% | 0.00% |  |
| `noise-cell-16` | binary noise in cells of 16 px | pass | 8.35% | 0.00% |  |
| `noise-grey-cell-12` | grey noise in cells of 12 px | pass | 7.13% | 0.00% |  |
| `noise-grey` | grey noise per pixel | pass | 0.00% | 0.00% |  |
| `noise-live` | binary noise per pixel, new every frame | pass | 0.00% | 0.00% |  |
| `noise-live-cell-4` | binary noise in cells of 4 px, new every frame | pass | 0.03% | 0.03% |  |
| `text-page-12` | text-like blocks, lines every 12 px, light on dark | pass | 0.00% | 0.00% |  |
| `text-page-12-dark-on-light` | the same, dark on light | pass | 0.00% | 0.00% |  |
| `text-page-30` | text-like blocks, lines every 30 px, light on dark | pass | 0.35% | 0.00% |  |
| `text-page-30-dark-on-light` | the same, dark on light | pass | 0.35% | 0.00% |  |
| `text-page-60` | text-like blocks, lines every 60 px, light on dark | pass | 0.99% | 0.00% |  |
| `text-page-60-dark-on-light` | the same, dark on light | pass | 0.99% | 0.00% |  |
| `bricks-low-contrast` | bricks of grey 60 to 80 with joints of grey 90: under 20 cd/m2 | pass | 0.00% | 0.00% |  |
| `ramp` | smooth ramp from black to white | pass | 0.00% | 0.00% |  |
| `flat-grey` | uniform grey | pass | 0.00% | 0.00% |  |

A warning in the notes is one the test must raise. The prototype raises the warning for
patterns that add up. For the other three it has the numbers of each frame and not the spans of
0.5 s, and those numbers agree with every expected warning. The same numbers would raise further
warnings, which the set does not list as expected:

- flowing: `drift-coarse-half-period-per-second`, `direction-change-30`
- patterns-add-up: `noise-grey-cell-12`
- uncounted-pattern: `dots-square-turned-12`, `noise-cell-1`, `noise-cell-2`, `noise-cell-4`, `noise-grey-cell-12`, `noise-grey`, `noise-live`, `noise-live-cell-4`

### Definition format

A test is one object in the `tests` list.

```text
test     id, note, width, height, fps [numerator, denominator], frames,
         background (grey code value), layers, expect {itu, ofcom, iso, nhk}
         optional: viewing {screen_width_mm, screen_height_mm, viewing_distance_mm}
                   warns [..]    warnings the test must raise
                   limit, reading    why the expected verdict is what it is
layer    pattern, shape, optional motion; layers are drawn in order, later over earlier
frame    8-bit grey, R = G = B = the code value, sRGB
shape    full | rect {x, y, w, h}: the pixels the layer draws
```

A pattern gives each pixel `(x, y)` of its shape the code value `light` or `dark`, or a grey
value. `div` and `mod` round toward minus infinity. `off`, `visible` and `invert` come from the
motion at frame `f`. An inverted layer swaps `light` and `dark`, and a layer that is not visible
draws nothing.

```text
motion
  none, or no motion     off = 0
  drift num, den = 1     off = (f * num) div den
  oscillate amp, period  q = f mod period; h = period div 2
                         tri = q if q <= h else period - q
                         off = (2 * amp * tri) div h - amp
  reverse every          invert = ((f div every) mod 2 == 1)
  flash on, off          visible = (f mod (on + off)) < on
  jump num, turn         off = f * num if f < turn else (2 * turn - f) * num

pattern                  light where:
  stripes a, b, period, duty
                         u = a * x + b * y + off;  (u mod period) < duty
                         wave "sine": grey = floor(dark + (light - dark)
                                      * (1 + cos(2 * pi * (u mod period) / period)) / 2 + 0.5)
  bars a, b, widths[]    u = a * x + b * y + off;  ph = u mod sum(widths)
                         i = how many prefix sums of widths are <= ph;  i is even
  concentric cx, cy, period, duty
                         r16 = isqrt(256 * ((x - cx)^2 + (y - cy)^2))
                         ((r16 - 16 * off) mod (16 * period)) < 16 * duty
  radial cx, cy, spokes  ang = atan2(y - cy, x - cx)
                         floor((ang + pi) / (2 * pi) * 2 * spokes + off / 64) is even
  spiral cx, cy, period, duty, arms = 1
                         r = sqrt((x - cx)^2 + (y - cy)^2);  ang as for radial
                         ((r + ang / (2 * pi) * period * arms - off) mod period) < duty
  dots a, b, pitch_u, pitch_v, diam, hex, square
                         u = a * x + b * y + off;  v = -b * x + a * y;  row = v div pitch_v
                         hex: u = u + (row mod 2) * (pitch_u div 2)
                         cu = (u mod pitch_u) - pitch_u div 2;  cv = (v mod pitch_v) - pitch_v div 2
                         square: 2 * |cu| <= diam and 2 * |cv| <= diam
                         else:   4 * (cu^2 + cv^2) <= diam^2
  checker a, b, size     u, v as for dots;  ((u div size) + (v div size)) is even
  grid pitch, line       (x mod pitch) < line or (y mod pitch) < line
  bricks bh, bl, mortar  row = y div bh;  xs = x + (row mod 2) * (bl div 2)
                         joint = (y mod bh) < mortar or (xs mod bl) < mortar;  light on joints
                         vary: grey = mortar_grey on joints,
                               else lo + hash(xs div bl, row, seed) mod (hi - lo + 1)
  text pitch, glyph, cell, seed, ink = 55
                         row = y div pitch;  col = x div cell
                         (y mod pitch) < glyph and hash(col, row, seed) mod 100 < ink
                         and hash(x div max(1, cell div 3), y div max(1, glyph div 3), seed + 7)
                             mod 100 < 60
  noise seed, cell = 1, binary, live, lo, hi
                         h = hash(x div cell, y div cell, seed + (f if live else 0))
                         binary: h is odd;  else grey = lo + h mod (hi - lo + 1)
  flat grey              grey everywhere
  ramp lo, hi            grey = lo + (x * (hi - lo)) div (width - 1)

hash(x, y, seed), all in unsigned 32 bits after the first line
  h = ((x * 73856093) xor (y * 19349663) xor (seed * 83492791)) mod 2^32
  h = h xor (h >> 16);  h = (h * 0x45D9F3B) mod 2^32
  h = h xor (h >> 16);  h = (h * 0x45D9F3B) mod 2^32
  h = h xor (h >> 16)
```

Stripes, bars, dots and checkerboards at an angle use `a` and `b` as 1,024 times the cosine and
the sine of the angle, with `period`, `duty`, `pitch`, `diam` and `size` multiplied by 1,024 as
well. `sine`, `radial` and `spiral` use floating point in the prototype. Their expected verdicts
are far from every limit, so the test generator can render them with `libm` and need not match
the prototype's frames bit for bit. Every other pattern is integer arithmetic, and the generator
must reproduce it exactly. The implementation pins a checksum per generated video, as it does
for the Trace definitions.

## What was not measured

- HDR content, SDR video under Ofcom's table model, and frame rates other than 30 for the
  generated tests, except for the two tests of the fast end of flow. The pattern model lists
  the tests the implementation adds.
- The spans of 0.5 s in the warnings for an uncounted and for a short pattern, the `even` flag
  and the fields of a failure beyond its kind and areas. The tolerance of 1/8 behind `even` is a
  reported field and changes no verdict, so no candidates were run for it.
- Candidates for the motion constants on real footage. The reference clips hold no pattern
  large enough for its class to matter.
- A pattern that turns about a point, camera shake on a stationary and on a drifting pattern,
  and a pan across a real fence
  that fills the frame. The reference clip with a fence line has no pattern larger than 1%.
- The whole-frame Fourier method of EA IRIS and the block Fourier method of NHK's detector.
  ADR 0096 rejects them from their published descriptions.
- Real broadcasts known to have failed a pattern rule. The reference set holds none, and
  [pattern hazards](pattern-hazards.md) found no ruling that rests on a pattern rule.

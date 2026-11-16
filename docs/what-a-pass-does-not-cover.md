# What a pass does not cover

A pass from psecheck is a verdict under the readings listed with it, on the pictures FFmpeg decodes
from the file, and nothing more.

This page lists every case we know of where psecheck can pass a video that a stricter reading of a
standard's text would fail, or where it judges other pictures than a player may show. Every
report links here. A pass under a rule set says that none of its limits broke as psecheck measured
them; it does not say that none of the cases below is in the video. A pass is also never a promise
that a video is harmless to everyone who watches it. See
[what a verdict means](reading-the-output.md#what-a-verdict-means).

The cases come in four groups:

- [What psecheck does not look for](#what-psecheck-does-not-look-for): kinds of flashing or
  patterns the analysis does not measure.
- [Readings that can pass what another reading fails](#readings-that-can-pass-what-another-reading-fails):
  where a text leaves a choice, psecheck applies a reading under which a video can pass that
  another reading of the same text fails.
- [Open defects where a pass can be wrong](#open-defects-where-a-pass-can-be-wrong): bugs we
  know of and have not fixed yet.
- [Pictures a player may show differently](#pictures-a-player-may-show-differently): the file can
  play another way than psecheck reads it.

Each row says what psecheck does, what a stricter reading or a player would do instead, the rule
sets it touches, and the decision record or issue that has the details. The tables name the rule
sets short: ITU-R for ITU-R BT.1702-3, Ofcom for Ofcom's Guidance Notes Section 2 Annex 1, WCAG for
WCAG Success Criterion 2.3.1, ISO for the provisional ISO 9241-391 rule set, Trace for the Trace
Center 2024 proposal, and NHK/JBA for the NHK/JBA guideline. Only ITU-R, Ofcom, ISO and NHK/JBA
have a pattern rule.

The other side, where psecheck can fail a video that a text would pass, is not on this page. A
failure that may come from motion, for example, carries a note in the report. See
[when a failure may come from motion](reading-the-output.md#when-a-failure-may-come-from-motion).

## What psecheck does not look for

| Case | What psecheck does | What a stricter reading would do | Rule sets | Record or issue |
| --- | --- | --- | --- | --- |
| Flashes on a moving object | psecheck compares each pixel with itself from one frame to the next and follows no object. A patch over 30% of the frame that flashes more than three times a second fails where it stands still and passes when it moves its own width in ten frames, because no pixel sees enough of its flashes. Every report names this case. | Follow the object, as the motion compensation that ITU-R BT.1702-3 Annex 3 lists, and count its flashes over the area it covers. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0159](adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md) |
| Flashes between the two fields of an interlaced frame | psecheck measures an interlaced frame as decoded, both fields woven into one picture at the frame's time. A picture whose fields alternate between bright and dark 50 times a second gives no transition at all. The report names this case for an interlaced file. | Split each frame into its fields and analyse them at the field rate, as Annex 3 of ITU-R BT.1702-3 asks without giving a method. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0159](adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md) |
| Rows of dots turned away from the scan directions | The pattern check finds rows of repeated elements that run within about 4 degrees of horizontal, vertical or a diagonal. A square arrangement of dots turned by 12 degrees is not found at all, and the test `dots-square-turned-12` expects it to pass. | Ofcom and ITU-R count rows of repeated elements in any orientation, so a stationary arrangement over 40% of the frame would fail. NHK/JBA takes ITU-R's numbers. | ITU-R, Ofcom, NHK/JBA | [ADR 0096](adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md), [pattern model](architecture/pattern-model.md#known-limits) |
| Square arrangements of large dots and square grids of lines | The checkerboard test drops them, and no source says where its line should be. On a spacing of 20 pixels, round dots 14 pixels wide or wider are not counted. A grid of lines 3 pixels wide every 24 pixels passes with 4.6% of the frame in its largest pattern. Each such pass carries the warning for an uncounted pattern. | Count them as rows of repeated elements, so a stationary grid or arrangement of dots over 40% of the frame would fail. | ITU-R, Ofcom, NHK/JBA | [ADR 0097](adr/0097-checkerboards-are-not-counted.md) |
| Stripes with fine texture or grain on them | Texture that crosses the critical difference inside a stripe adds edges and breaks the chain of stripes the scan follows, so a noisy pattern can pass where the same pattern without noise fails. No test covers it. | Filter the texture out before the scan, or find stripes at several scales, and hold the pattern against its limit. | ITU-R, Ofcom, ISO, NHK/JBA | [ADR 0096](adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md), [pattern model](architecture/pattern-model.md#known-limits) |

## Readings that can pass what another reading fails

Where a text leaves a choice, psecheck applies one reading, and each verdict lists the
interpretations it relies on. Each row here is a reading under which a video can pass that another
reading fails, one that the text allows or a record weighed. The code classes seven of them as an
applied reading that is the lenient one, and a test fails when one of those has no row here with
the same rule sets. A threshold that no source sets, such as how alike the periods
of neighbouring stripes must be, has no row: its record took the strictest value that still passes
harmless footage.

| Case | What psecheck does | What a stricter reading would do | Rule sets | Record or issue |
| --- | --- | --- | --- | --- |
| A change that takes longer than 66 ms to reach the critical difference (`transition-within-66-ms`) | A change counts as a transition only when it reaches the critical difference within 66 ms. Two frames at 30 frames per second take 66.7 ms, just over that. Flashing over the whole frame with the sRGB grey levels 0, 77, 110, 77, repeated at 30 frames per second, rises and falls 31 cd/m2 7.5 times a second in steps of 15 and 16 cd/m2, and passes all six rule sets. The same swing as a square wave, 0, 0, 110, 110, fails all six. | Count each change between neighbouring peaks and valleys of luminance, however long it takes, which ADR 0043 calls the literal reading of the texts and rejects. The flashing above would then fail all six. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0043](adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md) |
| Inversions and scene changes under NHK/JBA rule 2 on less than 80% of the frame (`scene-change-on-most-of-the-frame`) | A frame is a scene change only when at least 80% of its pixels change by more than 40 cd/m2 at once, and a run of scene changes in one direction counts once. An inversion over 60% of the frame counts under rule 1 alone, which allows three flashes, six changes, a second. Four to six inversions a second over 60% of the frame pass, where rule 2 allows three. | Count an inversion over a smaller share of the frame, or every scene change without the runs, against rule 2's limit of three a second. | NHK/JBA | [ADR 0050](adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) |
| Flashing near the limit for more than 5 s | ITU-R, Ofcom and ISO 9241-391 say that flashing for longer than 5 s may be a risk and give no limit for it. psecheck warns when frames near the limit fill at least 80% of a five-second span, and the verdict stays a pass. | A reading that fails such flashing, which ADR 0035 weighed and did not take. | ITU-R, Ofcom, ISO | [ADR 0035](adr/0035-extended-flashing-is-a-warning.md) |
| Flashes far enough apart (`pacing-follows-from-the-count`) | ITU-R accepts flashes whose leading edges are 360 ms or more apart, 334 ms at 60 Hz, and Ofcom flashes 9 frames or more apart. psecheck has no test of its own for this: such flashes never make more than three flashes in a second, so the count passes them. | A reading without the allowance counts the same flashes, and no video is known where it gives another verdict. | ITU-R, Ofcom | [ADR 0157](adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) |
| Bright HDR changes of exactly 1/17 (`guideline-1-decides-the-bright-image-boundary`) | On PQ and HLG content with the darker state at 160 cd/m2 or more, a change is a transition when its Michelson contrast is more than 1/17, as Guideline 1 words it. | The note under Figure 3 says 1/17 or more, which also counts a change of exactly 1/17. | ITU-R | [ADR 0052](adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md) |
| Fine balanced patterns (`fine-balanced-patterns-do-not-count`) | WCAG exempts fine balanced patterns such as white noise and checkerboards of squares under 0.1 degree. psecheck drops a transition that lies in no uniform block of 0.1 degree, 4 pixels at 1920 by 1080, and whose neighbourhood of 6 by 6 pixels rises and falls about evenly. The balance limit of a quarter has no source. | A narrower test of what is fine and balanced, or none, counts more of these transitions. | WCAG | [ADR 0055](adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md) |
| HDR numbers for PQ and HLG content that stays at 200 cd/m2 or below (`hdr-reading-for-pq-and-hlg-content`) | Every PQ and HLG file gets the guideline's HDR reading, under which a change from a darker state of 160 cd/m2 or more needs more than 1/8 of that state. A change from 160 to 180 cd/m2 is no transition. | The guideline gives its HDR reading for content with parts above 200 cd/m2. Its SDR reading, 20 cd/m2 with no condition on the darker state, counts the change from 160 to 180 cd/m2. | NHK/JBA | [ADR 0050](adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md), [issue 56](https://github.com/martinfrancois/psecheck/issues/56) |
| The relaxed tier (`relaxed-tier-above-three-flashes`) | Flashing over more than a quarter of the frame passes with more than 3 flashes a second while it has at most 5, changes by 40 cd/m2 or less and lasts 2 s or less. The verdict then carries a warning. | Rule 1 asks to avoid more than three flashes a second. Without the tier, such flashing fails. | NHK/JBA | [ADR 0050](adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) |
| Checkerboards (`checkerboards-are-not-counted`) | A checkerboard is not a regular pattern, upright or turned by 10 to 30 degrees. At most 2.1% of the frame of a turned checkerboard counts. ISO 9241-391 exempts checkerboards in its own text; ITU-R, Ofcom and NHK/JBA say nothing about them. | Count a checkerboard as a pattern, so a stationary one over 40% of the frame fails. | ITU-R, Ofcom, NHK/JBA | [ADR 0097](adr/0097-checkerboards-are-not-counted.md) |
| Separate patterns in one frame (`pattern-area-is-one-connected-pattern`) | Each connected pattern is held against the area limit on its own. Patterns that are each under the limit and together over it draw a warning. | Add up the patterns of a frame, so that they fail together. | ITU-R, Ofcom, ISO, NHK/JBA | [ADR 0099](adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md) |
| Patterns on screen for less than 0.5 s (`a-pattern-counts-after-half-a-second`) | A pattern counts once it has been on screen for 0.5 s, the time ISO 9241-391 states. A pattern over a quarter of the frame that leaves sooner draws a warning. | ITU-R, Ofcom and NHK/JBA state no time, so a pattern over the limit fails however short it is. | ITU-R, Ofcom, NHK/JBA | [ADR 0098](adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md) |
| The overscan border (`the-whole-frame-is-analysed`) | The flash area and the pattern area are shares of the whole frame. | ITU-R and Ofcom assume a screen that hides a border of about 3.5%. A flash in the middle of the frame then covers a larger share of what the screen shows, so one just under 25% of the frame can be over 25% of the screen. | ITU-R, Ofcom | [ADR 0036](adr/0036-analyse-the-whole-frame.md) |
| The default viewing condition (`window-scales-with-the-frame`, `pattern-default-viewing-distance`) | Without `--screen-mm` and `--viewing-distance-mm`, WCAG and Trace assume the video fills a display of 1920 by 1080 CSS pixels, and the pattern rules assume a viewer 3.2 picture heights away. The report says which verdicts rest on this. | A viewer closer to a larger screen sees the 10 degree field over fewer pixels, so a smaller flash fails WCAG and Trace, and stripes fall elsewhere in the band the pattern rules count. State the real screen and distance to get their verdicts. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0021](adr/0021-viewing-condition-default-with-override.md), [ADR 0049](adr/0049-flash-area-windows-scale-with-the-frame.md) |

## Open defects where a pass can be wrong

Each of these is an open issue. The pull request that fixes one removes its row.

| Case | What psecheck does | What a stricter reading would do | Rule sets | Record or issue |
| --- | --- | --- | --- | --- |
| Stationary stripes with soft edges under noise | Stationary stripes 4 pixels wide with soft edges, under noise of 3 to 7 code values, count as a flowing pattern, which no limit holds, and pass over 48.7% of the frame. | Call them stationary, so they fail the limit of 40%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 130](https://github.com/martinfrancois/psecheck/issues/130) |
| Slanted stripes that move to and fro by less than a sample | Stripes at 45 degrees that move by 0.5 pixels each way lose up to 37.5% of their area from the changing pattern, 15.8% of a 1920 by 1080 frame. | Count the whole pattern as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 132](https://github.com/martinfrancois/psecheck/issues/132) |
| Slow oscillations by less than a pixel | Upright stripes that move 0.71 pixels each way with a cycle of 28 to 30 frames at 30 frames per second are not changing, over 50.8% of the frame. | Count them as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 137](https://github.com/martinfrancois/psecheck/issues/137) |
| Stripes that change width in place | Stripes 120 pixels wide that grow and shrink by 1 to 5 pixels are not changing. With 5 pixels a pattern over 50% of the frame gets no pattern failure at all. | Count them as changing, against the limit of 25%, and hold the stationary part against the limit of 40%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 138](https://github.com/martinfrancois/psecheck/issues/138) |
| Very wide stripes at 3840 by 2160 | The scan keeps the distance from a pixel to its stripe's ends in 8 bits, so a pixel more than 255 samples from an end misses that end's moves. The issue estimates that stripes 292 pixels wide moving 2 pixels each way lose about a fifth of their changing area. | Count the whole pattern as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 139](https://github.com/martinfrancois/psecheck/issues/139) |
| Coarse stripes that zoom in and out slowly | Stripes 120 pixels wide over 30.6% of the frame that zoom by 10 pixels at their sides once a second are not changing. | Count them as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 144](https://github.com/martinfrancois/psecheck/issues/144) |
| Stripes in place whose light stripes pulse | Stripes that stay in place while their light stripes dim from about 200 to 109 cd/m2 and back three times a second count as a stationary pattern, and pass over 30% of the frame. | Count them as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 149](https://github.com/martinfrancois/psecheck/issues/149) |
| Coarse stripes in bands that jump opposite ways | Stripes 120 pixels wide in bands of 24 to 48 rows, which jump in opposite directions once a second, are not changing in 6 of the 16 scenes of the issue. | Count them as changing, against the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 158](https://github.com/martinfrancois/psecheck/issues/158) |
| Stripes at the narrowest width a chain takes | A pattern over 25.009% of the frame whose stripes move 1 pixel once a second counts as 24.6% of the frame and passes. | Keep the whole pattern, so it fails the limit of 25%. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 159](https://github.com/martinfrancois/psecheck/issues/159) |
| The last frame of a video file | The last frame counts as on screen for one frame interval, however long the file holds it, so a pattern shown only in a last frame held for 2 s stays under 0.5 s. | Take the last frame's duration from the file, so the pattern counts. | ITU-R, Ofcom, ISO, NHK/JBA | [issue 51](https://github.com/martinfrancois/psecheck/issues/51) |

## Pictures a player may show differently

psecheck decodes the file with FFmpeg and analyses the frames it gets, at the times the file gives.
A player can decode, crop, turn or time the same file another way.

| Case | What psecheck does | What a player may show | Rule sets | Record or issue |
| --- | --- | --- | --- | --- |
| MPEG video with very large coefficients | FFmpeg decodes a coefficient of 11,258 to black, where the formula of the MPEG standard and other decoders give white. A file built for the purpose can show a flash in a player that psecheck never sees. | Decode by the standard's formula, or refuse such a file. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [issue 145](https://github.com/martinfrancois/psecheck/issues/145) |
| MPEG video whose slices end in a zeroed byte | psecheck does not read macroblocks. A B picture whose slice ends in a byte overwritten with zeros decodes in FFmpeg without an error, from a motion vector no stream can code, and psecheck gives a verdict on those pictures. libmpeg2 shows other pictures from the same stream. | A player whose decoder handles the damage another way shows other pictures, which can flash where psecheck's do not. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [issue 166](https://github.com/martinfrancois/psecheck/issues/166) |
| The closed_gop mark of an MPEG stream | psecheck takes the mark at its word and decodes the pictures after a cut as the mark says. The verdict lists this as an interpretation. If the mark is wrong, those pictures are partly predicted from grey, and a player may show them another way. | Check the mark against the pictures' references, or refuse the file. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [issue 136](https://github.com/martinfrancois/psecheck/issues/136), [ADR 0186](adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-psecheck-reads-itself.md) |
| Colour of frames without colour tags | A file without colour tags is read as BT.601 at 576 lines or fewer and as BT.709 above, and the verdict says so. In an H.264 file whose first frames have no tags and a later parameter set has them, those first frames take the later tags, and the verdict does not say so. | A player that applies other tags to those frames gets other luminance and red values, which can change more. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0075](adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md), [issue 113](https://github.com/martinfrancois/psecheck/issues/113) |
| The cropping a container states | psecheck analyses the whole stored frame. A flash of 400,000 pixels is 19% of a 1920 by 1080 frame. | A player that crops to 1440 by 1080 shows the same flash over 26% of the picture, over the area limit of 25%. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [issue 17](https://github.com/martinfrancois/psecheck/issues/17) |
| Rotation and pixel shape | psecheck analyses the frame as stored, and the report states a rotation or a pixel shape the file gives without applying it. The windows of WCAG and Trace and the band of the pattern rules then come from the stored width and height. | A player turns or stretches the picture, so the 10 degree field and the stripes' size on screen differ from what psecheck measured. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0081](adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md) |
| Transparent pixels | An animated image with transparent pixels is put on a white backdrop, and the report names the backdrop. A picture that switches between white and transparent does not change on white. | A page with a dark background shows the same picture flashing between white and black. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0076](adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md) |
| A file with several video streams | psecheck analyses the stream FFmpeg picks, and the report names the others. | A player that picks another stream shows other pictures. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0082](adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md) |
| Frame times that repeat or step back | psecheck places such a frame one frame after the one before and shows every frame for one frame duration. The verdict says how many frames it placed. | Some players skip such a frame or show it for a moment and hold the one before for two frames, so a count exactly on a limit can come out on the other side. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [ADR 0169](adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md), [frame times](reading-the-output.md#frame-times-that-repeat-or-step-back) |
| Frames missing from a file that decodes without an error | A stream cut at a frame boundary, or one that lost a frame that no other frame depends on, decodes without an error, and psecheck analyses the frames it has. In five rare cases psecheck's reader of H.264 frame numbers differs from FFmpeg's, which can leave such a loss unnoticed. | The lost frames may be the ones that flash. Check the duration and the frame count in the report against what you expect. | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA | [issue 12](https://github.com/martinfrancois/psecheck/issues/12), [issue 13](https://github.com/martinfrancois/psecheck/issues/13), [issue 27](https://github.com/martinfrancois/psecheck/issues/27) |

## Keeping this page true

- `crates/psecheck-core/tests/rule_set.rs` fails when the code classes an applied reading as the
  lenient one and the group of readings that can pass what another reading fails has no row for it
  with the same rule sets, when a report names something as not checked and the first group has no
  row for it, and when a row names an interpretation the code does not have.
- An issue that finds a new case gets its row in the pull request that files or finds it, and the
  pull request that closes the issue removes the row.
  [Documentation and writing](agents/documentation-and-writing.md) has the rule for maintainers.
- [ADR 0193](adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md) says why
  the limits of a pass are on one page.

# seizurecheck documentation

What is in `docs/` and where to start. The glossary is [CONTEXT.md](../CONTEXT.md) at the root, and
the specifications are under [openspec/](../openspec/).

## Where to start

- To learn what seizurecheck prints and what a verdict means, read
  [reading the output](reading-the-output.md).
- To check uploaded videos in a service without a person reading each report, read
  [use seizurecheck in an automatic pipeline](automatic-pipeline.md).
- To know what a pass does not cover, read
  [what a pass does not cover](what-a-pass-does-not-cover.md).
- To change a video until each failure passes, read [fixing a failure](fixing-a-failure.md).
- To check what a web page draws, such as CSS animation or a canvas, read
  [recording what a web page draws](recording-web-content.md).
- To know which files seizurecheck opens and which it refuses, read
  [what it reads](what-it-reads.md).
- For the words the output uses, such as transition, critical difference or interpretation, see
  the [glossary](../CONTEXT.md).
- To learn how seizurecheck measures a flash and turns the measurement into a verdict, read the
  [analysis model](architecture/analysis-model.md).
- To learn how seizurecheck finds a regular pattern and judges it, read the
  [pattern model](architecture/pattern-model.md).
- To check a rule against its source, read the digest of that standard under [Standards
  digests](#standards-digests).
- To see which questions the standards leave open and how seizurecheck reads each, read
  [open questions in the standards](open-questions-in-the-standards.md).
- To see where seizurecheck works differently from the tools before it, with the sources, read
  [what makes seizurecheck different](what-makes-seizurecheck-different.md).
- To learn why seizurecheck is built the way it is, read the [design
  interview](design-interview-2026-11-13.md). It traces every question martinfrancois answered on
  2026-11-13, with his answers copyedited for typos, and links each to its decision record.
- To change how seizurecheck works, read [AGENTS.md](../AGENTS.md) and the pages under
  [agents/](agents/) first.
- Every decision, with its reason, is under [Decision records](#decision-records) at the end of
  this page.

## The crates

The analysis lives in the `seizurecheck-core` library. The `seizurecheck-report` crate writes the
JSON report and the HTML report. The JSON report has a published schema in
[`crates/seizurecheck-report/schema/report.schema.json`](../crates/seizurecheck-report/schema/report.schema.json),
and each release has a copy of it. The HTML report is one file that never animates;
[`example-report.html`](../crates/seizurecheck-report/tests/data/example-report.html) shows one.
The `seizurecheck-decode` crate reads a video file or an animated image through a decode-only
FFmpeg build and hands out its frames with exact timestamps and the colour description. Its tests
pass on Linux, macOS and Windows, as
[Local CI and platforms](agents/local-ci.md#the-decoder-on-macos-and-windows) records. The
`seizurecheck-testgen` crate renders test definitions, the Trace Center's among them, to frames in
memory with the expected verdict per standard. The `seizurecheck-cli` package holds the command and
the library it calls to check a file from its path to the report.

All of these crates are internal parts of the command, and any release can change them. Another program starts the
command and reads its exit code and JSON report
([ADR 0679](adr/0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md)).

## Reference set

- [Reference set](reference-set/README.md): the kinds of video seizurecheck is tested against,
  the list of real broadcasts with a documented outcome, how the maintainer checks the recordings,
  and the rebuilds made from the findings

## Architecture

- [Analysis model](architecture/analysis-model.md): how seizurecheck measures flashes, red flashes and
  scene changes under each rule set, with the limits, the algorithms, worked numbers and the
  source that decided each interpretation
- [Pattern model](architecture/pattern-model.md): how seizurecheck finds regular patterns and judges
  them under ITU-R, Ofcom, ISO and NHK/JBA, with the limits, the algorithm, the measured cost and
  the tests the implementation must generate

## Standards digests

One page per rule set: where to get the text, the clause numbers, the exact boundary wording, and
what the text leaves undefined with the record or open question that covers each gap. No standards
text is stored in the repository; ISO is restated, never quoted.

- [ITU-R BT.1702-3](standards/itu-r-bt-1702-3.md)
- [Ofcom guidance notes, Section 2, Annex 1](standards/ofcom-annex-1-2017.md)
- [WCAG Success Criterion 2.3.1](standards/wcag-2-3-1.md)
- [ISO 9241-391:2016](standards/iso-9241-391-2016.md)
- [Trace Center 2024 proposal](standards/trace-2024-proposal.md)
- [NHK/JBA guideline, 2020 revision](standards/nhk-jba-2020.md)

## Research notes

Facts gathered for the design, each with the date gathered, how it was gathered, and VERIFIED or
UNVERIFIED marks.

- [BT.2020 constant luminance](research/bt2020-constant-luminance.md): source clauses, reconstruction
  interpretation, analytic error bound and a standalone table-certificate generator
- [Linear transfer](research/linear-transfer.md): why the linear tag alone does not establish a
  display-light model
- [The colour tags issue 15 still refuses](research/remaining-colour-refusals.md): each remaining
  primaries, transfer and matrix code with the clause that defines it and why it has no verdict
- [Red flash definitions](research/red-flash-definitions.md): how standards and tools define a red
  flash
- [Flash measurement details](research/flash-measurement-details.md): what the standards leave open
  about measuring flashes, and the published sources for each gap
- [Risks the rules leave](research/risks-the-rules-leave.md): video that the limits can let
  through and that studies found provocative for some patients
- [Pattern hazards](research/pattern-hazards.md): the science and the rules on regular patterns
- [Pattern prototype](research/pattern-prototype.md): what a prototype of the pattern model
  measured on generated videos and on the reference clips, with the candidate values that lost
  and the definition of every generated test
- [Returned pixels under a pan](research/pan-returned-pixels.md): three readings for the pan
  across a photographed fence, the clips and numbers they were measured with, and what a later
  attempt has to explain
- [Motion prototype](research/motion-prototype.md): what was tried to keep motion out of the
  flash count, what each candidate measured on real footage, and why none was adopted
- [Motion, second attempt](research/motion-second-attempt.md): a shift test with a return test,
  its exact definition, what it measured, its cost, and the generated scenes a later reading has
  to keep failing
- [Motion, third attempt](research/motion-third-attempt.md): which condition of the second
  reading kept each false alarm, one shift for the whole picture in six forms, what each form
  measured, the pinned tests it fails, and the pairs of a flash and a motion that give the same
  frames
- [Motion, fourth attempt](research/motion-fourth-attempt.md): a flash measured on the luminance
  of a region in four forms, for false alarms from motion and for a flash that moves, what each
  measured, and the scenes each fails
- [Motion, eighth attempt](research/motion-eighth-attempt.md): three conditions that review a whole
  failure, the flicker that two of them pass, what each form clears, and what blocks a method
- [Motion, ninth attempt](research/motion-ninth-attempt.md): the limit for motion that the maker of the
  Harding FPA published, what clinical work says about moving patterns and text, a count without the shimmer of
  fine text, and why a share of motion can't mark a false alarm
- [A flash that moves](research/a-flash-that-moves.md): what each rule text says about a flash that
  moves, and counting along the motion, on regions, both, and by linking changes that overlap, each
  measured on scenes, Trace's verdicts and the footage
- [Language and decoding stack](research/language-and-decoding-stack.md): the language comparison
  and FFmpeg facts
- [Existing tools](research/existing-tools.md): Harding FPA, PEAT, IRIS and others, and how seizurecheck
  differs from IRIS
- [Expert reviews of December 2026](research/expert-reviews-2026-12.md): what each reviewer inspected,
  ran, left out and found before the first release
- [Interlaced presentation controls](research/interlaced-presentation/README.md): public repeat-bob controls and a pinned BWDIF counterexample
- [Trace test media](research/trace-test-media.md): what the Trace Center's test definitions
  contain, where they contradict themselves, and how far a prototype of the analysis model agrees
  with them
- [MPEG video samples of FFmpeg's test suite](research/mpeg-samples-of-ffmpegs-test-suite.md):
  what seizurecheck does with each MPEG-2 sample of FFmpeg's test suite, why each sample without a
  verdict has none, and how far its pictures agree with a second decoder
- [Needing no FFmpeg build of our own](research/ffmpeg-own-build.md): what each of the six FFmpeg
  patches needs upstream or in seizurecheck's own code, who publishes FFmpeg builds and why none fits
  yet, and the plan for retiring the helper repository
- [OpenSpec in this project](research/openspec-experiments/README.md): what OpenSpec costs and
  gives, a drift check, an overlap check, what the Spec reviewer finds, a trial of the generated
  skills, the alternatives, and a test of OpenSpec's verify step against the Spec reviewer, with
  the scripts to repeat them
- [Sources](research/sources.md): the bibliography

## Performance

- [Performance](performance.md): how to measure the speed and memory of the analysis, the benchmark
  that compares two builds, the tests that guard its results, and the figures of the latest
  measurement

## Releases

- [Releasing](releasing.md): what a release holds, how to cut one, how to rebuild an archive and
  compare it with a published one, and the results of the first release
- [First-release checklist](first-release-checklist.md): each gate of the first release with its
  evidence on a named commit, its open work or a change of the requirement that is not in
  force yet, and the commands that refresh the evidence

## Agent and contributor guidance

[agents/](agents/) holds the working rules for people and coding agents: the default workflow, specs
and records, testing, Rust style, dependencies, writing, local CI, issues, and what must never be
committed.

## Decision records

`adr/` holds one record per decision in [MADR 4](https://adr.github.io/madr/) form, numbered in the
order they were written. A record with `status: accepted` is in force. Each record says who decided:
martinfrancois, or a coding agent under a rule he set.

Some numbers have no record, such as 0091 or 0141. Pull requests prepared side by side were each
given a range of numbers, and not every range was used up. A skipped number never held a record,
so nothing is missing. `cargo xtask check-adr` fails when a record is not linked from this page.

Repository setup, written with the first commit:

- [ADR 0001](adr/0001-record-decisions-as-madr-4.md): decisions are recorded as MADR 4
- [ADR 0002](adr/0002-openspec-changes-with-a-decision-review-step.md): OpenSpec changes with a
  decision review step, narrowed by ADR 0353 and ADR 0542
- [ADR 0003](adr/0003-run-ci-checks-in-a-pinned-container-image.md): CI checks run in a pinned
  container image, narrowed by ADR 0373
- [ADR 0004](adr/0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md):
  macOS and Windows jobs run on demand while the repository is private, narrowed by ADR 0295
- [ADR 0005](adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md):
  dependency updates wait seven days and arrive in weekly bundles, superseded by ADR 0296,
  narrowed by ADR 0321
- [ADR 0006](adr/0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md): the
  Cargo workspace starts with a core library and a command-line crate

What seizurecheck claims and checks:

- [ADR 0007](adr/0007-definite-verdict-per-standard-and-version.md): a definite pass or fail per named standard and
  version
- [ADR 0008](adr/0008-standards-text-decides-over-harding.md): the standard's text decides where it disagrees with
  Harding FPA
- [ADR 0009](adr/0009-six-rule-sets-in-version-1.md): verdicts for all six rule sets in version 1, with ISO
  provisional, narrowed by ADR 0351 and ADR 0523
- [ADR 0351](adr/0351-the-iso-rule-set-follows-the-published-2016-text.md): the ISO rule set follows the
  published ISO 9241-391:2016, cites its clause numbers and is no longer provisional
- [ADR 0010](adr/0010-current-editions-only-one-wcag-choice.md): current editions only, one WCAG choice for 2.0 to 2.2
- [ADR 0012](adr/0012-regular-patterns-in-version-1.md): regular patterns are checked in version 1
- [ADR 0026](adr/0026-version-1-scope-files-in-verdicts-out.md): files in, verdicts out, narrowed by
  ADR 0366
- [ADR 0366](adr/0366-seizurecheck-finds-hazards-and-writes-no-corrected-copy-of-a-video.md):
  seizurecheck finds hazards and writes no corrected copy of a video, after version 1 too
- [ADR 0160](adr/0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md):
  a verdict judges the pictures, and the viewer warnings of Ofcom and ISO 9241-391 stay out of the
  report

How gaps in the standards are filled:

- [ADR 0014](adr/0014-fill-gaps-with-named-interpretations.md): named, documented interpretations
- [ADR 0015](adr/0015-four-step-procedure-for-interpretations.md): the four-step procedure that decides each one, narrowed by ADR 0256
- [ADR 0016](adr/0016-iso-red-flash-definition-for-broadcast-standards.md): the ISO red flash definition for ITU-R,
  Ofcom and NHK/JBA
- [ADR 0017](adr/0017-each-rule-set-keeps-its-own-boundaries.md): each rule set keeps its own boundaries
- [ADR 0021](adr/0021-viewing-condition-default-with-override.md): the WCAG viewing condition default and override, narrowed by ADR 0370
- [ADR 0070](adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md): a
  stated viewing condition is a screen in millimetres seen head-on, narrowed by ADR 0367,
  ADR 0369, ADR 0444, ADR 0445 and ADR 0590
- [ADR 0590](adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md):
  `--distance` can be a range; patterns are checked from every distance in it, and the flash windows
  of WCAG and the Trace proposal are measured from its two ends; narrows ADR 0070, narrowed by
  ADR 0574
- [ADR 0367](adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md):
  on a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176 for a known
  display, and the Trace proposal keeps the square with the area of a 10 degree circle; narrows
  ADR 0049 and ADR 0070; narrowed by ADR 0444 and ADR 0445
- [ADR 0445](adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md):
  on a stated screen WCAG also measures a rectangle as tall as the 10 degree circle and of its
  area standing up, and the Trace proposal standing up and lying down; narrows ADR 0070 and
  ADR 0367, narrowed by ADR 0574
- [ADR 0369](adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md): `--screen` and
  `--distance` take a number with its unit, `mm`, `cm`, `m` or `in`, to the micrometre; a
  diagonal is taken in the video's own shape; narrows ADR 0070, ADR 0106 and ADR 0362, narrowed by
  ADR 0442, ADR 0436 and ADR 0521
- [ADR 0442](adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md):
  a screen stated by its diagonal takes the fine end of the pattern band from the picture of the
  video's own shape and the coarse end from a 16:9 screen of that diagonal turned the other way
- [ADR 0370](adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md): `--shown-at`
  takes the size in CSS pixels at which a web page shows the file, and WCAG and the Trace
  proposal scale their CSS-pixel windows to it, narrowed by ADR 0431, ADR 0444 and ADR 0521
- [ADR 0022](adr/0022-pattern-viewing-distance-default.md): 3.2 picture heights for pattern checks, superseded by ADR 0339
- [ADR 0339](adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md): without a
  stated viewing condition the pattern band takes its fine end from 3.2 picture heights and its
  coarse end from 9, narrowed by ADR 0431 and ADR 0434
- [ADR 0429](adr/0429-a-portrait-or-square-video-keeps-the-landscape-default-display.md): a
  portrait or square video is judged on the same landscape default display, and the guide gives
  the settings for an upright phone
- [ADR 0431](adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md): without a
  stated viewing condition the pattern band takes its fine end from 3 picture heights, the
  closest preferred viewing distance of ITU-R BT.500-13
- [ADR 0035](adr/0035-extended-flashing-is-a-warning.md): flashing over 5 seconds is a warning until measured
- [ADR 0036](adr/0036-analyse-the-whole-frame.md): no overscan border is trimmed

How flashes are measured, summed up in the [analysis model](architecture/analysis-model.md):

- [ADR 0042](adr/0042-photometric-model-per-standard-and-content-type.md): from stored colour values to cd/m2, per rule set and kind of content;
  narrowed by ADR 0332, ADR 0333 and ADR 0562
- [ADR 0332](adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md):
  content that states a display gamma of 2.2, as a PNG with a `gAMA` chunk of 1 / 2.2 does, is
  measured with a 2.2 power where SDR video gets BT.1886; a stated gamma of 2.8 stays SDR video;
  narrowed by ADR 0346, ADR 0433 and ADR 0441
- [ADR 0433](adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md):
  a file that states a display gamma of 2.2 or 2.8 is measured with that power and on the BT.1886
  display of a television, a rule set fails when either fails, and each failure names its display;
  narrowed by ADR 0441 and ADR 0459
- [ADR 0459](adr/0459-measure-fields-on-the-same-displays-as-frames.md):
  measure fields on the same displays as frames
- [ADR 0452](adr/0452-trace-names-its-reading-of-sdr-video-as-television.md):
  a Trace verdict on SDR video names the reading that the file is SDR television, measured on
  the BT.1886 display, as its own interpretation with no lenient reading
- [ADR 0346](adr/0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md):
  a PNG whose `gAMA` chunk states a gamma FFmpeg names no transfer function for, such as
  1 / 1.8, gets no verdict instead of the sRGB reading, and so does one with two `gAMA` chunks
  or with one that is not four bytes long, narrowed by ADR 0424 and ADR 0441
- [ADR 0441](adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md):
  a PNG that states a gamma is measured with that power, on the sRGB curve, and with FFmpeg's
  display gamma and on a television where FFmpeg's tag names one; a rule set fails when any fails
- [ADR 0424](adr/0424-png-icc-profiles-are-recognised-by-their-contents.md):
  recognise the embedded sRGB and Display P3 profiles of Compact ICC Profiles v4 by their
  contents and refuse other profiles by name when they determine the colours; ADR 0611 does the same
  for an animated WebP and an AVIF; narrowed by ADR 0618
- [ADR 0618](adr/0618-an-icc-profile-is-recognised-by-its-primaries-and-curves.md): any ICC profile whose
  primaries and curves are those of sRGB or Display P3 within a small tolerance is recognised
- [ADR 0611](adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md):
  an animated WebP or AVIF with an ICC profile is measured with the colours of the profile, and gets no
  verdict where seizurecheck does not recognise it; narrowed by ADR 0617 and ADR 0618
- [ADR 0617](adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md): an MP4 or MOV video
  with an ICC profile follows the same rule
- [ADR 0621](adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md): the same for a
  profile inside the pictures of a Motion JPEG, JPEG 2000 or TIFF video, which all have to hold the same one
- [ADR 0435](adr/0435-a-screen-recording-states-the-srgb-curve-through-its-transfer-tag.md):
  a screen recording of a web page gets the sRGB curve by changing its transfer tag, as the
  recording guide shows, not through an option or a summary pointer
- [ADR 0278](adr/0278-cinema-white-p3-keeps-independent-colour-tags.md): cinema-white P3 keeps independent colour tags,
  native-white SDR/PQ measurements and an explicit HLG analysis refusal
- [ADR 0090](adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md): HDR
  signals end at their nominal peak, and their metadata is ignored; narrowed by ADR 0278, ADR 0279,
  ADR 0342 and ADR 0423
- [ADR 0342](adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md):
  a video whose Dolby Vision configuration states a base layer compatible with nothing, as
  profile 5 does, gets no verdict, and neither does profile 5 with another compatibility or a
  stream without a base layer; any other Dolby Vision file is measured on the base layer its
  configuration states, narrowed by ADR 0343 and ADR 0423
- [ADR 0343](adr/0343-the-stream-ffmpeg-takes-for-the-enhancement-layer-of-a-dolby-vision-pair-gets-no-verdict.md):
  the stream FFmpeg takes for the enhancement layer of a Dolby Vision video in two tracks gets
  no verdict, whatever its configuration says about a base layer
- [ADR 0423](adr/0423-hevc-frame-metadata-can-identify-dolby-vision-profile-5.md):
  HEVC without a configuration gets no verdict when a frame's metadata indicates Dolby Vision
  profile 5
- [ADR 0043](adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md): a transition reaches the critical difference within 66 ms, superseded by ADR 0194
- [ADR 0194](adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md): the 66 ms of a
  transition start at the first frame that shows the change, for luminance and red, with the
  measurements on Trace's lists, on real footage and of the cost, narrowed by ADR 0235 and ADR 0325
- [ADR 0235](adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md): WCAG luminance
  transitions follow qualifying extrema without a duration cutoff
- [ADR 0252](adr/0252-report-the-retained-wcag-red-trajectory-limits.md): report the retained
  WCAG red duration and endpoint restrictions while the colour trajectory decision remains open; narrowed by ADR 0280 and ADR 0291
- [ADR 0280](adr/0280-count-synchronized-single-channel-red-excursions.md) counts synchronized single-channel red excursions; narrowed by ADR 0291, which adds a count beside it
- [ADR 0291](adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md): WCAG red
  transitions also run between turning points of the red share R/(R + G + B), without a limit of
  time and whichever components change, beside the single-channel reading; a colour passed on
  the way to a turning point is still not compared; narrowed by ADR 0325, ADR 0334 and ADR 0500
- [ADR 0500](adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md): red transitions
  are counted a second time without starting again, so a red flash through four colours fails
- [ADR 0325](adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): ITU-R, Ofcom, ISO and
  NHK/JBA also count luminance and red flash transitions between turning points without a limit
  of time, red per pixel, next to the 66 ms, and a frame fails when either count breaks the
  limit; NHK/JBA scene changes keep the 66 ms alone; narrowed by ADR 0530 and ADR 0500
- [ADR 0071](adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md): a
  transition is dated at the frames in which the pixel changes
- [ADR 0044](adr/0044-count-runs-of-transitions-in-a-half-open-second.md): runs of transitions counted in a half-open second, superseded by ADR 0157
- [ADR 0157](adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md): a pixel's last direction expires after the counting window, so a run ends after a second without a transition and a time range reports the whole file's flash failures, narrowed by ADR 0173, ADR 0449, ADR 0235, ADR 0325, ADR 0269 and ADR 0274
- [ADR 0449](adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md): the leading-edge
  allowance of ITU-R and Ofcom is read leniently in either direction, at 334 ms and 360 ms measured
  on the frames' times, and Ofcom's 9 frames of the video answer for the measure alone
- [ADR 0045](adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md): flash area is the pixels that each exceed the limit, narrowed by ADR 0282
- [ADR 0282](adr/0282-bound-wcag-area-for-sequential-bursts.md): bound WCAG flash area for successive bursts
- [ADR 0046](adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md): the synchrony gate of the Trace 2024 rule set
- [ADR 0047](adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md): fast flashes merge under ISO and the Trace proposal, narrowed by ADR 0456
- [ADR 0456](adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md): ISO counts short bursts and merges fast flashes
- [ADR 0048](adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md): red flashes on linear light, counted apart from luminance, narrowed by ADR 0334 and ADR 0457
- [ADR 0457](adr/0457-report-red-transition-luminances.md) gives the luminances of a red transition
  and keeps the red test independent of luminance, narrowed by ADR 0601
- [ADR 0334](adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md):
  a saturated red has a red share of 0.8 or more in the content's own primaries or in BT.709
  primaries, and the red rule is read under each of the two tests apart, so that a red that
  counts in a BT.709 file counts as the same light in a wide-gamut one, apart from rounding at
  the limits, and no file that failed before passes, narrowed by ADR 0407 and ADR 0448
- [ADR 0067](adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md):
  red detection keeps code values and measures chromaticity only where it needs it, narrowed by
  ADR 0323
- [ADR 0068](adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md): a red
  flash rule holds only what differs from the luminance rule, narrowed by ADR 0210
- [ADR 0069](adr/0069-a-result-names-what-the-red-rule-rests-on.md): a result names what the red
  rule rests on
- [ADR 0210](adr/0210-red-distances-are-compared-on-the-exact-fractions.md): a red distance is
  compared on the exact fractions u' and v' are, not on their rounding
- [ADR 0049](adr/0049-flash-area-windows-scale-with-the-frame.md): flash area windows scale with the frame, narrowed by ADR 0367 and ADR 0444
- [ADR 0444](adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md): a flash
  window is the 10 degree field rounded up to whole pixels, so it holds every pixel the field
  reaches into, and the area limit stays a share of the field's own area; narrows ADR 0049,
  ADR 0070, ADR 0367 and ADR 0370
- [ADR 0050](adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md): the NHK/JBA limits in cd/m2, the relaxed tier and scene changes, narrowed by ADR 0211, ADR 0338 and ADR 0407
- [ADR 0407](adr/0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md): vivid red inside the luminance flash area refuses the NHK/JBA relaxed tier and fails rule 1 (3) at the three-flash limit
- [ADR 0338](adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md): a scene
  change continues the one before only when at least 80% of the frame goes the same way in both,
  so an inversion with parts in both directions always counts
- [ADR 0530](adr/0530-an-inversion-counts-however-long-it-takes.md): an inversion that undoes the
  change of the picture before it counts however long it takes; narrows ADR 0325
- [ADR 0211](adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md): NHK/JBA
  holds PQ and HLG content that stays at or below 200 cd/m2 to the numbers for SDR content, narrowed by ADR 0325
- [ADR 0051](adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md): the level and span of the extended-flashing warning, narrowed by ADR 0448 and ADR 0472
- [ADR 0448](adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md):
  red flashes count toward the extended-flashing warning, timed apart from luminance flashes, narrowed by ADR 0601
- [ADR 0472](adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md):
  flashing over the count limit on more than 1.5% of the frame counts toward the extended-flashing
  warning too
- [ADR 0149](adr/0149-extended-flashing-is-timed-on-whole-frames.md): how the extended-flashing warning is timed, and what a time range reads for it, narrowed by ADR 0157, ADR 0214 and ADR 0325
- [ADR 0150](adr/0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md): which conditions give a warning, and why near misses and a low frame rate don't, narrowed by ADR 0463, ADR 0531 and ADR 0533
- [ADR 0531](adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md): a pass says how large a flash came within the area limit, and when, without a warning
- [ADR 0533](adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md): a flash within the area limit that covers more than 0.006 sr of the view draws a warning
- [ADR 0052](adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md): the ITU-R boundary for flashes between bright images
- [ADR 0333](adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md): Ofcom and ISO 9241-391 take ITU-R's limit for flashes and stripes between bright images of HDR content, narrowed by ADR 0351
- [ADR 0055](adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md): WCAG's exemption for fine balanced patterns
- [ADR 0140](adr/0140-motion-stays-in-the-flash-count.md): motion stays in the flash count until a reading keeps what flashes failing, narrowed by ADR 0158
- [ADR 0156](adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md): a shift test with a return test keeps what flashes failing and is not adopted, and what a third attempt would need
- [ADR 0178](adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md): one shift for the whole picture passes flashes in every form and is not adopted, the pairs of a flash and a motion that give the same frames, and what a fourth attempt would need
- [ADR 0288](adr/0288-a-flash-measured-on-a-region-is-not-adopted.md): a flash measured on the luminance of a region, in place of the pixel, as a gate or added to it, passes small lights lit in turn or fails areas lit in turn, and is not adopted
- [ADR 0461](adr/0461-a-review-of-whole-failures-by-three-conditions-is-not-adopted.md): a review that clears a whole failure by its averaged picture, its motion and the light along the motion is not adopted, because one form passes moving detail that flickers and the other clears none of the harmless clips of the reference set that were run
- [ADR 0495](adr/0495-fine-balanced-changes-stay-in-the-count-along-the-motion.md): leaving fine balanced changes out of the count along the motion is not adopted, and neither is the motion limit that the maker of the Harding FPA published in 2004
- [ADR 0496](adr/0496-no-note-gives-the-share-of-a-failure-that-looks-like-motion.md): a failure doesn't name the share that looks like motion, because a laser grid reads higher than a harmless pan
- [ADR 0462](adr/0462-a-moving-flash-is-counted-by-linking-changes-that-overlap.md): proposes how a flash that moves gets counted. It changes no verdict; superseded by ADR 0465
- [ADR 0465](adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md): a flash on an object that moves fails when changes that overlap by more than half follow each other over the area and transition limits, narrowed by ADR 0600 and ADR 0601
- [ADR 0600](adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md): under the NHK/JBA guideline, a flash that moves passes above three flashes a second only while it is gentle, short and without vivid red
- [ADR 0601](adr/0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md): red transitions of the whole frame are linked in a count of their own, so a flash between a saturated red and an equally bright colour fails when it moves
- [ADR 0158](adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md): a luminance flash failure says how many of its transitions balance, and names that motion counts as flashing from an eighth on, narrowed by ADR 0166 and ADR 0289
- [ADR 0165](adr/0165-a-failure-says-which-interpretations-it-rests-on.md): a failure says which interpretations it rests on, for the lenient readings seizurecheck evaluates, and names the ones it does not evaluate, narrowed by ADR 0166, ADR 0355, ADR 0449 and ADR 0453
- [ADR 0166](adr/0166-report-sentences-name-an-interpretation-by-its-reading.md): a report sentence names an interpretation by the reading seizurecheck applies, with its identifier in parentheses, and the words of the motion note, narrowed by ADR 0289 and ADR 0355
- [ADR 0453](adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md): a fail whose every failure rests on the stricter side seizurecheck takes where the text is silent names that reading next to the verdict, in the summary and the HTML report; a choice of how to measure, or a reading that leaves out a rule the text states, is no stricter side
- [ADR 0289](adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md): the motion note says that a failure from motion alone may be a false alarm and that the flashing is real where an area lights up and goes dark in place, and the summary's line names both outcomes in one clause, narrowed by ADR 0355 and ADR 0362
- [ADR 0263](adr/0263-disclose-first-member-run-dating.md): disclose the prior-transition effect without claiming measured pass dependence
- [ADR 0159](adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md):
  the report names flashes on an object that moves across the picture, and on interlaced files
  flashes between the two fields, as not checked, narrowed by ADR 0362, ADR 0364, ADR 0463,
  ADR 0465 and ADR 0630
- [ADR 0264](adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md): explicit spatial-bob-repeat retains source field identity and exact timing, narrowed by ADR 0364, ADR 0368, ADR 0414, ADR 0425, ADR 0426, ADR 0622, ADR 0623, ADR 0624 and ADR 0626
- [ADR 0426](adr/0426-mpeg-program-streams-time-pictures-in-display-order.md): the MPEG-2 sequence and packet
  times give the fields of a program stream their times in display order
- [ADR 0364](adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md): an interlaced
  file the field model admits is measured as frames and as fields, a rule set fails when either
  fails, and each failure names the measurement that found it, narrowed by ADR 0631
- [ADR 0368](adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md): the field
  model reads the clock of MXF, MP4 and MOV files and the decoder's field order of each picture,
  and a file it refuses names the condition it does not meet, narrowed by ADR 0428, ADR 0414,
  ADR 0623, ADR 0624, ADR 0626, ADR 0628 and ADR 0630
- [ADR 0628](adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md): where
  FFmpeg gives no average frame rate for an MXF track, as with ProRes and Canopus HQ, the field model takes
  the rate the picture descriptor states
- [ADR 0623](adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md): Motion JPEG that codes
  each field as a picture is interlaced, and the field coded first is the first in time
- [ADR 0624](adr/0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md):
  uncompressed Avid video that stores one field after the other is interlaced, and the field stored first is the
  first in time
- [ADR 0626](adr/0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md): a picture that says
  that it holds two fields is interlaced where FFmpeg does not mark it, and only Canopus HQ, HQA and HQX, which
  state the order, have their fields measured, narrowed by ADR 0628
- [ADR 0428](adr/0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md): when a MOV, MP4 or MXF
  track states the other field order than the one measured, the report names flashes shown in
  that order as not checked, narrowed by ADR 0630
- [ADR 0425](adr/0425-h264-transport-streams-need-a-time-for-each-frame.md): H.264 frame pictures in a transport
  stream need a timestamp each and matching sequence timing
- [ADR 0414](adr/0414-the-field-model-admits-mpeg-2-field-pictures.md): the field model admits
  MPEG-2 frames coded as pairs of field pictures in timed containers, taking the field order from
  the parity of the first coded field picture and checking both pictures for pan-scan offsets
  and the 4:2:0 chroma layout
- [ADR 0193](adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md): every
  report links one page of what a pass does not cover, and a test ties the page to the code
- [ADR 0053](adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md): integer photometry and pixel counts, narrowed by ADR 0210 and ADR 0681
- [ADR 0054](adr/0054-one-pass-core-with-rule-sets-as-data.md): a one-pass core with rule sets as data
- [ADR 0059](adr/0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md): a frame owns 16-bit samples and is checked when it is built; narrowed by ADR 0246 and ADR 0396
- [ADR 0396](adr/0396-native-8-bit-planar-ycbcr-frame-storage.md): 8-bit planar Y'CbCr frames stay in native 8-bit planes with pooled buffer reuse, narrowed by ADR 0660
- [ADR 0660](adr/0660-a-dropped-frame-gives-its-planes-back-to-the-decoders-of-its-file.md): a dropped frame gives its planes back to the decoders of its file
- [ADR 0058](adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md): Y'CbCr becomes R'G'B' code values of the same depth and range; narrowed by ADR 0279
- [ADR 0279](adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md): BT.2020 constant luminance keeps its reconstruction curve,
  negative-input floor and positive headroom with bounded integer arithmetic
- [ADR 0056](adr/0056-repeat-subsampled-chroma-samples.md): subsampled chroma samples are repeated, not interpolated; narrowed by ADR 0246
- [ADR 0246](adr/0246-read-additional-chroma-layouts-with-sample-repetition.md): 4:1:1, 4:1:0 and 4:4:0
  keep their stored samples and use the existing chroma repetition rule, including odd edges
- [ADR 0057](adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md): luminance weights as the standards print them, chromaticity from the matrix WCAG prints; narrowed by ADR 0278
- [ADR 0064](adr/0064-the-frame-before-is-always-inside-the-lookback.md): the frame before is compared also when it is more than 66 ms old, superseded by ADR 0194
- [ADR 0065](adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md): how the counting stage stores its runs, with the measured memory and speed, narrowed by ADR 0165
- [ADR 0375](adr/0375-reuse-flash-measurements-while-their-inputs-agree.md) records when flash measurements share planes or run ring updates.
- [ADR 0381](adr/0381-count-mixed-flash-blocks-in-32-bits.md) records the measurements behind the 32-bit count of pixels in a flash-area block.
- [ADR 0066](adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md): what one failure is and which numbers it holds, narrowed by ADR 0532
- [ADR 0532](adr/0532-a-failure-reports-its-highest-count.md): a failure reports its highest count, tallied only near the limit
- [ADR 0086](adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md): how the NHK/JBA relaxed tier measures strength and duration, with the measured memory and speed, narrowed
  by ADR 0165
- [ADR 0087](adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md): a failure names the limit it breaks, and a pass through a relaxed tier is a warning, narrowed by ADR 0407
- [ADR 0088](adr/0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md): the command offers a rule set once the report can show its results, superseded by ADR 0147
- [ADR 0147](adr/0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md): the command offers every rule set, and a failure names its limit, narrowed by ADR 0472, ADR 0521 and ADR 0523
- [ADR 0089](adr/0089-the-flash-tests-analyse-within-a-memory-limit.md): the flash tests analyse within a memory limit, superseded by ADR 0118
- [ADR 0118](adr/0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md): the flash tests analyse without the pattern check within a 1.8 GB limit, narrowed by ADR 0187, ADR 0126, ADR 0157 and ADR 0325
- [ADR 0187](adr/0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md): the memory limit of the test analyses can be raised from the environment, narrowed by ADR 0190 and ADR 0305
- [ADR 0302](adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md): a 3840 by 2160 analysis under the pattern rule sets stays above 1 GB, with what it holds per pixel, narrowed by ADR 0323, ADR 0325, ADR 0326 and ADR 0571
- [ADR 0323](adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md): the code values of 8-bit video are kept in 8 bits, and a change for memory may make the analysis up to about 1% slower, narrowed by ADR 0359
- [ADR 0326](adr/0326-the-frame-map-is-built-one-direction-at-a-time.md): the frame map is built one direction at a time
- [ADR 0570](adr/0570-pixels-that-turned-together-share-one-red-history.md): pixels that turned together share one red history, 4 bytes per pixel and count
- [ADR 0571](adr/0571-what-the-flash-stages-still-hold-per-pixel.md): what the flash stages still hold per pixel, and why, narrowed by ADR 0680
- [ADR 0385](adr/0385-bound-pattern-area-before-classifying-motion.md) records the area and time bounds used to settle pattern results on multiple cores, narrowed by ADR 0387 and ADR 0402
- [ADR 0386](adr/0386-reuse-pattern-worker-buffers-across-frames.md) records the allocation cost of the detailed pattern checks on Linux, narrowed by ADR 0702.
- [ADR 0387](adr/0387-report-short-pattern-warnings-from-the-presence-map.md) records how the bounded check counts short exposures and reuses their pixel maps, narrowed by ADR 0391.
- [ADR 0391](adr/0391-replay-patterns-from-an-empty-map.md) records when detailed pattern checks can start later in the file, narrowed by ADR 0397.
- [ADR 0392](adr/0392-check-motion-history-before-shortening-pattern-replay.md) records what proves that older motion history no longer affects a result.
- [ADR 0394](adr/0394-share-the-worker-pool-with-pattern-scans.md) records how independent spatial checks use the same threads as flash analysis, narrowed by ADR 0398 and ADR 0651.
- [ADR 0397](adr/0397-keyframe-seeking-replay-and-still-capture.md): pattern replay and missing still capture seek backward to nearby keyframes with verification and sequential fallback, narrowed by ADR 0404.
- [ADR 0398](adr/0398-band-persistent-multi-frame-flash-batching.md): eligible whole-frame flash passes batch up to 7 consecutive frames per band to keep per-pixel state in L2 cache, narrowed by ADR 0401.
- [ADR 0401](adr/0401-all-six-band-persistent-batching-and-bit-sliced-counters.md): all-six flash passes batch up to 20 consecutive frames per band with 64-pixel bit-sliced counters and overlapped Phase 1b execution.
- [ADR 0680](adr/0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md): groups of frames count windows of up to 44 frames in bit slices, so video at 30 frames per second is analysed in groups where its width is a multiple of 64.
- [ADR 0683](adr/0683-the-last-frames-of-a-batch-stay-in-planes.md): the code values of the last frames of an all-six batch stay in planes for the next batch, until a frame is measured alone.
- [ADR 0684](adr/0684-the-queues-of-the-first-pass-hold-one-batch.md): 8 frames wait between the decoder and the first pass and 24 in front of its analysis, one batch and a few more; narrows ADR 0125, ADR 0573 and ADR 0642.
- [ADR 0402](adr/0402-quantized-row-major-pattern-bounding-and-compaction.md): pattern bounding scans quantized `i16` row-major tiles with proven hitting-set sampling, descending-edge Boyer-Moore probing and single-pass compaction, narrowed by ADR 0746.
- [ADR 0746](adr/0746-only-the-map-of-the-stripes-reads-lists-of-edges.md): with AVX2 a sift gives the strong runs of each line, the area comes from them alone, and only a frame that goes on to the map gets lists of edges; narrows ADR 0402
- [ADR 0403](adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md): whole-frame red-share cohorts certify lazily with bounded in-memory Level-2 verification while windowed WCAG stays eager, narrowed by ADR 0609 and ADR 0650.
- [ADR 0609](adr/0609-the-red-check-leaves-out-a-proof-that-can-spare-little.md): the red check leaves out the quick proof where the exact measurement reads at most four times as many frames
- [ADR 0650](adr/0650-the-red-check-looks-back-a-limited-way.md): the red check looks back a limited way
- [ADR 0690](adr/0690-a-rising-red-share-is-told-from-the-code-values.md): the red check tells a rising red share of 8-bit BT.1886 video from the code values, without the light of the pixel.
- [ADR 0740](adr/0740-a-colour-near-the-last-red-is-told-from-the-code-values.md): the red check tells from the code values that a pixel is still near its last saturated red, in one pass over a block with AVX2
- [ADR 0741](adr/0741-windows-are-tested-64-positions-at-a-time-from-counts-of-the-columns.md): the synchrony gate tests its windows 64 positions at a time from counts of the columns, on the packed set of pixels
- [ADR 0404](adr/0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md): parallel pattern replay runs up to four LPT-ordered workers on one shared Rayon pool with shared grey-code planes and guarded mid-stretch split trials, narrowed by ADR 0678, ADR 0685 and ADR 0710.
- [ADR 0642](adr/0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md): feature-film memory is bounded with disk-spilled streaming stills, per-block bit-sliced flash maps, shared replay scratch pools, glibc allocator tuning and a `film_speed` peak-RSS CI gate, narrowed by ADR 0605, ADR 0608, ADR 0672, ADR 0677, ADR 0684, ADR 0685, ADR 0701 and ADR 0710
- [ADR 0678](adr/0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md): three replay workers that measure batches for two photometric models get equal pools on 24 to 30 threads, because smaller ones measure the models one after the other; narrows ADR 0404
- [ADR 0685](adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md): Pass-1 pattern workers, replay concurrency, chunked scratch fan-out and idle-buffer release tighten the ADR 0404, ADR 0603, ADR 0642 and ADR 0651 limits for the second feature-film memory reduction, narrowed by ADR 0701, ADR 0710, ADR 0711, ADR 0712 and ADR 0744
- [ADR 0744](adr/0744-a-frame-far-back-in-the-pattern-queue-waits-without-its-planes.md): a frame behind a whole batch of waiting ones gives up its 16-bit luminance planes until a worker scans it, and a scanned frame gives them back; narrows ADR 0685
- [ADR 0701](adr/0701-blocks-from-128-kib-get-a-mapping-of-their-own.md): blocks from 128 KiB on get a mapping of their own under glibc, because an arena can refuse a larger one than its spare memory; narrows ADR 0642 and ADR 0685
- [ADR 0702](adr/0702-a-pattern-worker-drops-the-edge-lists-of-a-busy-frame.md): a pattern worker drops the edge lists of a busy frame every 16 frames, the undo lists of the relaxed tier shrink with the batches, and the chains of the exact pattern search go after 120 frames without one; narrows ADR 0386
- [ADR 0710](adr/0710-the-replay-measures-two-frames-at-a-time.md): the replay measures its frames in batches of 2 instead of 4, because the frames in work are the largest part of its memory; narrows ADR 0404, ADR 0642 and ADR 0685, narrowed by ADR 0713
- [ADR 0711](adr/0711-share-one-six-entry-map-buffer-pool-across-parallel-replay-workers.md): parallel replay workers share one 6-entry `MapBufferPool` without mid-batch trimming, cutting replay peak memory without sibling map eviction churn; narrows ADR 0685
- [ADR 0712](adr/0712-finish-pending-pass1-flash-counts-and-release-pass1-pools-before-replay.md): pending Pass-1 `SynchronyGate` flash counts finish at Pass-1 release so their gate buffers, run rings and kept twin or stand-in stages, plus `in_cells`, Pass-1 `map_pool` and decoder `plane_pool`, are freed before parallel replay starts; narrows ADR 0685
- [ADR 0713](adr/0713-a-replay-worker-reads-on-while-it-measures.md): a replay worker reads on while its threads measure a batch, because waiting for both halves of a step left threads idle; narrows ADR 0710
- [ADR 0376](adr/0376-reuse-pattern-measurements-on-repeated-pictures.md): repeated pictures reuse their frame maps while pattern and motion windows advance
- [ADR 0359](adr/0359-the-frame-map-built-one-direction-at-a-time-may-take-2-6-percent-more-time.md): the frame map built one direction at a time may take the 2.6% more time measured on four threads on the fast cuts clip, an exception to the 1% rule for this change only
- [ADR 0190](adr/0190-the-trace-tests-start-workers-in-proportion-to-the-test-memory-limit.md): the Trace tests start workers in proportion to the test memory limit
- [ADR 0305](adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md): the complete check takes the test memory limit from the machine
- [ADR 0447](adr/0447-an-8k-video-is-tested-under-the-trace-proposal-alone.md): an 8K video is tested in CI under the Trace proposal alone, against the same pictures at 3840 by 2160, and measured once under WCAG 2.3.1 too
- [ADR 0383](adr/0383-main-waits-for-linux-and-windows-before-requesting-macos-runners.md) records when a push to main requests macOS runners, narrowed by ADR 0410
- [ADR 0410](adr/0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md): a push to main reuses the run that passed on the same tree, narrowed by ADR 0471
- [ADR 0377](adr/0377-optimise-development-builds-of-the-cli-and-its-dependencies.md) records why the CLI and its dependencies use optimisation level one during development
- [ADR 0316](adr/0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md): the real footage runs beside the tests of the complete check where the memory holds both, and its output follows them, narrowed by ADR 0337, ADR 0534 and ADR 0572
- [ADR 0123](adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md): rule sets share a counting stage while their runs are the same
- [ADR 0153](adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md): what a time range's result means, and the margins the rule sets set around it, superseded by ADR 0157
- [ADR 0173](adr/0173-a-scene-change-failure-in-a-time-range-takes-its-area-from-its-frames-before-the-range-too.md): a scene-change failure in a time range takes its area from its frames before the range too
- [ADR 0124](adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md): work on a frame runs in bands of 16 rows, the same on any number of threads, narrowed by ADR 0181, ADR 0182 and ADR 0315
- [ADR 0181](adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md): sums over the whole frame are counted on the bands and carried down from band to band
- [ADR 0276](adr/0276-record-relaxed-tier-strength-on-row-bands.md): relaxed-tier strength records independent row bands after counting finishes
- [ADR 0277](adr/0277-reuse-completed-stripe-endpoint-marks-within-each-row.md): completed endpoint marks are reused within each row
- [ADR 0182](adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md): the pattern detector's per-pixel steps run on the bands
- [ADR 0315](adr/0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md): the reading of bounded flat stripes runs on the bands

How regular patterns are measured, summed up in the [pattern model](architecture/pattern-model.md):

- [ADR 0093](adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md): which rule sets judge patterns, and the limits of each
- [ADR 0094](adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md): stripes count when they differ by the flash critical difference, narrowed by ADR 0333
- [ADR 0095](adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md): stripe pairs count between 0.41 and 18.5 cycles per degree, narrowed by ADR 0339, ADR 0451 and ADR 0431
- [ADR 0096](adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md): patterns are chains of edges along scan lines, with the regularity tolerance, narrowed by ADR 0175, ADR 0207, ADR 0219, ADR 0237, ADR 0245, ADR 0247 and ADR 0283
- [ADR 0097](adr/0097-checkerboards-are-not-counted.md): checkerboards are not counted, narrowed by ADR 0209
- [ADR 0098](adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md): a pattern counts after half a second on screen, narrowed by ADR 0292
- [ADR 0214](adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md): the last frame lasts as long as the file says, and after a time range until the end of the margin after it
- [ADR 0099](adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md): pattern area is the pixels of one connected pattern, narrowed by ADR 0175
- [ADR 0100](adr/0100-pattern-motion-classes-from-polarity-flips.md): stationary, changing and flowing patterns, narrowed by ADR 0176, ADR 0177, ADR 0179, ADR 0167, ADR 0226, ADR 0281 and ADR 0292
- [ADR 0116](adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md): a short pattern is one that left before its time on screen
- [ADR 0117](adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md): turning patterns and pans across unequal stripes stay partly changing, narrowed by ADR 0175
- [ADR 0293](adr/0293-returned-pixels-keep-counting-under-a-pan.md): returned pixels keep counting under a pan across an irregular fence, and three readings that leave them out are not adopted
- [ADR 0126](adr/0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md): the
  pattern scan hands out 16 lines of a direction at a time, so it runs on bands of rows, narrowed by
  ADR 0434
- [ADR 0175](adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md): a
  tile at the edge of a pattern counts toward the pattern next to it
- [ADR 0176](adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md): a flip whose stripe
  keeps both its ends is a reversal, so a reversing pattern's end tiles are changing
- [ADR 0177](adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md):
  a flowing tile is changing when the tile its stripes continue into turns back, so an
  oscillating pattern's end tiles are changing
- [ADR 0179](adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md): a
  tile whose stripes move to and fro is changing, so an oscillating pattern is changing
  whatever the width of its stripes
- [ADR 0180](adr/0180-changing-unless-shown-still-is-not-adopted.md): calling a tile changing
  unless it is shown still is not adopted, with the counts of still patterns it fails
- [ADR 0167](adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md): a tile
  is changing when the edges of its neighbourhood turn, and flows only with edges that agree,
  so slow oscillations, zooms and stripes that change width are changing, narrowed by ADR 0207,
  ADR 0218, ADR 0220, ADR 0226, ADR 0269, ADR 0274, ADR 0292 and ADR 0434
- [ADR 0434](adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md): the frame
  map holds the distances to the ends of a stripe in 16 bits and a chain's period in 20, so a
  still grating of stripes wider than 510 pixels is stationary
- [ADR 0269](adr/0269-retain-observed-turns-only-while-their-support-corresponds.md): retain
  observed turns only while their support corresponds, with a separate finite range lookback,
  narrowed by ADR 0274
- [ADR 0270](adr/0270-unbounded-retained-turns-extend-failures-into-still-patterns.md): unbounded
  retained turns extend changing failures into a stationary suffix
- [ADR 0207](adr/0207-an-edge-lies-at-the-middle-between-its-two-stripes.md): an edge lies at
  the first sample past the middle between its two stripes, so a still pattern whose edges
  compression makes sharper and softer stays stationary
- [ADR 0209](adr/0209-a-pixel-takes-the-diagonal-chain-of-the-pixel-beside-it-in-the-checkerboard-test.md):
  a pixel takes the diagonal chain of the pixel beside it in the checkerboard test, so a
  checkerboard of squares of 2 pixels is not counted
- [ADR 0218](adr/0218-an-edge-counts-where-it-arrives-when-the-pixel-it-left-turns-across-the-line.md):
  an edge counts where it arrives when the pixel it left turns across the line, so coarse
  stripes in bands that jump opposite ways are changing
- [ADR 0219](adr/0219-a-stripe-that-the-side-of-a-pattern-cuts-joins-its-chain-at-any-width.md):
  a stripe that the side of a pattern cuts joins its chain at any width, so a pattern's area
  does not depend on how wide its outer stripes are cut
- [ADR 0220](adr/0220-a-tile-turns-when-the-way-its-edges-went-over-the-window-turns.md): a
  tile turns when the way its edges went over the window turns, so most slanted stripes that move
  by half a pixel or slowly are changing
- [ADR 0226](adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md): a tile
  whose stripes step one way and back within 0.5 s is changing, so stripes that pulse in place
  are changing and a fade, a cut or one step is not, narrowed by ADR 0239
- [ADR 0237](adr/0237-follow-the-rows-of-a-turned-dot-lattice.md): follow the rows of a turned square lattice of separated dots, narrowed by ADR 0285
- [ADR 0239](adr/0239-follow-pulsing-stripes-two-samples.md): follow a pulse two samples along its stripe, narrowed by ADR 0244 and ADR 0455
- [ADR 0244](adr/0244-count-single-sample-pulses.md): count single-sample pulses with agreeing neighbours
- [ADR 0694](adr/0694-a-pulse-counts-for-a-rule-set-only-by-its-own-count.md): a pulse counts for a rule set only by its own count, so NHK/JBA gets the same result alone and beside ITU-R BT.1702-3
- [ADR 0455](adr/0455-count-a-displayed-pulse-during-a-pan.md) counts a displayed pulse during a pan
- [ADR 0273](adr/0273-scan-retained-pattern-support-on-bands.md): scan retained pattern support on independent bands
- [ADR 0274](adr/0274-read-motion-evidence-in-its-observation-frame.md): read completed motion evidence in its observation frame and date expiry from that observation
- [ADR 0281](adr/0281-count-observed-turns-of-bounded-flat-stripes.md) counts observed turns of bounded flat stripes on both axes, read on the bands since ADR 0315
- [ADR 0283](adr/0283-measure-full-frame-textured-stripes-in-held-pictures.md) measures full-frame textured stripes in held pictures
- [ADR 0285](adr/0285-measure-rows-inside-a-held-dot-rectangle.md) measures connected rows inside a held dot rectangle
- [ADR 0292](adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md): turns and returned pixels do not count where the sums of grey code values show the stripes unchanged, which passes stationary stripes in MPEG-2 encodes, narrowed by ADR 0451
- [ADR 0272](adr/0272-rotate-stripe-level-rows-before-reading.md): rotate stripe-level rows before reading the predecessor
- [ADR 0245](adr/0245-follow-the-verified-dot-row-for-coherence.md): use the verified dot-row pitch for coherence
- [ADR 0247](adr/0247-check-coherence-on-adjacent-diagonal-lines.md): check coherence on adjacent diagonal scan lines
- [ADR 0451](adr/0451-pixels-between-shifted-rows-stay-in-their-stripes.md): pixels between
  single rows or columns that lie a pixel or two apart stay in their stripes, so single rows that
  go a pixel opposite ways fail as bands of 8 rows do

The program:

- [ADR 0013](adr/0013-command-line-program-with-a-library.md): a command-line program with a library inside,
  narrowed by ADR 0679
- [ADR 0582](adr/0582-one-library-function-checks-a-file.md): one library function checks a file from
  its path to the report, and the command adds its options, the summary and the report files,
  narrowed by ADR 0679
- [ADR 0406](adr/0406-the-library-crates-are-not-published-before-1-0-0.md): the library crates
  are not published before 1.0.0 and have no stability promise, narrowed by ADR 0679
- [ADR 0632](adr/0632-the-library-is-called-seizurecheck.md): the library is called `seizurecheck`, and its
  messages name a setting while the command adds the option, narrowed by ADR 0679
- [ADR 0583](adr/0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md): from 1.0.0 the
  library promises the check of a file and reading its report, and the crates stay unpublished,
  superseded by ADR 0679
- [ADR 0679](adr/0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): seizurecheck is a
  command-line tool, and version 1.0.0 promises its options, exit codes and JSON report and no Rust library
- [ADR 0027](adr/0027-command-defaults-exit-codes-and-report.md): default checks, exit codes and the report,
  narrowed by ADR 0356, ADR 0521 and ADR 0523
- [ADR 0028](adr/0028-html-report-follows-the-owners-ui-standards.md): the HTML report's contrast and themes
- [ADR 0253](adr/0253-trace-focus-shows-the-first-reported-failing-frame.md): Trace display focus selects the densest failing-pixel window
  at the first reported frame, without changing the area or verdict
- [ADR 0060](adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md): the JSON
  report's generated schema and what counts as a breaking change, narrowed by ADR 0329,
  ADR 0631 and ADR 0730
- [ADR 0720](adr/0720-the-report-of-version-1-0-0-has-schema-version-4-1.md): the report of version 1.0.0
  has schema version 4.1, superseded by ADR 0732
- [ADR 0732](adr/0732-the-report-of-version-1-0-0-has-schema-version-5-0.md): the report of version 1.0.0
  has schema version 5.0, because the identifiers of the rule sets changed, narrowed by ADR 0730
- [ADR 0061](adr/0061-report-crate-has-its-own-input-model.md): the report's own input model, which
  refuses contradictions
- [ADR 0062](adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md): the HTML
  report as one templated file, with still frames from the caller and charts in SVG
- [ADR 0161](adr/0161-a-release-links-the-decision-records-at-its-tag.md): a release links the
  decision records at its tag, any other build at `main`
- [ADR 0063](adr/0063-still-frame-outline-is-a-white-and-a-black-stroke.md): the outline on a
  still frame, a white and a black stroke
- [ADR 0106](adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md):
  the command takes one file, and options for rule sets, viewing and reports, narrowed by ADR 0356,
  ADR 0369, ADR 0370, ADR 0521, ADR 0523 and ADR 0731
- [ADR 0523](adr/0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md): an identifier
  of a rule set names the document and the rule, and `--rule-set` selects by it, narrowed by ADR 0731
- [ADR 0731](adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md): an identifier
  of a rule set names one edition, such as `ofcom-2017`, and never moves to another
- [ADR 0107](adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md):
  a run that does not finish its check exits with 2 and writes no report, narrowed by ADR 0336,
  ADR 0356, ADR 0413, ADR 0503, ADR 0520 and ADR 0521
- [ADR 0503](adr/0503-the-analysis-starts-beside-the-first-fingerprint.md): the blocks of the file are
  hashed before the analysis and its fingerprint is taken beside it; narrows ADR 0107, narrowed by ADR 0675
- [ADR 0521](adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): exit
  code 2 for a refused file and 3 for a run that could not finish
- [ADR 0551](adr/0551-the-self-test-runs-the-program-on-encoded-reference-clips.md): the self-test
  runs the program itself on encoded clips of the reference set that are built into it
- [ADR 0550](adr/0550-the-pipeline-example-is-a-node-program-that-reads-standard-output.md): the
  example of the pipeline page is a Node program that reads the report from standard output, and
  lets only a pass with nothing left to read through without a person, narrowed by ADR 0630
- [ADR 0520](adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md): a reader that
  stops early, as `head` does, changes neither the exit code nor the reports, narrowed by ADR 0606
- [ADR 0336](adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md):
  the report is written to a new temporary file beside its destination, narrowed by ADR 0521
- [ADR 0413](adr/0413-a-report-path-is-checked-before-the-file-is-read.md): a report path whose
  directory takes no file is refused before the file to check is read, narrowed by ADR 0521
- [ADR 0356](adr/0356-a-run-writes-the-html-report-without-being-asked.md): a run writes the
  HTML report without being asked, in the working directory or else the temporary directory, and
  `--no-html` turns it off, narrowed by ADR 0362, ADR 0521 and ADR 0606
- [ADR 0605](adr/0605-the-pictures-of-the-report-leave-a-full-disk.md): the pictures that wait for
  the HTML report go from the disk into memory when a write fails, so they take no room from the reports,
  narrowed by ADR 0603, ADR 0674 and ADR 0675
- [ADR 0606](adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md): an HTML report nobody
  asked for that takes the room of the summary is removed, and the rest of the summary is written
- [ADR 0108](adr/0108-still-frames-come-from-a-second-pass-over-the-file.md): still frames come
  from a second pass over the file, narrowed by ADR 0356, ADR 0385, ADR 0393, ADR 0397,
  ADR 0454, ADR 0511 and ADR 0671
- [ADR 0454](adr/0454-a-failure-shows-its-first-and-its-last-frame.md): a failure shows its first
  frame and, when it lasts more than one frame, its last frame, each captioned with which it is,
  narrowed by ADR 0671
- [ADR 0671](adr/0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md): the replay of
  the patterns hands out the last frame of a pattern failure for its still frame
- [ADR 0700](adr/0700-a-search-reads-every-line-at-once-where-the-frame-before-needed-them.md): the
  search for stripes reads every line at once where the frame before needed them
- [ADR 0511](adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md): the HTML
  report marks the pixels over the limit at a failure's first frame, from a second count of the
  frames before it, or says why it does not, narrowed by ADR 0675
  and ADR 0676
- [ADR 0676](adr/0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md): the pixels of a second
  count up to 2% from the check are marked, and the caption gives both counts
- [ADR 0675](adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md): each worker of the
  replay that has ended leaves room to count one stretch of the marked pixels, and the HTML report is
  written meanwhile; narrows ADR 0503, ADR 0511 and ADR 0605
- [ADR 0591](adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md): a map
  for each rule set adds up the transitions it took into account in each part of the picture;
  narrows ADR 0572, narrowed by ADR 0576 and ADR 0608
- [ADR 0608](adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md): the map reads
  which runs start from the count, and keeps nothing for a pixel; narrows ADR 0591 and ADR 0642
- [ADR 0670](adr/0670-the-still-frames-are-compressed-at-the-fast-level.md): the still frames of
  the HTML report are compressed at the fast level of the `png` crate
- [ADR 0672](adr/0672-the-pictures-of-the-html-report-are-encoded-ahead-of-the-writer.md): threads
  read and encode the pictures of the HTML report shortly before the writer needs them; narrows
  ADR 0642, narrowed by ADR 0677
- [ADR 0677](adr/0677-the-pictures-of-the-html-report-are-read-side-by-side.md): the store of
  the pictures lets these threads, now up to eight, read at the same time, which helps on Unix;
  narrows ADR 0642 and ADR 0672
- [ADR 0393](adr/0393-keep-thumbnails-for-the-html-report.md) records which thumbnails the CLI
  retains for the HTML report, narrowed by ADR 0454, ADR 0671 and ADR 0674.
- [ADR 0674](adr/0674-pictures-on-the-disk-do-not-count-as-memory.md): the pictures for the HTML report
  that wait on the disk have no limit but its room; narrows ADR 0393 and ADR 0605
- [ADR 0418](adr/0418-estimate-progress-across-passes.md) explains how the command estimates
  progress when it discovers more work during analysis, narrowed by ADR 0520
- [ADR 0335](adr/0335-messages-printed-to-a-terminal-replace-control-characters.md): messages
  printed to a terminal replace control characters with their escapes, narrowed by ADR 0356 and
  ADR 0362
- [ADR 0109](adr/0109-command-tests-write-animated-png-inputs.md): the command's tests write
  animated PNG files as their input, narrowed by ADR 0170
- [ADR 0110](adr/0110-the-report-says-where-the-cores-result-is-incomplete.md): the report says
  where the core's result is incomplete, narrowed by ADR 0165, ADR 0148, ADR 0147, ADR 0149,
  ADR 0532, ADR 0248 and ADR 0521
- [ADR 0248](adr/0248-whole-video-counts-require-the-rules-area.md): whole-video counts require
  the rule's area and disclose saturated history, narrowed by ADR 0532
- [ADR 0148](adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md): the mapping
  matches the core's enums without a wildcard arm
- [ADR 0111](adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md): what
  the decoder decided is an interpretation of every verdict
- [ADR 0255](adr/0255-typed-unsupported-decoding-is-not-damage.md): preserve typed unsupported
  decoding as not read, separate from damage
- [ADR 0112](adr/0112-ffmpeg-is-named-in-the-help-with-its-licence.md): the help names FFmpeg and
  its licence
- [ADR 0113](adr/0113-only-the-selected-rule-sets-are-analysed.md): only the selected rule sets
  are analysed, narrowed by ADR 0523
- [ADR 0114](adr/0114-the-summary-uses-the-words-of-the-html-report.md): the summary uses the
  words of the HTML report, narrowed by ADR 0355 and ADR 0362
- [ADR 0355](adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md):
  the summary gives the answer first, the first failure of each rule set with one value per line,
  and leaves the interpretations, the lenient readings, the evidence notes and the light model to
  the reports, narrowed by ADR 0362, ADR 0453 and ADR 0431
- [ADR 0362](adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the
  summary is one aligned row per rule set by short name, in the reader's order that every output
  takes, with a bold answer, coloured symbols and a footer of labelled values, narrowed by ADR 0369,
  ADR 0430, ADR 0453 and ADR 0431
- [ADR 0430](adr/0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md):
  the reports and the summary state the frame count, the frame rate on whose grid every frame
  sits, the scan, the codec and the container
- [ADR 0437](adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md): a
  time in the reports gives its frame number on the grid of the frame rate and the timecode the
  file's start timecode counts to, and `--from` and `--to` take a timecode or a frame number
- [ADR 0630](adr/0630-one-list-with-ids-names-everything-a-pass-leaves-out.md): one list with an
  id per entry names everything in a file that a pass leaves out, and the pipeline program decides
  by it
- [ADR 0631](adr/0631-the-report-says-one-thing-in-one-way.md): in the JSON report `end` is the last
  frame and `until` the first one after, every field is always there, and identifiers and fixed
  values are stable while texts are for people, narrowed by ADR 0730
- [ADR 0491](adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md):
  `video.duration` is one pass of an animated image, `video.loop_duration` the loop it was analysed
  as, and each time names its pass
- [ADR 0032](adr/0032-tool-version-and-analysis-version-per-standard.md): a tool version plus an analysis version per
  standard, narrowed by ADR 0158, ADR 0329, ADR 0463, ADR 0679 and ADR 0730
- [ADR 0154](adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md): `--from` and
  `--to` check a time range, and every output says that its verdicts cover the range only,
  narrowed by ADR 0355, ADR 0362, ADR 0409, ADR 0437 and ADR 0521
- [ADR 0409](adr/0409-a-range-that-ends-after-the-file-checks-to-the-end.md): a range that ends
  after the end of the file checks to the end and states the end of the file, while a range that
  starts after it still gets no verdict, narrowed by ADR 0521
- [ADR 0033](adr/0033-no-telemetry.md): no telemetry
- [ADR 0029](adr/0029-the-first-name-joined-pse-and-check-in-one-word.md): the first name, superseded by ADR 0328
- [ADR 0328](adr/0328-the-name-is-seizurecheck.md): the name is seizurecheck, with the tagline "find
  flashes in videos that can trigger seizures" wherever the name stands alone
- [ADR 0125](adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md): the
  command analyses on one thread per processor, the core on one unless asked; narrowed by ADR 0200,
  ADR 0385, ADR 0573, ADR 0580, ADR 0395, ADR 0603 and ADR 0684
- [ADR 0580](adr/0580-an-analysis-is-set-up-in-one-call.md): an analysis gets its time range,
  threads and memory budgets when it is set up, in one call
- [ADR 0581](adr/0581-an-error-leaves-its-cause-to-source.md): an error of the libraries leaves its
  cause to `source()`, and the command writes the whole chain
- [ADR 0640](adr/0640-a-panic-in-one-replay-thread-sends-the-others-away.md): a panic in one replay
  thread sends the others away and reaches the caller, where the check used to wait for ever
- [ADR 0128](adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md): commands
  that run side by side share the processors equally
- [ADR 0129](adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md): a test
  analysis takes its memory's share of the processors, narrowed by ADR 0187 and ADR 0157
- [ADR 0337](adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md):
  the command estimates the memory an analysis needs and gives no verdict before it starts when
  the machine has less; narrows ADR 0316, narrowed by ADR 0421, ADR 0521,
  ADR 0522, ADR 0534, ADR 0572 and ADR 0737
- [ADR 0737](adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md): a
  reading of its own sizes the first pictures with limited decoders, so a picture far too large for the
  memory is refused before a decoder takes memory for it. A file keeps the result it had or ends with exit
  code 3; narrows ADR 0337
- [ADR 0572](adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md): the
  memory estimates are for an analysis in one pass, measured again for 0.5.0, and the command uses
  spare memory for speed; narrows ADR 0316, ADR 0337 and ADR 0380, narrowed by
  ADR 0522, ADR 0534, ADR 0574, ADR 0576, ADR 0591, ADR 0603, ADR 0651 and ADR 0652
- [ADR 0534](adr/0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md): the
  estimate for flashing video has a frame-rate term of its own, and both estimates count what a
  failure's count past the limit keeps; narrows ADR 0316, ADR 0337, ADR 0380 and
  ADR 0572, narrowed by ADR 0576
- [ADR 0522](adr/0522-the-memory-limit-is-stated-in-mb-or-gb.md): `--memory` takes a size in MB or
  GB, with the unit in the value; narrows ADR 0337 and ADR 0572
- [ADR 0573](adr/0573-the-frames-decoded-ahead-are-limited-in-bytes.md): the queue of decoded
  frames holds eight frames or 425 MB, whichever is less, and at least one frame; narrows ADR 0125, narrowed
  by ADR 0684
- [ADR 0574](adr/0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md): the memory
  estimates count a rule set once for each 10 degree field it measures on a stated screen; narrows
  ADR 0445, ADR 0572 and ADR 0590, narrowed by ADR 0576
- [ADR 0575](adr/0575-each-rule-set-alone-stays-below-the-second-estimate-at-240-frames-per-second.md): the
  second memory estimate keeps 10 bytes per pixel for each frame per second above 60, measured under
  each rule set at 240 frames per second, narrowed by ADR 0576
- [ADR 0576](adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
  a memory estimate falls when a change removed the memory it was measured for, a peak is the highest
  from one to 24 threads, and every figure is measured again; narrows ADR 0534, ADR 0572, ADR 0574,
  ADR 0575 and ADR 0591, narrowed by ADR 0651 and ADR 0652
- [ADR 0651](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md):
  with more memory than the second estimate, a parallel pass that holds few frames at once goes
  several times faster than one pass; narrows ADR 0394, ADR 0572 and ADR 0576, narrowed by ADR 0685
  and ADR 0661
- [ADR 0652](adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md): the command warns
  while the analysis runs when two frames come so close together that ISO 9241-391 needs a count of its
  own, and four rule sets alone get a higher second estimate; narrows ADR 0572, ADR 0576 and ADR 0603
- [ADR 0421](adr/0421-read-the-memory-allowance-before-hashing-the-video.md) explains why the
  command reads available memory before hashing the input, narrowed by ADR 0521.

Platform, language and decoding:

- [ADR 0018](adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md): processor only, with a CI benchmark,
  narrowed by ADR 0127, ADR 0405 and ADR 0693
- [ADR 0127](adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md): the
  benchmark fails when the head takes a quarter longer than the base, narrowed by ADR 0405
- [ADR 0405](adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md): feature-film
  speed is guarded by fast structural tests in `ci/run` and a pinned-baseline ABBA `film_speed`
  benchmark workflow on code pull requests, main pushes and nightly, narrowed by ADR 0604,
  ADR 0607 and ADR 0693
- [ADR 0604](adr/0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md): the
  speed check measures its pinned baseline with programs written for it, from a commit named beside
  it, and fails when the two sides analyse different pictures; narrows ADR 0405
- [ADR 0607](adr/0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md): a second
  speed check compares the time, the processor time and the busiest threads of the whole command on a
  public film with the pinned baseline; narrows ADR 0405
- [ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md): in
  version 1.0.0 a check of a two-hour film takes less than 16 minutes with all six rule sets and less
  than 15 with Ofcom alone, and time comes before memory; narrows ADR 0018 and ADR 0405
- [ADR 0311](adr/0311-the-core-crate-is-built-as-one-codegen-unit-in-release-builds.md): release
  builds compile `seizurecheck-core` as one codegen unit, so that where code sits in the crate does
  not decide what the compiler inlines into the analysis
- [ADR 0023](adr/0023-rust-for-the-core.md): Rust
- [ADR 0681](adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md): explicit vector
  instructions come from the crate `wide`, on x86-64 only, next to the plain loop; narrowed by ADR 0739
- [ADR 0739](adr/0739-hot-loops-have-a-second-form-for-avx2-chosen-while-the-program-runs.md): hot loops
  may have a second form for AVX2 through the crate `fearless_simd`, chosen while the program runs
- [ADR 0024](adr/0024-ffmpeg-built-in-behind-a-small-interface.md): a pinned FFmpeg built in, behind a small interface
- [ADR 0025](adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md): meeting FFmpeg's LGPL
- [ADR 0341](adr/0341-a-release-links-the-ffmpeg-source-on-the-release-page-of-its-build.md): a
  release links the FFmpeg source on the release page of its build and holds its patches
- [ADR 0543](adr/0543-moving-the-ffmpeg-pin-verifies-where-the-archives-were-built.md): moving the
  FFmpeg pin verifies where the archives were built
- [ADR 0344](adr/0344-the-linux-archives-carry-a-copy-of-musls-notice-from-the-repository.md): the
  Linux archives carry musl's notice from a copy in the repository, checked when Rust moves
- [ADR 0030](adr/0030-ffmpeg-helper-repo-and-platform-verification.md): a public FFmpeg helper repository while
  private, narrowed by ADR 0297
- [ADR 0321](adr/0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md):
  a release of the own FFmpeg build may be pinned without the seven-day wait when the pinning pull
  request tests it, and every patch of the build has an issue that tracks its upstream state,
  narrowed by ADR 0330
- [ADR 0330](adr/0330-an-ffmpeg-point-release-with-a-memory-fix-skips-the-wait-and-renovate-opens-it-at-once.md):
  a point release of FFmpeg that fixes a memory error in a part the build enables is a security
  fix and skips the wait; the helper repository's Renovate is set to open every FFmpeg point
  release at once so it can be checked
- [ADR 0020](adr/0020-apache-2-0-licence.md): Apache-2.0
- [ADR 0072](adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md): the pinned
  FFmpeg build is fetched and checked by `cargo xtask fetch-ffmpeg`, narrowed by ADR 0136
- [ADR 0073](adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md): the decoding
  interface, one type that is an iterator of frames; narrowed by ADR 0642
- [ADR 0074](adr/0074-pixel-formats-are-read-through-ffmpegs-own-description.md): one reader for
  every pixel format a frame can hold; narrowed by ADR 0246
- [ADR 0075](adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md): colour tags as
  stated, unknown ones refused, missing ones filled in by a fixed rule; narrowed by ADR 0192,
  ADR 0196, ADR 0197, ADR 0249, ADR 0260, ADR 0275, ADR 0278, ADR 0279, ADR 0332, ADR 0346,
  ADR 0424, ADR 0440, ADR 0441, ADR 0506, ADR 0562, ADR 0611, ADR 0617 and ADR 0621
- [ADR 0563](adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md): where
  the picture size changes partway, every picture is enlarged to the size of the largest one;
  narrowed by ADR 0613, ADR 0614 and ADR 0622
- [ADR 0613](adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md): where
  the shape of the picture changes too, the frames have the shape of the screen; WCAG and Trace get each
  picture with black beside it, the other rule sets get it stretched; narrows ADR 0563;
  narrowed by ADR 0614 and ADR 0622
- [ADR 0614](adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md): a video whose
  colour tags change is analysed once in each colour description, with the other pictures converted to it, and a
  failure counts where it reaches a part stored in that description; narrows ADR 0192, ADR 0196,
  ADR 0563 and ADR 0613; narrowed by ADR 0506 and ADR 0622
- [ADR 0622](adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md): where
  the pictures of interlaced video change their size, shape or colours, the frames are enlarged woven, and each
  field after it is taken out of the stored picture; narrows ADR 0264, ADR 0563, ADR 0613 and ADR 0614
- [ADR 0562](adr/0562-an-animated-image-without-colour-tags-is-read-as-srgb.md): an animated image
  that states no colours, such as a lossy WebP or an AVIF, is read as sRGB and not as television
- [ADR 0249](adr/0249-map-smpte432-to-p3-d65.md): SMPTE432 names P3-D65 primaries
  without changing the transfer function, matrix or range; narrowed by ADR 0260, ADR 0275 and ADR 0278
- [ADR 0260](adr/0260-fcc-is-an-independent-matrix-with-stated-primaries.md): FCC has independent
  weights and requires stated primaries
- [ADR 0275](adr/0275-ycgco-uses-its-equal-depth-integer-inverse.md): equal-depth YCgCo uses
  its integer inverse and requires stated primaries
- [ADR 0076](adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md): transparent pixels on
  a white or black backdrop, narrowed by ADR 0331
- [ADR 0331](adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md): a
  WebM or Matroska video whose opacity is a second coded picture beside each frame is refused
- [ADR 0077](adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md): exact frame
  times from containers with a coarse time base, narrowed by ADR 0169, ADR 0170 and ADR 0203
- [ADR 0078](adr/0078-animated-images-are-analysed-as-loops.md): animated images repeat for a
  loop tail of 5 seconds; narrowed by ADR 0205, ADR 0224 and ADR 0491
- [ADR 0079](adr/0079-only-listed-containers-are-opened.md): only containers that hold their own
  video are opened
- [ADR 0080](adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md): what counts as damage in a
  file; narrowed by ADR 0191, ADR 0198, ADR 0202 and ADR 0443
- [ADR 0317](adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md):
  seizurecheck analyses files as real tools write them; a file players would refuse or play with
  problems, and structure no tool writes where a simple check finds it, is refused with its
  reason and where in the file it is; no new reading gives a verdict on what is left of a
  damaged file, the existing ones stay, and crafting that only a large effort could detect is a
  documented limit; narrowed by ADR 0443
- [ADR 0081](adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md): rotation,
  pixel shape and container cropping are not applied; narrowed by ADR 0204, ADR 0212, ADR 0365
  and ADR 0436
- [ADR 0082](adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md): which video stream is decoded
- [ADR 0083](adr/0083-decoders-run-bit-exact-with-frame-threads.md): bit-exact decoding with frame
  threads, and the measured speed; narrowed by ADR 0200
- [ADR 0084](adr/0084-the-wtfpl-of-the-ffmpeg-bindings-is-accepted.md): the licence of the FFmpeg
  bindings
- [ADR 0085](adr/0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md): a
  frame missing from an H.264 stream ends the decoding; narrowed by ADR 0258, ADR 0265, ADR 0610
  and ADR 0619
- [ADR 0619](adr/0619-the-frame-numbers-0-and-1-of-an-h264-stream-can-show-a-missing-frame.md): the frame
  numbers 0 and 1 show a missing frame like any other, and the pictures after one that marks every earlier picture
  as unused count on from 0
- [ADR 0258](adr/0258-h264-picture-sets-retain-their-sequence-description.md): H.264 picture sets retain their
  sequence description; narrowed by ADR 0265
- [ADR 0265](adr/0265-h264-counts-follow-the-active-sequence.md): H.264 counts follow the active sequence;
  narrowed by ADR 0619
- [ADR 0460](adr/0460-refuse-conflicting-h264-crops.md) explains why a slice with two possible crops gets no verdict.
- [ADR 0463](adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md): how a possible flash on a moving object is found, and from which area on it draws a warning, narrowed by ADR 0465
- [ADR 0168](adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md):
  the frame after a placed repeated time takes its decoding time too when it stores the repeat's
  place and its decoding time is one frame on, and the frame after it confirms the place
- [ADR 0169](adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md): a
  frame time that repeats or steps back takes its decoding time when that is one frame on, or ends
  the decoding, narrowed by ADR 0171
- [ADR 0170](adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md):
  animated PNG delays reach the analysis at the fraction the file states; narrowed by ADR 0224
- [ADR 0171](adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md):
  a repeated frame time whose decoding time is less than one frame on is placed one frame after the
  frame before too, narrowed by ADR 0168
- [ADR 0172](adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md):
  zero bytes after the last slice of an MPEG-1 picture are left out before FFmpeg reads them,
  where the groups of pictures show that no picture is missing; superseded by ADR 0183, narrowed
  by ADR 0186
- [ADR 0174](adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md):
  a sequence end code after the last slice of an MPEG-1 or MPEG-2 picture is left out before
  FFmpeg reads it, where a new sequence with the same parameters that needs no picture from
  before it follows; narrowed by ADR 0183, ADR 0185, ADR 0186 and ADR 0307
- [ADR 0185](adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md):
  every MPEG sequence end code is checked, and the file is refused where the stream goes on after
  one FFmpeg reads past, or where a sequence header changes its values without a code; narrowed by
  ADR 0186
- [ADR 0186](adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md):
  MPEG-1 and MPEG-2 video gets a verdict only when seizurecheck has read every start code, header and
  slice start of the stream itself and found each inside a stated set; a refusal says whether the
  file is damaged or seizurecheck does not read its layout; narrowed by ADR 0183, ADR 0198,
  ADR 0299 and ADR 0307
- [ADR 0299](adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md):
  the `closed_gop` mark of an MPEG group is checked through the motion vectors FFmpeg exports for
  the B pictures it decodes before the stream's second I or P picture, and a stream whose mark is
  false for one of them gets no verdict; narrowed by ADR 0308
- [ADR 0307](adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md):
  an MPEG-2 frame coded as two field pictures is read when one packet holds both and the second
  is the other field of the same frame; the linked FFmpeg follows the macroblocks of each field
  picture when it decodes strictly, narrowed by ADR 0414
- [ADR 0183](adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md):
  zero bytes after the last slice of an MPEG-1 or MPEG-2 picture stay in the packet and count as
  stuffing where the pictures shown around them are numbered without a gap, so video at a
  constant bit rate gets a verdict; narrowed by ADR 0198
- [ADR 0309](adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md):
  the FFmpeg build seizurecheck links refuses five more kinds of forbidden MPEG macroblock syntax, so
  such a file gets no verdict; exported motion vectors and an own macroblock reader were rejected
- [ADR 0184](adr/0184-the-decode-crate-is-built-as-one-codegen-unit-in-release-builds.md):
  release builds compile `seizurecheck-decode` as one codegen unit, so that a change to one part of
  the decoder does not move the time of another, narrowed by ADR 0311
- [ADR 0422](adr/0422-release-builds-check-integer-overflow-in-the-decode-crate.md):
  release builds check integer overflow in the decode crate, narrowed by ADR 0521
- [ADR 0191](adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md):
  an error FFmpeg's own decoder reports about an audio, a subtitle or an attached stream does not
  end the decoding, and once the video is picked the decoder leaves out the packets of every
  other stream
- [ADR 0192](adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md):
  an H.264 or HEVC stream whose sequence parameter sets describe the colours in more than one way
  is not read, narrowed by ADR 0340 and ADR 0614
- [ADR 0340](adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md):
  a sequence parameter set that FFmpeg makes up for an H.264 stream in MXF or MOV, known by its
  bytes, counts in that comparison from the first slice that uses it, so AVC-Intra, XAVC and
  their copies get a verdict on the colours of their own sets, narrowed by ADR 0505
- [ADR 0505](adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md):
  AVC-Intra without parameter sets of its own is read as a stream that states no colours, at the
  narrow range, and not at the full range of the set FFmpeg supplies
- [ADR 0506](adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md): AVC-Intra whose
  own set states the full range is read at the range of its container, or at the narrow range, and is
  recognised by its sample entry, its MXF label or the bytes of its set
- [ADR 0196](adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md):
  an AV1, MPEG-4 Part 2, PNG or Motion JPEG stream whose headers describe the colours in more
  than one way is not read, and the other codecs seizurecheck has files of take each frame's colours
  from its own header; narrowed by ADR 0200, ADR 0346 and ADR 0614
- [ADR 0440](adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md):
  a file whose container states another colour property than the frames are measured with gets
  no verdict, because players differ in which of the two they show, narrowed by ADR 0505
  and ADR 0506
- [ADR 0485](adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md): DNxHD and DNxHR
  video with 4:4:4 chroma is refused, because FFmpeg can take its Y'CbCr for R'G'B' and the reverse
- [ADR 0197](adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md):
  an H.264 or HEVC stream with an alternative transfer characteristics message is read with its
  transfer function only where every packet (H.264) or coded video sequence (HEVC) carries the
  same message; narrowed by ADR 0201 and ADR 0395
- [ADR 0198](adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md):
  an MPEG-1 or MPEG-2 recording cut out of a longer stream is analysed from its first sequence
  header to its last whole picture, and the report names the packets and pictures left out
- [ADR 0443](adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md):
  an H.264 or HEVC recording that starts inside a longer stream is analysed from its first random
  access picture, and the report names the packets and leading pictures left out; narrowed by
  ADR 0560 and ADR 0610
- [ADR 0560](adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md): an
  H.264 stream with a field picture that has no other field of its frame beside it is refused, because
  FFmpeg leaves the frame out; narrowed by ADR 0610
- [ADR 0610](adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md): FFmpeg holds
  back as many pictures of an H.264 stream as its level allows where the stream states no number, and a
  stream of which it still drops or misplaces a picture gets no verdict
- [ADR 0616](adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md): an
  HEVC stream whose pictures FFmpeg returns in another order than they are shown in gets no verdict
- [ADR 0620](adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md): the
  same for a VVC stream, by the picture order counts FFmpeg writes to its log
- [ADR 0484](adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md): where an
  HEVC stream goes on with a new sequence, as at a join of two recordings, the report names how many
  pictures FFmpeg dropped and when
- [ADR 0625](adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md): the same
  for a VVC stream, at its start too, and pictures that are not to be shown count as well
- [ADR 0200](adr/0200-the-decoder-runs-on-one-thread.md): the decoder runs on one thread, so a
  file gets the same outcome in every run and on any number of processors, narrowed by ADR 0395
  and ADR 0603
- [ADR 0395](adr/0395-frame-threaded-decoding-with-single-thread-fallback.md): opt-in frame threads
  for H.264, HEVC, VP9 and AV1 with automatic single-thread fallback on any error, narrowed by
  ADR 0603
- [ADR 0603](adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md): ProRes
  decodes on several threads when the memory holds their pictures beside the estimate for flashing
  video, and on one thread otherwise; narrows ADR 0200, ADR 0395, ADR 0572
  and ADR 0605, narrowed by ADR 0652 and ADR 0685
- [ADR 0201](adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md):
  an H.264 or HEVC stream with an alternative transfer characteristics message is read with its
  transfer function where every coded video sequence carries the same message, and a message of
  an unspecified or unknown transfer function counts as one of its own, narrowed by ADR 0395
- [ADR 0202](adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md): AV1 is
  decoded in strict mode, so dav1d finds damage in a tile by the bits after its last symbol, and
  for the other codecs it tried the record says what finds damage in their coded data and how
  often; narrowed by ADR 0610
- [ADR 0203](adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md):
  each frame of an MPEG-1 elementary stream starts one frame period after the one before, at the
  rate of its sequence header, in place of the times FFmpeg makes up; narrowed by ADR 0213
- [ADR 0204](adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md): a file whose
  container states a crop gets no verdict, because players differ on whether they apply it, and
  `VideoInfo` reports the crop; narrowed by ADR 0212
- [ADR 0205](adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md):
  the play count a GIF, an APNG or an animated WebP states is read the way browsers read it and
  named in the report, and the image is still analysed as a loop
- [ADR 0206](adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md): where the frames
  sit on the grid of the frame rate FFmpeg gives the stream, the report names the slots of that
  grid that hold no frame, and the verdicts stay as they are; narrowed by ADR 0208 and ADR 0308
- [ADR 0308](adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md): seizurecheck
  applies the edit list of an MP4 or MOV video track itself, so a frame that the first edit
  enters partway is analysed for the rest of its time, and forms that players show in different
  ways, such as a later edit that starts inside a frame or a dwell, get no verdict
- [ADR 0208](adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md): an H.264,
  HEVC or MPEG-4 Part 2 elementary stream has the frame rate its headers state instead of
  FFmpeg's 25, and an H.264 or HEVC elementary stream that states none gets no verdict; narrowed
  by ADR 0216
- [ADR 0212](adr/0212-the-crop-a-stream-states-is-applied-exactly.md): FFmpeg applies the crop
  a video stream states exactly, also a left crop that does not keep the planes aligned
- [ADR 0216](adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md): an
  H.264, HEVC or AV1 elementary stream gets no verdict once one of its headers states no frame
  rate, and an AV1 elementary stream has the rate its sequence headers state
- [ADR 0481](adr/0481-a-composition-playlist-is-refused-by-name.md): the composition playlist of an
  IMF or digital cinema package is refused with a message that says what to check instead
- [ADR 0482](adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md): the
  descriptor of an MXF track says whether JPEG 2000 pictures are Y'CbCr or R'G'B', and in which range
- [ADR 0483](adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md): JPEG 2000
  with two code streams in a packet, or one field in each MXF item, is refused, because FFmpeg leaves
  out the second or gives each field the time of a frame
- [ADR 0561](adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md): JPEG 2000
  outside MXF whose three components have one size is read as what its JP2 header names, and refused
  where the file says nothing
- [ADR 0439](adr/0439-a-raw-dv-file-has-the-frame-rate-ffmpeg-finds-on-its-frames.md): a raw DV
  file has FFmpeg's `r_frame_rate` as its frame rate, for DV25 25 or 30,000/1,001, in place of the
  60,000 frames per second FFmpeg's reader states as its average
- [ADR 0446](adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md): H.264 or
  HEVC in Matroska, or H.264 in MXF, takes the rate its codec states where FFmpeg's reader states
  an approximation of it, such as 29,011/242 or 120 for 120,000/1,001
- [ADR 0213](adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md):
  each frame of MPEG-1 video in an AVI file starts one frame period after the one before, at the
  rate of its sequence header, and a file whose decoding times step by another length, or whose
  index lists other chunks than it stores, gets no verdict; narrowed by ADR 0221
- [ADR 0217](adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md): the
  report names an unverified video length and the frames a hole in display order near the end
  leaves out, narrowed by ADR 0222, ADR 0236 and ADR 0304
- [ADR 0221](adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md):
  an AVI file gets no verdict where VLC leaves out a stream before the video, where its two
  indexes list different chunks of the video, where the index VLC goes by lists other chunks than
  FFmpeg's, gives a chunk another length than it stores or lists none of the video, where VLC
  reading on past that index finds a chunk of the video, where the chunks of the video in the
  order they are stored are not those of that index, or where FFmpeg reads a chunk its index does
  not list, whatever the codec
- [ADR 0222](adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md):
  an AVI, IVF, FLV, ASF, Ogg or NUT file that falls short of the length its container states is
  refused as damaged, and one whose writer left the length out gets the note of ADR 0217;
  narrowed by ADR 0251, ADR 0304 and ADR 0615
- [ADR 0304](adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md):
  a GIF without its trailer and an animated PNG without its `IEND` chunk are refused as cut,
  narrowed by ADR 0312 and ADR 0540
- [ADR 0540](adr/0540-an-iend-chunk-counts-only-without-data-and-with-its-crc.md): an `IEND` chunk
  ends an animated PNG only without data and with its CRC
- [ADR 0615](adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md): an animated WebP that is
  shorter than its header states, or has frames after the stated end, is refused as damaged; narrows ADR 0222
- [ADR 0312](adr/0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md):
  a GIF behind other bytes, such as an ID3 tag, is checked for its trailer from its first
  signature, where FFmpeg reads it; superseded by ADR 0320
- [ADR 0320](adr/0320-a-gif-that-does-not-start-with-its-signature-is-refused.md): a GIF that does
  not start with its signature is refused with the byte where the signature is, as Chromium does
  not show it
- [ADR 0223](adr/0223-an-avi-file-gets-a-verdict-only-where-ffmpeg-reads-its-chunks-alike-from-a-pipe.md):
  an AVI file gets no verdict where a stored chunk is longer than the size its header `RIFF`
  gives, so that FFmpeg reads it from the file and searches it for other chunks from a pipe
- [ADR 0224](adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md):
  a frame of an animated image whose delay Chromium, Firefox and Safari all show for 100 ms is
  analysed for 100 ms, and a loop whose tail would take more than 1,000 passes is refused;
  narrowed by ADR 0227
- [ADR 0225](adr/0225-the-decoder-is-fuzzed-on-stable-without-a-sanitizer-and-run-by-hand.md):
  the decoder is fuzzed with cargo-fuzz on the stable toolchain without a sanitizer; every check
  builds the target, a run is started by hand, and the ADR records each run's result; superseded by
  ADR 0654
- [ADR 0654](adr/0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md):
  GitHub fuzzes the decoder all the time with ClusterFuzzLite and AddressSanitizer, encrypts what it
  finds, and opens an issue that says nothing about the crash
- [ADR 0227](adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md): a GIF
  image without a graphic control extension lasts 100 ms, as browsers show it, where FFmpeg gives
  it the delay of the image before
- [ADR 0313](adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md):
  an animated PNG whose chunks before its first frame do not fit FFmpeg's first probe is opened
  with FFmpeg's APNG reader, found by the test of that reader's probe over the whole file
- [ADR 0412](adr/0412-a-png-file-that-holds-a-second-png-after-the-first-is-refused.md):
  a PNG file that holds a second PNG after the first one's `IEND` chunk is refused with the
  byte where the second PNG starts
- [ADR 0230](adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md):
  an ASF file whose data packets hold more frames of the video than FFmpeg reads, as files of
  GStreamer's `asfmux` can, gets no verdict, and FFmpeg's `asf_o` reader is not taken;
  narrowed by ADR 0243
- [ADR 0236](adr/0236-fragmented-mp4-box-sizes-show-cuts.md): fragmented MP4 gets the
  unverified length note even with a movie-wide duration, and a box whose size exceeds the
  bytes it has makes the file damaged
- [ADR 0734](adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md): bytes after the last
  box of an MP4 file without fragments change nothing, and an `mdat` box that does not fit makes the
  file damaged
- [ADR 0735](adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md): a cut file with
  an edit list or another box that seizurecheck cannot read gets no verdict, also for a time range
  before the cut
- [ADR 0736](adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md): where FFmpeg
  moves only a part of the frame times of a fragmented MP4 file later, because of negative composition
  offsets, seizurecheck takes the difference out

- [ADR 0242](adr/0242-mxf-stated-footers-must-fit-the-file.md): an MXF header's stated
  footer must fit the file, and a zero header footer offset gets the unstated-length note
- [ADR 0319](adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md): an AVI chunk
  named for no stream, a `JUNK` chunk that holds a chunk of the video, an AVI chunk or MXF item
  the file ends inside, and a feature a decoder does not implement are refused with the byte; a
  walk over every MXF item is not built
- [ADR 0243](adr/0243-count-coded-pictures-in-asf-media-objects.md): count supported coded pictures in ASF media
  objects and in FFmpeg packets to detect silently omitted video frames
- [ADR 0733](adr/0733-mpeg-2-in-asf-uses-the-times-of-picture-objects.md): MPEG-2 frames in ASF
  take the increasing times of the objects that hold pictures, in display order
- [ADR 0251](adr/0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md): FLV tag bounds and backward sizes must agree with the file
- [ADR 0234](adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md):
  an FLV file whose metadata holds a string too long for FFmpeg's reader, as files of
  GStreamer's `flvmux` do, gets a verdict where seizurecheck reads the metadata whole and it states
  the size of the file; an FLV file of FFmpeg's writer to a pipe with a keyframe index and a NUT
  file without an index stay refused as damaged; narrowed by ADR 0251
- [ADR 0365](adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md): the picture is
  turned and mirrored as the container's display matrix asks, read as the `ffmpeg` program reads
  it, so a phone video stored on its side is judged as shown; a turn by an angle that is no
  multiple of 90 degrees gets no verdict; narrows ADR 0081; narrowed by ADR 0432 and ADR 0436
- [ADR 0432](adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md): a turn that an
  H.264 or HEVC stream states in its pictures is applied as the `ffmpeg` program applies it, and a
  video whose pictures ask for two turns, or that the container and the pictures turn two ways,
  gets no verdict; narrows ADR 0365
- [ADR 0436](adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md):
  the picture is stretched to square pixels as FFmpeg's player reads the pixel shape, by
  repeating whole stored columns or rows before the turn; a shape that stretches it more than 4
  times, or that only the header of a PNG, JPEG or GIF states, gets no verdict; narrows ADR 0081;
  narrowed by ADR 0563, ADR 0612 and ADR 0613
- [ADR 0612](adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md): the repeated rows and
  columns are spread so that a flash in every second row, or in any other row up to every eighth, keeps its
  share of the picture, and the pattern check reads the picture with evenly spaced ones; narrows ADR 0436

Evidence and publication:

- [ADR 0019](adr/0019-go-public-bar.md): the bar for making the repository public, superseded by ADR 0256, narrowed by ADR 0297
- [ADR 0256](adr/0256-evidence-backed-reference-acceptance.md): evidence-backed reference acceptance within four release gates, narrowed by ADR 0266, ADR 0268, ADR 0286, ADR 0287, ADR 0297, ADR 0345 and ADR 0347
- [ADR 0297](adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md): the native platform comparison runs after the repository is public and before the first release
- [ADR 0345](adr/0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md):
  the platform comparison covers the files every runner can fetch, and the privately held
  recordings count on Linux x86-64 only
- [ADR 0347](adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md):
  the recordings the maintainer holds complete the broadcast gate for the first release, with what
  they establish stated beside the result
- [ADR 0266](adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md): source-backed dispositions for six Trace timing disagreements, narrowed by ADR 0287
- [ADR 0268](adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md): two Trace kind dispositions protected by endpoint controls, narrowed by ADR 0287
- [ADR 0287](adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md): the eight broadcast Trace videos keep their measured failures, because the broadcast texts do not compare neighbouring frames only, narrowed by ADR 0325 and ADR 0351
- [ADR 0031](adr/0031-reference-set-storage.md): where each part of the reference set lives, narrowed by ADR 0286
- [ADR 0103](adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md):
  rebuilds of documented broadcasts take the weakest stimulus the finding allows
- [ADR 0104](adr/0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md):
  the list of real broadcasts is a TOML file, and their files are found by id, narrowed by ADR 0286
- [ADR 0286](adr/0286-privately-held-recordings-are-pinned-beside-the-files.md): privately
  held recordings are pinned beside the files, not in the list, narrowed by ADR 0510
- [ADR 0130](adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md): real
  footage is downloaded by its digest, and its verdicts are pinned, narrowed by ADR 0290 and ADR 0419
- [ADR 0155](adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md): the real-footage
  check reads time ranges of the long files, several files side by side, narrowed by ADR 0157 and
  ADR 0324
- [ADR 0229](adr/0229-the-real-footage-check-starts-the-longest-runs-first.md): the real-footage
  check starts the files it checks alone first, then the longest runs, narrowed by ADR 0271 and
  ADR 0316
- [ADR 0271](adr/0271-order-footage-ranges-by-estimated-prefix-work.md): order real-footage
  ranges by estimated prefix work, keeping time estimates separate from whole-file frame counts
- [ADR 0290](adr/0290-pin-the-report-digest-of-each-whole-footage-file.md): pin the report
  digest of each whole footage file, and compare it on every platform in a run started by hand,
  narrowed by ADR 0324
- [ADR 0324](adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md):
  every real-footage file is checked whole once, its time ranges take their verdicts from that
  report, and one short range keeps a run of its own
- [ADR 0419](adr/0419-require-four-flashing-files-in-the-complete-check.md): require four flashing
  files in the complete check when it names a footage cache
- [ADR 0490](adr/0490-published-test-clips-keep-the-result-their-makers-expect.md): test clips that the
  makers of another analyser published are checked with the real footage, against the result those
  makers expect
- [ADR 0011](adr/0011-standards-texts-stay-out-of-the-repository.md): standards texts stay out of the repository
- [ADR 0034](adr/0034-longevity-measures.md): measures against decay
- [ADR 0420](adr/0420-regenerate-the-decoder-fixtures-every-week.md) checks that a fresh runner
  can still regenerate the decoder fixtures every week.
- [ADR 0480](adr/0480-x265-encodes-the-fixtures-without-a-worker-pool.md): x265 encodes the
  decoder fixtures without a worker pool, so that Docker and Podman give the same bytes
- [ADR 0627](adr/0627-x264-encodes-the-fixtures-with-the-same-instructions-everywhere.md): x264 encodes them with the
  instructions up to AVX2, so that it uses the same functions on every processor
- [ADR 0040](adr/0040-vendor-the-trace-center-test-definitions.md): the Trace Center's test
  definitions are vendored
- [ADR 0041](adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md):
  Trace's definitions are rendered in Rust and checked against Trace's generator

Releases, with the steps in [Releasing](releasing.md):

- [ADR 0135](adr/0135-release-archives-are-built-by-an-xtask-not-by-dist.md): release archives are
  built by `cargo xtask dist`, not by dist
- [ADR 0136](adr/0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md): five
  archives, musl for Linux and the static C runtime for Windows, and what each holds, narrowed by
  ADR 0294, ADR 0379 and ADR 0661
- [ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md): the musl programs allocate with mimalloc, which gives freed memory back after a short delay, and at once during the pattern replay, and uses no huge pages; narrows ADR 0136 and ADR 0651
- [ADR 0379](adr/0379-the-windows-release-also-ships-a-zip.md) adds a ZIP of the Windows release
  for Windows Package Manager.
- [ADR 0294](adr/0294-the-macos-and-windows-programs-ship-unsigned.md): the macOS and Windows
  programs ship unsigned
- [ADR 0502](adr/0502-a-workflow-installs-each-published-release-on-every-system.md): a workflow
  installs each published release on every system and runs its self-test
- [ADR 0378](adr/0378-each-release-publishes-an-install-script-for-each-system.md): each release
  publishes an install script for Linux and macOS and one for Windows, which check the archive
  against `checksums.txt` and put the program on `PATH`
- [ADR 0662](adr/0662-each-release-has-the-schema-of-its-json-report.md): each release has the
  schema of its JSON report
- [ADR 0137](adr/0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md):
  release-please opens the release pull request and starts the release build
- [ADR 0497](adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md): the release check runs
  two clips on four threads and fails when the scan that serves two rule sets at once did not run;
  narrowed by ADR 0700
- [ADR 0501](adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md): a check runs
  the command on 12 threads and fails when it doesn't read patterns from the frames in memory
- [ADR 0510](adr/0510-check-only-private-broadcasts-locally-for-a-release.md): check only private
  broadcasts locally for a release
- [ADR 0541](adr/0541-a-published-release-and-its-tag-never-change.md): a published release and its
  tag never change, a correction is a new version, and the publish job checks it
- [ADR 0138](adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md):
  every release archive checks a generated video against a pinned digest
- [ADR 0139](adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md):
  each release publishes the reference-set results from the pinned digests, narrowed by ADR 0238
- [ADR 0238](adr/0238-release-results-name-each-video.md): release results name each video,
  narrowed by ADR 0318 and ADR 0329
- [ADR 0504](adr/0504-the-linux-arm64-program-computes-sha3-256-without-the-sha-3-instructions.md): the
  Linux ARM64 program computes SHA3-256 without the SHA-3 instructions, which are slower on a
  Neoverse N2
- [ADR 0254](adr/0254-windows-release-linking-requests-reproducible-output.md): Windows release
  linking requests reproducible output; Windows binary comparisons remain outstanding.

How the work is run:

- [ADR 0038](adr/0038-agent-choices-under-the-owners-autonomy-rule.md): what agents may decide alone
- [ADR 0039](adr/0039-review-loop-then-agent-merges.md): review loop, then the agent merges,
  superseded by ADR 0416, narrowed by ADR 0295
- [ADR 0416](adr/0416-an-agent-merges-only-when-martinfrancois-says-so.md): an agent merges only
  when martinfrancois says so, apart from dependency updates and skills he explicitly invokes that
  say to merge
- [ADR 0295](adr/0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md):
  the public repository requires the three platform jobs before a merge, narrowed by ADR 0373,
  ADR 0416, ADR 0417, ADR 0438, ADR 0464, ADR 0470 and ADR 0471
- [ADR 0438](adr/0438-the-hosted-checks-are-the-merge-gate-and-checks-run-locally-before-a-push.md):
  the hosted checks are the merge gate, and checks run locally before a push
- [ADR 0464](adr/0464-a-change-of-markdown-alone-is-checked-on-linux-only.md): a change of Markdown
  alone is checked on Linux only
- [ADR 0470](adr/0470-a-draft-pull-request-is-checked-on-linux-only.md): a draft pull request is
  checked on Linux only
- [ADR 0471](adr/0471-a-release-that-changes-only-the-version-runs-no-part.md): a release that
  changes only the version runs no part, narrowed by ADR 0641
- [ADR 0641](adr/0641-the-own-run-of-a-release-pull-request-skips-the-parts-too.md): the own run of a
  release pull request skips the parts too
- [ADR 0373](adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md): the hosted jobs
  run the checks in parts side by side, and `Check on <os>` passes when every part passed,
  narrowed by ADR 0411 and ADR 0464
- [ADR 0411](adr/0411-the-unit-tests-of-the-core-run-in-a-part-of-their-own-on-every-platform.md):
  the unit tests of the core run in a part of their own on every platform
- [ADR 0417](adr/0417-main-has-no-merge-queue-because-a-personal-account-owns-the-repository.md):
  `main` has no merge queue, because GitHub offers none to a repository a personal account owns,
  and several ready pull requests can land together through one integration pull request,
  narrowed by ADR 0438
- [ADR 0374](adr/0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md):
  the macOS and Windows jobs restore the compiled dependencies from a cache
- [ADR 0380](adr/0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md): the hosted macOS footage check sets the memory budget for two 4K files, narrowed by ADR 0534 and ADR 0572
- [ADR 0384](adr/0384-use-verified-https-mirrors-for-pinned-downloads.md) records how pinned downloads use verified HTTPS mirrors
- [ADR 0296](adr/0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md):
  Renovate opens one pull request per update on the public repository, narrowed by ADR 0321,
  ADR 0348, ADR 0458 and ADR 0654
- [ADR 0458](adr/0458-cargo-enforces-the-seven-day-wait.md) records how Cargo applies the
  seven-day wait to transitive dependencies and how Renovate handles security fixes
- [ADR 0348](adr/0348-openspec-2-3-0-is-adopted-before-its-seven-day-wait.md): OpenSpec 2.3.0 is
  adopted before its seven-day wait, as a one-time exception martinfrancois allowed
- [ADR 0303](adr/0303-one-complete-check-may-cover-several-pull-requests-while-the-repository-is-private.md):
  one complete check may cover several approved pull requests until the repository is public,
  superseded by ADR 0295
- [ADR 0318](adr/0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md):
  no compatibility with an earlier seizurecheck before the first release, narrowed by ADR 0357
  and ADR 0731
- [ADR 0329](adr/0329-the-version-numbers-restart-at-the-first-release.md): `schema_version`, the
  analysis versions and the release results format restart at 1.0, 1 and 1 at the first release,
  narrowed by ADR 0357
- [ADR 0357](adr/0357-breaking-changes-stay-allowed-until-1-0-0.md): breaking changes stay allowed
  until the maintainer declares 1.0.0, and each one is marked in the version and the changelog,
  narrowed by ADR 0679 and ADR 0730
- [ADR 0730](adr/0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md): from 1.0.0 on a fix is
  breaking only if it changes the report's contract, and a list says which other changes need a new major version
- [ADR 0327](adr/0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md):
  contributors claim an issue with `/take` through martinfrancois's shared claim workflows, narrowed by ADR 0388, ADR 0399, ADR 0400 and ADR 0738
- [ADR 0400](adr/0400-count-only-issues-without-an-open-pr.md) explained which issues counted toward the claim limit (superseded by ADR 0738).
- [ADR 0738](adr/0738-contributors-can-claim-any-number-of-issues.md) removes the per-contributor issue claim limit.
- [ADR 0399](adr/0399-volunteering-during-triage.md) records when a maintainer assigns a volunteer during triage.
- [ADR 0415](adr/0415-a-review-that-needs-the-contributor-to-act-requests-changes.md) records that a review needing the contributor to act requests changes.
- [ADR 0301](adr/0301-an-issue-shows-its-state-through-its-status-field.md): an issue shows its
  state through GitHub's status field, and labels say its priority, its size and why it waits,
  narrowed by ADR 0372 and ADR 0388
- [ADR 0372](adr/0372-a-workflow-corrects-the-issue-status-where-the-rules-leave-one-choice.md): a
  workflow runs the issue audit and sets the status itself where the rules leave one choice,
  narrowed by ADR 0382 and ADR 0388
- [ADR 0388](adr/0388-todo-and-contributor-eligibility.md) records when work enters Todo and who can claim it.
- [ADR 0382](adr/0382-a-pull-request-signals-the-issue-audit-on-the-default-branch.md): pull
  requests signal the issue audit on the default branch
- [ADR 0240](adr/0240-run-full-ci-after-archiving-the-specification.md): run full CI after
  archiving the specification, narrowed by ADR 0303 while the repository was private, by ADR 0438
  and by ADR 0510
- [ADR 0241](adr/0241-focused-container-checks-use-the-ci-warning-flags.md): focused container
  checks use CI's warning flags by default so they can reuse build artifacts
- [ADR 0352](adr/0352-openspec-stays-and-no-other-spec-tool-replaces-it.md): OpenSpec stays, and
  no other spec tool replaces it
- [ADR 0542](adr/0542-the-npm-packages-of-the-ci-image-are-locked-and-the-release-build-has-none.md):
  the npm packages of the CI image are locked in `ci/npm/`, and the release build has none
- [ADR 0353](adr/0353-the-generated-openspec-skills-are-removed.md): the generated OpenSpec skills
  are removed
- [ADR 0354](adr/0354-openspec-verify-is-not-used-and-the-spec-reviewer-stays-the-gate.md):
  OpenSpec's verify step is not used, and the Spec reviewer stays the gate
- [ADR 0310](adr/0310-long-functions-are-split-where-each-part-can-be-checked-alone.md): long
  functions are split where each part can be checked alone, and Clippy's cognitive complexity
  lint stays off
- [ADR 0349](adr/0349-the-templates-ask-for-the-ai-prompts-and-the-understanding-box-gates-outside-pull-requests.md):
  the pull request template and the issue forms ask for the AI prompts, and an outside
  contributor's pull request waits until its author ticks the understanding box, narrowed by
  ADR 0416
- [ADR 0389](adr/0389-ask-for-the-ai-harness-and-model.md) records how the templates ask for the AI tool and model.
- [ADR 0390](adr/0390-give-contributors-guidance-when-they-can-act-on-it.md) explains when to
  flag missing pull request sections and remove resolved claim warnings.
- [ADR 0037](adr/0037-build-order.md): the build order
- [ADR 0350](adr/0350-the-readme-serves-six-goals-for-the-person-with-a-video.md): the README
  serves six goals for the person with a video, in the order of [The README](agents/readme.md),
  with a demo recorded from a script that passes every rule set, narrowed by ADR 0360 and ADR 0363
- [ADR 0358](adr/0358-the-demo-clips-are-stored-as-h264-mp4-encoded-once-in-a-pinned-container.md):
  the demo clips are stored as H.264 MP4, encoded once in a pinned container
- [ADR 0360](adr/0360-each-part-of-the-readme-takes-the-form-that-fits-it.md): each part of the
  README takes the form that fits it, in the reader's order, for users of the program only
- [ADR 0361](adr/0361-the-docs-name-martinfrancois-for-his-decisions-and-the-maintainer-for-role-rules.md):
  the docs name martinfrancois for his decisions and the maintainer for role rules
- [ADR 0363](adr/0363-the-demo-is-two-recordings-that-play-once.md): the demo is two recordings,
  of a clip that passes and of one that fails, that play once and stop on their last frame

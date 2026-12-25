# Expert reviews of December 2026

Between 2026-12-03 and 2026-12-07, before the first release, the program and its documents were
reviewed from one field at a time. This page keeps what each reviewer inspected, ran, left out and
found, as [issue 320](https://github.com/martinfrancois/seizurecheck/issues/320) asks. Its summary
comment has the state of each finding.

## What these reviews are

- Each reviewer was a coding agent that took the view of one field or argued for one tool. No person
  of that profession took part, and neither did the maker of a tool.
- They read the state of
  [commit 22d3b6ab](https://github.com/martinfrancois/seizurecheck/commit/22d3b6ab41b0fc085b15c7e0d308cb2c6f12aacb),
  when the project was still called psecheck. A few findings were checked again on later commits,
  and a few documents were read in a pull request that was still open.
- The findings are issues, and each issue holds its evidence. The lists below give the evidence in
  one line.
- A doubt that a decision or an older issue had settled was not filed again. It stands under
  "Already decided", as far as the notes name it. That moving objects can count as flashing was
  settled for all of them ([#37](https://github.com/martinfrancois/seizurecheck/issues/37),
  [#396](https://github.com/martinfrancois/seizurecheck/issues/396),
  [#397](https://github.com/martinfrancois/seizurecheck/issues/397)).
- What a reviewer ran is told apart from what it only read. No commercial analyser was run, because
  the project has a licence for none. Everything about those tools comes from what makers,
  regulators and users published.

## Gaps in the records

- The reviewers for ITU-R BT.1702-3, Ofcom and ISO 9241-391 left working notes and no report. What
  stands here comes from their notes, their issues and the log of their group.
- The notes of the first WCAG reviewer are empty, as its session stopped. A second reviewer did the
  work.
- The decoding reviewer left an unfinished report, and the security and the Luma reviewer none. A
  summary by their group exists.
- The reviews were interrupted by restarts of the machine, and a usage limit stopped the performance
  and the test work from 2026-12-03 to 2026-12-06. Some planned runs did not happen. They are named
  under "Left out".
- The runs were made with a program of that commit. None was repeated for this page.

## Program and project

### Rust: unsafe code and arithmetic

- Inspected: every `unsafe` block, the log callback, the order in which FFmpeg objects are freed,
  the numbers read from C enums, the row checks of a picture, and in FFmpeg's source who sets the
  pointer of the decoder context.
- Ran: Clippy's arithmetic lints on the core (799 places) and the decoder (322 places),
  AddressSanitizer over the 744 tests of the decoder with no report, Miri on a sample of the core
  tests, and a measurement of what overflow checks cost.
- Left out: the fuzz target, the arithmetic of the report and of the test generator, most of
  `xtask`, the code for the motion of patterns, memory safety on hostile files beyond the fixtures,
  and Miri on all core tests, which takes hours. Miri can't run code that calls FFmpeg.
- Found:
  - [#468](https://github.com/martinfrancois/seizurecheck/issues/468): a guard that is forgotten
    leaves a dangling pointer. A made-up test showed a use after free.
  - [#479](https://github.com/martinfrancois/seizurecheck/issues/479): the released program should
    stop on an integer overflow while it reads a file. The checks cost nothing that could be
    measured in the decoder.

### Rust: structure, errors and library

- Inspected: the structure of the crates, the error types, the public interface and the exit codes.
- Ran: `cargo deny`, `cargo tree`, `cargo-machete`, Clippy with about 50 strict lints, a run with
  3,000 threads under a limit on tasks, and a type check of the core and the report for WebAssembly.
- Left out: most of the reader of MPEG video headers, the pattern code, the test generator and most
  of `xtask`, whether an analysis runs in a browser, and whether a user meets the thread error
  without such a limit.
- Found:
  - [#463](https://github.com/martinfrancois/seizurecheck/issues/463): a library caller got a
    verdict on files the command refuses, as the refusal rules stood in the command.
  - [#464](https://github.com/martinfrancois/seizurecheck/issues/464): whether the library crates
    are published was undecided.
  - [#465](https://github.com/martinfrancois/seizurecheck/issues/465): error types repeated their
    cause, lost the thread error and numbered frames in two ways.
  - [#466](https://github.com/martinfrancois/seizurecheck/issues/466): bit reading code that several
    codecs share stands in the H.264 module, beside a second bit reader.
  - [#467](https://github.com/martinfrancois/seizurecheck/issues/467): two settings were checked at
    run time where a type can rule the mistake out.
  - A comment on [#392](https://github.com/martinfrancois/seizurecheck/issues/392) that nothing in
    CI keeps the WebAssembly check passing.

### Performance

- Inspected: the memory and time figures in the documents.
- Ran: the release build with all six rule sets on real 1080p and 4K footage, on generated 8K clips
  and on a strobe of 10 minutes, with and without memory limits, and time ranges of a film of 734
  seconds.
- Left out: the cost of the frame rate, a profile of the processor cycles, and wall times on an idle
  machine.
- Found:
  - [#482](https://github.com/martinfrancois/seizurecheck/issues/482): the documents named 1.1 GB
    and 5.3 GB of memory for 1080p and 2160p. The runs took 1.6 to 1.9 GB and 6.9 GB.
  - [#483](https://github.com/martinfrancois/seizurecheck/issues/483): a range of 20 seconds at
    minute 9 took 2,518 seconds, because everything before it was analysed.
  - A comment on [#427](https://github.com/martinfrancois/seizurecheck/issues/427) that an ordinary
    4K file ran out of memory under a limit of 4 GiB, without a report.

### Video decoding

- Inspected: how the decoder is set up, the frame slots, the display order, the field model, the
  patches of the FFmpeg build, the limits page and the decisions on formats that are refused.
- Ran: the release program on files made with x264, x265, ProRes, DNxHD, MPEG-2, VP9 and others,
  compared with `ffprobe`. They cover damaged and cut files, timestamps that wrap, pulldown,
  interlaced video, alpha channels and two video tracks.
- Left out: a real AVC-Intra or XAVC file, HEVC with alpha, 12-bit HEVC at the largest quantiser,
  rotation, and H.264 that codes each field as a picture.
- Already decided: rotation and the shape of a pixel are reported and not applied
  ([ADR 0081](../adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md), of which
  [#469](https://github.com/martinfrancois/seizurecheck/issues/469) is a measured miss). Other
  containers ([#18](https://github.com/martinfrancois/seizurecheck/issues/18)), a damaged file
  without a sign of the damage ([#193](https://github.com/martinfrancois/seizurecheck/issues/193))
  and fields coded as pictures in MPEG-2
  ([#357](https://github.com/martinfrancois/seizurecheck/issues/357)) had issues.
- Found:
  - [#407](https://github.com/martinfrancois/seizurecheck/issues/407): an H.264 or HEVC recording
    that starts inside a stream got no verdict.
  - [#430](https://github.com/martinfrancois/seizurecheck/issues/430): Dolby Vision profile 5 got a
    verdict on pictures no player shows.
  - [#440](https://github.com/martinfrancois/seizurecheck/issues/440): a transparent WebM was
    measured without its transparency, so a flash made through it passed WCAG.
  - [#446](https://github.com/martinfrancois/seizurecheck/issues/446): no page said which containers
    and codecs are read.
  - [#469](https://github.com/martinfrancois/seizurecheck/issues/469): fine stripes in anamorphic HD
    passed, because their pixels were taken for square.
  - [#471](https://github.com/martinfrancois/seizurecheck/issues/471): H.264 in MXF got no verdict,
    because FFmpeg makes up a parameter set for it.
  - [#475](https://github.com/martinfrancois/seizurecheck/issues/475): a video whose picture size
    changes partway got no verdict.
  - Comments on [#370](https://github.com/martinfrancois/seizurecheck/issues/370),
    [#398](https://github.com/martinfrancois/seizurecheck/issues/398),
    [#407](https://github.com/martinfrancois/seizurecheck/issues/407),
    [#408](https://github.com/martinfrancois/seizurecheck/issues/408),
    [#430](https://github.com/martinfrancois/seizurecheck/issues/430) and
    [#439](https://github.com/martinfrancois/seizurecheck/issues/439). The last one shows that camera
    flashes in 1080i pass, as each lands in one field.

### Security

- Inspected: every `unsafe` block, the messages and reports made from untrusted files, how the
  FFmpeg archive is fetched and checked, the workflows, the release steps and the dependencies.
- Ran: a fuzz run of 20 minutes with 3.2 million inputs and no crash, and made-up media files. For
  the dependencies the result of `cargo deny` from the Rust review was used.
- Left out: memory errors that do not crash the program, a run of the release workflow on GitHub,
  macOS and Windows, and whether the tool that installs OpenSpec runs the install scripts of npm
  packages.
- Found:
  - [#398](https://github.com/martinfrancois/seizurecheck/issues/398): FFmpeg 9.0.3 fixes memory
    errors in readers and decoders the program uses.
  - [#427](https://github.com/martinfrancois/seizurecheck/issues/427): a GIF of 131 bytes took
    memory until the system stopped the program.
  - [#436](https://github.com/martinfrancois/seizurecheck/issues/436): the FFmpeg archives had no
    proof of where they were built.
  - [#438](https://github.com/martinfrancois/seizurecheck/issues/438): a published release and its
    tag can still be replaced.
  - [#454](https://github.com/martinfrancois/seizurecheck/issues/454): the npm dependencies of
    OpenSpec are not pinned.
  - Two weaknesses that were reported in private and fixed before the first release. A crafted file
    could make the program print control characters of a terminal ([ADR
    0335](../adr/0335-messages-printed-to-a-terminal-replace-control-characters.md)). The temporary
    file of a report was written through a symbolic link ([ADR
    0336](../adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md)).
  - A comment on [#226](https://github.com/martinfrancois/seizurecheck/issues/226) on what the
    fuzzing does not reach.

### Colour

- Inspected: the constants of PQ, HLG, sRGB, BT.1886 and Ofcom's curve, the conversion to luminance,
  the red share, the limits of the rule sets, and the decisions on colour.
- Ran: a comparison of the colour matrices with colour-science 0.4.7, a calculation of the code
  values at 20 and 160 cd/m2, and the release program on animated PNG and MP4 clips.
- Left out: the readers of colours in codec headers, BT.2020 constant luminance, YCgCo, and what
  players show for a file whose container and stream state different colours.
- Already decided: the matrix for BT.709 differs from that of colour-science by up to 15 parts in
  65,536, because it is the one WCAG prints
  ([ADR 0057](../adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md)).
- Not filed: JPEG pictures and Motion JPEG video without a transfer tag are read as television and
  not as sRGB. [What a pass does not cover](../what-a-pass-does-not-cover.md) says how a video
  without colour tags is read.
- Found:
  - [#415](https://github.com/martinfrancois/seizurecheck/issues/415): Ofcom and ISO passed an HDR
    flash between 199 and 1,004 cd/m2 at 6.25 Hz that the other four rule sets fail.
  - [#420](https://github.com/martinfrancois/seizurecheck/issues/420): an animated PNG that states
    gamma 2.2 passed four rule sets, and the same pictures without the statement failed all six.
  - [#422](https://github.com/martinfrancois/seizurecheck/issues/422): a red counted as saturated in
    BT.709 and not in BT.2020. The same light failed all six rule sets in one file and passed all
    six in the other.
  - [#424](https://github.com/martinfrancois/seizurecheck/issues/424): an animated PNG that states
    both sRGB and a gamma got no verdict.
  - [#426](https://github.com/martinfrancois/seizurecheck/issues/426): a red of 0.0006 cd/m2 against
    black failed four rule sets as a red flash.
  - [#435](https://github.com/martinfrancois/seizurecheck/issues/435): an ICC profile in a PNG was
    not read, and the report said the file states no colours.

### Tests

- Inspected: the complete check, the test crates, the origin of the expected verdicts and the
  decisions on testing.
- Ran: 74 changes to the code made by hand, of which 72 were caught, one survived and one did not
  build. `cargo-mutants` on the rule sets and on colour made 205 changes: 149 were caught, 38 missed
  and 18 did not build. Of the 38, eleven change no result or only a displayed text, 17 were caught
  by slower tests, two led to issues and eight were not run. The footage step of the check ran on an
  empty folder too.
- Left out: `cargo-mutants` on the code for flashes, light and patterns. The project has no property
  tests, which try random inputs.
- Found:
  - [#449](https://github.com/martinfrancois/seizurecheck/issues/449): the complete check did not
    compare the real footage that flashes.
  - [#450](https://github.com/martinfrancois/seizurecheck/issues/450): the footage step passed on an
    empty folder.
  - [#451](https://github.com/martinfrancois/seizurecheck/issues/451): the check passed on rewritten
    examples when a variable was left set.
  - [#513](https://github.com/martinfrancois/seizurecheck/issues/513): no test checked that two
    warnings of extended flashing one frame apart stay two warnings.
  - [#517](https://github.com/martinfrancois/seizurecheck/issues/517): no test checked the balance
    limit of WCAG for fine patterns just above a quarter. A change there could drop transitions that
    count.
  - [#520](https://github.com/martinfrancois/seizurecheck/issues/520): no test checked which
    readings a report lists for a WCAG failure by luminance.

### Maintenance and licences

- Inspected: the licence files, the sources of all 57 crates in the program for NOTICE files,
  FFmpeg's licence checklist, the release steps, the packaging and the README. The contribution
  documents were read in a pull request that was still open.
- Ran: a check of the object files in a Linux archive against their FFmpeg sources, and the checksum
  commands of the README.
- Left out: the crates of Rust's standard library one by one, a rebuild with a changed FFmpeg, and
  the macOS and Windows archives. This was a maintainer's reading of the licences and not legal
  advice.
- Looked at and not filed: the contribution guide has no sentence on the licence of contributions,
  as section 5 of the Apache licence has the rule. The programs keep their symbols, which costs 0.6
  MB of an archive.
- Found:
  - [#399](https://github.com/martinfrancois/seizurecheck/issues/399): the archives lacked licence
    notices of code inside the program, such as that of the IJG for one JPEG function.
  - [#400](https://github.com/martinfrancois/seizurecheck/issues/400): an archive did not lead to
    the exact FFmpeg source and its patches.
  - [#401](https://github.com/martinfrancois/seizurecheck/issues/401): the choice to build FFmpeg
    into the program had not been confirmed.
  - [#402](https://github.com/martinfrancois/seizurecheck/issues/402): the first changelog would
    have listed every commit.
  - A comment on [#310](https://github.com/martinfrancois/seizurecheck/issues/310) on what a
    Homebrew formula has to install.

### Technical writing

- Inspected: the README, `--help`, the text in the archive and the user documents, in the order a
  newcomer meets them.
- Ran: every command of the README's usage section, the error cases, and a check of 541 links, which
  all resolve.
- Left out: the rendered README on GitHub, and a first run on macOS and Windows.
- Already decided: interpretations named by raw identifiers
  ([#122](https://github.com/martinfrancois/seizurecheck/issues/122)), refusals in plain words
  ([#370](https://github.com/martinfrancois/seizurecheck/issues/370)), the strict reading on the
  verdict line ([#384](https://github.com/martinfrancois/seizurecheck/issues/384)) and one page of
  open questions ([#387](https://github.com/martinfrancois/seizurecheck/issues/387)) had issues.
- Found:
  - [#405](https://github.com/martinfrancois/seizurecheck/issues/405): the help said that the
    viewing condition affects two rule sets, and it affects the patterns of the other four too.
  - [#406](https://github.com/martinfrancois/seizurecheck/issues/406): the summary took 72 lines for
    a clip that passes.
  - [#414](https://github.com/martinfrancois/seizurecheck/issues/414): the README did not say at its
    start why the program exists and whom it is for.
  - [#416](https://github.com/martinfrancois/seizurecheck/issues/416): the archive did not lead to
    the output guide and the limits.
  - [#417](https://github.com/martinfrancois/seizurecheck/issues/417): the index of the documents
    put decision records before the guides.
  - [#421](https://github.com/martinfrancois/seizurecheck/issues/421): the output guide did not show
    the summary or explain a transition.
  - [#423](https://github.com/martinfrancois/seizurecheck/issues/423): the limits page had no plain
    list of what a pass misses.

### Broadcast compliance

- Inspected: the help, the documents and the reports as a person who checks deliveries uses them.
- Ran: real interlaced footage, generated clips at 25 frames per second in MXF, MOV and MPEG-TS, a
  generated strobe of 24 flashes a second woven into interlaced video, cut and damaged files, every
  exit code, and each JSON report against its schema.
- Left out: a whole programme of 30 to 60 minutes, and real AVC-Intra, XAVC and ProRes deliveries.
- Already decided: all six rule sets run by default
  ([ADR 0027](../adr/0027-command-defaults-exit-codes-and-report.md)), and a transport stream that
  is cut gets a verdict with a note
  ([ADR 0217](../adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md)).
  A damaged MXF file that gets a verdict had an issue
  ([#193](https://github.com/martinfrancois/seizurecheck/issues/193)).
- Found:
  - [#408](https://github.com/martinfrancois/seizurecheck/issues/408): failures had no timecode and
    no frame number.
  - [#409](https://github.com/martinfrancois/seizurecheck/issues/409): the documents named a frame
    count that no report had.
  - [#410](https://github.com/martinfrancois/seizurecheck/issues/410): exit code 2 stood for a
    refused file and for a run that could not finish.
  - [#431](https://github.com/martinfrancois/seizurecheck/issues/431): a failure always named at
    least 7 transitions and not how many there were.
  - [#439](https://github.com/martinfrancois/seizurecheck/issues/439): a strobe near 25 flashes a
    second on a 1080i camera passed, and the field model refused MXF and MOV.
  - [#441](https://github.com/martinfrancois/seizurecheck/issues/441): the documents did not say how
    a script finds a warning on a pass.

### Web accessibility

- Inspected: how to get a WCAG answer for an element of a given size, the colour tags and frame
  rates of screen recordings, and how the Trace 2024 proposal is presented.
- Ran: real and generated animated images, and axe-core 4.12.1 on two HTML reports in light and dark
  mode, with no violation.
- Left out: which colour tags common screen recorders write, and whether a browser's zoom counts for
  the size.
- Already decided: one WCAG rule set stands for the versions 2.0 to 2.2
  ([ADR 0010](../adr/0010-current-editions-only-one-wcag-choice.md)). WCAG 2.3.2 as a rule set had
  an issue ([#393](https://github.com/martinfrancois/seizurecheck/issues/393)).
- Found:
  - [#403](https://github.com/martinfrancois/seizurecheck/issues/403): stating the screen and the
    distance doubled the allowed flash area.
  - [#404](https://github.com/martinfrancois/seizurecheck/issues/404): the size of an element in CSS
    pixels could not be stated.
  - [#411](https://github.com/martinfrancois/seizurecheck/issues/411): a recording of a page could
    pass flashes that the page fails, and no text said how to record.
  - [#412](https://github.com/martinfrancois/seizurecheck/issues/412): the report of an animated
    image gave the length of the analysed loop as that of the file.
  - [#413](https://github.com/martinfrancois/seizurecheck/issues/413): no text said that a WCAG
    2.3.1 pass covers level A only.

## Rule sets

### WCAG 2.3.1

- Inspected: the criterion and its definitions in WCAG 2.0, 2.1 and 2.2, the explanation of W3C, the
  techniques G15, G19 and G176, and the code, decisions and tests of the rule set.
- Ran: flashing bands of 84 and 96 rows with and without a stated screen, and dark flashes with two
  colour tags.
- Left out: HDR, the tests of documented cases, most red readings, and the balance test for fine
  patterns beyond its sizes.
- Found: no new issue. A comment on
  [#403](https://github.com/martinfrancois/seizurecheck/issues/403) settles its question by G176,
  which has a formula for a known screen. Such a screen gets the larger area, as in seizurecheck.
  But seizurecheck's window was a square where G176 has a rectangle, and about 5% too large. The
  documents also led web authors to state their screen, where G176 gives them the default window.
  More evidence is on [#404](https://github.com/martinfrancois/seizurecheck/issues/404). A comment
  on [#432](https://github.com/martinfrancois/seizurecheck/issues/432) corrects its premise: the
  later editions of WCAG 2.1 have the new red definition.

### Trace 2024 proposal

- Inspected: the text of the proposal and its paper against each constant and reading of the rule
  set.
- Ran: the comparison with the Trace Center's list, which met 166 of 176 expectations with every
  difference recorded, a burst at 240 frames per second, and a flash with two colour tags.
- Left out: draft test videos at 60 frames per second, for which no list of expected results is
  published. The reviewer of PEAT ran two of them.
- Found:
  - [#472](https://github.com/martinfrancois/seizurecheck/issues/472): a page named three working
    values of the text, which has two.
  - [#473](https://github.com/martinfrancois/seizurecheck/issues/473): a verdict on BT.709 video did
    not name the display it assumes.
  - [#474](https://github.com/martinfrancois/seizurecheck/issues/474): the videos at 60 frames per
    second wait for the Trace Center.
  - A comment on [#422](https://github.com/martinfrancois/seizurecheck/issues/422).

### NHK/JBA 2020

- Inspected: the Japanese text of 2020 against each number of the rule set, the code for scene
  changes, the published answers on Harding FPA's mode for Japan, and a paper of 1998 on NHK's own
  instrument.
- Ran: losslessly coded clips with inversions, and with red and grey flashing.
- Left out: how Harding FPA measures these rules and how a Japanese broadcaster reads the 20% rule.
  Neither is published.
- Found:
  - [#452](https://github.com/martinfrancois/seizurecheck/issues/452): a decision record said that
    the Trace Center's list passes two scene change videos. The list fails them.
  - [#453](https://github.com/martinfrancois/seizurecheck/issues/453): flashing with saturated red
    passed at 4 flashes a second, a rate allowed only without red.
  - A comment on [#442](https://github.com/martinfrancois/seizurecheck/issues/442) that one column
    of 160 decided between a pass and a fail.

### ITU-R BT.1702-3

- Inspected: the text of 2023 and its three earlier editions against the limits, the light model,
  the pattern rules and the decisions.
- Ran: a calculation of the light table, and a throwaway test on the spacing of flashes.
- Left out: the notes do not say.
- Already decided: the whole frame is measured and not only the part a television shows
  ([ADR 0036](../adr/0036-analyse-the-whole-frame.md)), red and luminance are counted apart
  ([ADR 0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)), and a
  pattern counts after half a second
  ([ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)).
- Found:
  - [#418](https://github.com/martinfrancois/seizurecheck/issues/418): flashes whose rises are 360
    ms apart could fail, and the failure named no reading.
  - [#419](https://github.com/martinfrancois/seizurecheck/issues/419): the records missed that an
    annex gives SDR a contrast rule above 160 cd/m2 too.

### Ofcom

- Inspected: the guidance of 2017 and an older printed table of its light curve against the light
  model.
- Ran: a calculation of the curve, which meets 30 of the 31 rows of the table after rounding, and
  clips on the spacing of flashes at 25 and 50 frames per second.
- Left out: the notes do not say. They have nothing on patterns.
- Found:
  - [#433](https://github.com/martinfrancois/seizurecheck/issues/433): the documents said that
    Harding FPA only warns of flashing over 5 seconds. It has a test of its own for it, which a
    programme can fail.
  - Comments on [#415](https://github.com/martinfrancois/seizurecheck/issues/415) and
    [#418](https://github.com/martinfrancois/seizurecheck/issues/418).

### ISO 9241-391

- Inspected: this repository's digest, which then restated the draft of 2014, against the rule set,
  its decisions, the tests on both sides of each limit, and the word "provisional" in each output.
  The rule set was compared with the text of 2016 afterwards
  ([ADR 0351](../adr/0351-the-iso-rule-set-follows-the-published-2016-text.md)).
- Ran: bursts at 120 and 144 frames per second, stripes at three viewing distances, and an HDR flash
  between two bright states.
- Left out: the notes do not say.
- Already decided: what the standard only recommends counts as a failure
  ([ADR 0012](../adr/0012-regular-patterns-in-version-1.md),
  [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md)),
  and its warnings to viewers stay out of the report
  ([ADR 0160](../adr/0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md)).
- Found:
  - [#428](https://github.com/martinfrancois/seizurecheck/issues/428): coarse stripes that fail at 5
    and 9 picture heights passed at the default of 3.2.
  - [#429](https://github.com/martinfrancois/seizurecheck/issues/429): short bursts of flicker at 65
    Hz or faster passed, where a plain count finds 4 to 64 flashes in a second.

## Tools that were run

The reviewers of free tools shared 60 test videos rendered with the Trace Center's generator, and
six variants. On these, seizurecheck had the verdict of the Trace Center's lists on 42 of 60, and
all 18 differences were recorded before. No tool showed a wrong verdict of seizurecheck. The survey
of open tools was out of date and had none of these results. They are on
[#484](https://github.com/martinfrancois/seizurecheck/issues/484), which the group filed together.

### PEAT and the Trace Center's material

- Inspected: the licence of PEAT 1.6, the Trace Center's repositories and two papers.
- Ran: PEAT 1.6 under Wine on generated clips only, as its licence forbids commercial broadcast
  material. On 38 of the 60 videos it had the same verdict as seizurecheck's WCAG rule set. For 9
  videos the lists have a WCAG verdict. PEAT gave it on 5 and seizurecheck on 7. seizurecheck also
  ran on two draft videos at 60 frames per second. Both drafts state a fail. seizurecheck failed one
  and passed the other, in which two parts of the picture change 33.3 ms apart.
- Left out: PEAT's exact limits for red, area and light, and a run on Windows.
- Found: no new issue. Comments on [#94](https://github.com/martinfrancois/seizurecheck/issues/94),
  [#432](https://github.com/martinfrancois/seizurecheck/issues/432),
  [#444](https://github.com/martinfrancois/seizurecheck/issues/444) and
  [#474](https://github.com/martinfrancois/seizurecheck/issues/474).

### EA IRIS

- Inspected: the source of commit 6b901dee.
- Ran: IRIS, its tests, its 15 example videos, the 60 videos, 28 of 29 files of real footage, and
  its time and memory. It had the listed verdict on 38 of 60 videos, as it averages over the whole
  frame.
- Left out: EA's game footage, which is not published, and speed on an idle machine.
- Found: no new issue. Comments on
  [#154](https://github.com/martinfrancois/seizurecheck/issues/154),
  [#428](https://github.com/martinfrancois/seizurecheck/issues/428) and
  [#448](https://github.com/martinfrancois/seizurecheck/issues/448).

### Apple VideoFlashingReduction

- Inspected: the MATLAB, Swift and Metal code.
- Ran: the MATLAB code in Octave, on Apple's test video, 15 made clips, the shared videos and 11
  real files.
- Left out: Apple's own programs on macOS, and which brightness one figure of its summary used.
- Found:
  - [#481](https://github.com/martinfrancois/seizurecheck/issues/481): no text said that the limits
    assume a screen of 200 cd/m2, so a brighter one shows more light.
  - A comment on [#470](https://github.com/martinfrancois/seizurecheck/issues/470).

### FFmpeg's photosensitivity filter

- Inspected: the filter's source in three versions.
- Ran: the filter at three settings on the 60 videos and 29 real files, and seizurecheck on its
  output. At its defaults it changed 4 of 24 videos that the lists fail.
- Left out: whether filtered video causes fewer seizures, which needs a study with people.
- Found:
  - [#470](https://github.com/martinfrancois/seizurecheck/issues/470): no text said that a changed
    file needs a new check.
  - [#476](https://github.com/martinfrancois/seizurecheck/issues/476): a video that comes through a
    pipe was refused as damaged.
  - A comment on [#397](https://github.com/martinfrancois/seizurecheck/issues/397).

### Smaller open tools

- Inspected: the licences first. One entry of the survey, Hydrogen, calls itself malware and was not
  downloaded. PEAT_V2 has no licence, so its source was read and not run. OpenPhotosense and
  flash-guard were read.
- Ran: iris-pse-detection, pulse, flashlint, psv, TooFlashy and video-safety-check on the shared
  videos and up to 10 real files.
- Left out: PEAT_V2's behaviour, and some modes of flashlint, pulse and TooFlashy.
- Found:
  - [#425](https://github.com/martinfrancois/seizurecheck/issues/425): the survey listed that
    malware as a tool.
  - [#443](https://github.com/martinfrancois/seizurecheck/issues/443): Python users can't install
    the program with pip.
  - [#478](https://github.com/martinfrancois/seizurecheck/issues/478): no text said that a failure
    starts up to a second after the first counted flash.
  - Two comments on [#397](https://github.com/martinfrancois/seizurecheck/issues/397).

## Tools that were not run

These reviews rest on published manuals, data sheets, patents and product pages.

### Luma

- Inspected: its paper, its web pages and archived copies. The program needs a sign-in with personal
  data, so it wasn't run.
- Ran: seizurecheck on the 10 clips that Luma's makers published. It gave the stated result on 7,
  and on 9 with a window of Luma's size.
- Left out: whether Luma still works as the paper says, and whether it checks patterns.
- Found:
  - [#432](https://github.com/martinfrancois/seizurecheck/issues/432): a pass can be a fail under
    the red formula of WCAG 2.0 and of the 2018 edition of WCAG 2.1.
  - [#434](https://github.com/martinfrancois/seizurecheck/issues/434): four pages were wrong about
    Luma's red rule or filter.
  - [#437](https://github.com/martinfrancois/seizurecheck/issues/437): the 10 clips were not part of
    the tests.
  - A comment on [#392](https://github.com/martinfrancois/seizurecheck/issues/392).

### Harding FPA

- Inspected: three manuals, the data sheet of its algorithm, its web pages, a list of accepted
  devices and a published case of a test.
- Ran: seizurecheck on the shared clips of the
  [commercial suites](#commercial-quality-control-suites), among them flashing over a fifth of the
  frame.
- Left out: its red definition, its handling of motion and its limit for regular patterns, which no
  document gives. Whether extended flashing alone fails a certificate could not be told either.
- Already decided: one file per run
  ([ADR 0106](../adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)),
  no certificate as a PDF ([ADR 0007](../adr/0007-definite-verdict-per-standard-and-version.md)),
  and no live sources ([README](../../README.md)).
- Found:
  - [#444](https://github.com/martinfrancois/seizurecheck/issues/444): extended flashing over less
    than a quarter of the frame got no warning.
  - [#448](https://github.com/martinfrancois/seizurecheck/issues/448): a pass did not say how close
    the video came to the area limit.
  - [#457](https://github.com/martinfrancois/seizurecheck/issues/457): the HTML report showed only
    the first frame of a failure.
  - [#458](https://github.com/martinfrancois/seizurecheck/issues/458): a report can't carry a
    programme title or number.
  - Evidence on [#408](https://github.com/martinfrancois/seizurecheck/issues/408),
    [#433](https://github.com/martinfrancois/seizurecheck/issues/433) and
    [#460](https://github.com/martinfrancois/seizurecheck/issues/460).

### Hitachi Flicker Check

- Inspected: a brochure of 2013, archived product pages, four patents and Japanese delivery rules.
  Hitachi withdrew the product by 2016.
- Ran: seizurecheck on a checkerboard that inverts, and on six variants of it.
- Left out: every threshold. The one article on it exists in print only.
- Found:
  - [#442](https://github.com/martinfrancois/seizurecheck/issues/442): a checkerboard that inverts 4
    or 6 times a second passed NHK/JBA. It showed up in seizurecheck, on a clip made for a question
    about this tool.
  - [#456](https://github.com/martinfrancois/seizurecheck/issues/456): no text said that a pass does
    not cover subliminal images.

### Commercial quality control suites

- Inspected: what is published on Interra BATON, Telestream Vidchecker, Aurora and Cerify, Venera
  Pulsar and Quasar, Hybrik, Cel-Soft, QScan, Qualify, K-WILL, Leader, MOG and Colorfront.
- Ran: seizurecheck on 13 clips that a holder of a licence could run too.
  [#461](https://github.com/martinfrancois/seizurecheck/issues/461) has their recipes.
- Left out: video-audit.com, a checker in the browser that has a free tier. Its operator is not
  named and it publishes no method. The printed HTML report was not looked at, only its template. No
  document tells what BATON's test "Half flash" is, which method Vidchecker, Aurora and QScan use,
  and which modes of Harding FPA Venera offers.
- Found:
  - [#445](https://github.com/martinfrancois/seizurecheck/issues/445): an example report said that
    patterns are not checked.
  - [#447](https://github.com/martinfrancois/seizurecheck/issues/447): a page said that no such tool
    publishes a red rule, and Cerify's manual prints one.
  - [#455](https://github.com/martinfrancois/seizurecheck/issues/455): no text showed how to check a
    folder of files.
  - [#459](https://github.com/martinfrancois/seizurecheck/issues/459): the HTML report has no layout
    for print.
  - [#460](https://github.com/martinfrancois/seizurecheck/issues/460): failures can't be exported as
    markers for an editing program.
  - [#461](https://github.com/martinfrancois/seizurecheck/issues/461): users of other tools have no
    set of clips to compare with.
  - [#462](https://github.com/martinfrancois/seizurecheck/issues/462): the survey of commercial
    tools is out of date.
  - Comments on [#18](https://github.com/martinfrancois/seizurecheck/issues/18),
    [#408](https://github.com/martinfrancois/seizurecheck/issues/408),
    [#433](https://github.com/martinfrancois/seizurecheck/issues/433) and
    [#446](https://github.com/martinfrancois/seizurecheck/issues/446).

## Questions the evidence leaves open

- What the commercial analysers measure. Results of licence holders on the clips of
  [#461](https://github.com/martinfrancois/seizurecheck/issues/461) would settle it.
- Whether PEAT, Luma and Apple's programs give the same results on the systems they were made for.
  PEAT ran under Wine, Apple's MATLAB code in Octave, and Luma not at all. A run there settles it.
- Whether a Harding FPA certificate fails for extended flashing alone.
- Whether two parts of a picture that change 33.3 ms apart at 60 frames per second change together.
  The Trace Center's draft says so, and its list at 30 frames per second does not
  ([#474](https://github.com/martinfrancois/seizurecheck/issues/474)).
- How a Japanese broadcaster reads the rules of NHK/JBA where the text is short.
- Which primaries the Trace 2024 proposal means for red in wide-gamut video. Its authors would have
  to say.
- What common players show for a file whose container and stream state different colours.
- Whether real camera files of AVC-Intra and XAVC are read rightly. A file of each would show it.
- Whether random inputs near the limits show a contradiction between the rule sets. No such test
  exists.
- More open questions about each tool are on
  [#462](https://github.com/martinfrancois/seizurecheck/issues/462) and
  [#484](https://github.com/martinfrancois/seizurecheck/issues/484).

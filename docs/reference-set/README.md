# Reference set

The reference set is the videos with a known expected result that seizurecheck is tested against and
uses to decide interpretations ([ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)).
It has four kinds of video, and each lives where its licence allows
([ADR 0031](../adr/0031-reference-set-storage.md)).

| Kind | Where it lives | What the repository holds |
| --- | --- | --- |
| Synthetic threshold tests | Rendered when the tests run | The generator and the definitions in `crates/seizurecheck-testgen`, with a digest per video |
| Harmless real footage | The public media repository [martinfrancois/seizurecheck-reference-media](https://github.com/martinfrancois/seizurecheck-reference-media), openly licensed clips only | The commit and the digest of its manifest in [real-footage.toml](real-footage.toml), and the verdicts seizurecheck gave and the report digest of each whole file in [real-footage-results.toml](real-footage-results.toml) |
| Test clips that the makers of another analyser published | Zenodo, [record 7049057](https://zenodo.org/records/7049057), CC BY 4.0 | The digest and the makers' expected result of each clip in [real-footage.toml](real-footage.toml), and seizurecheck's in [real-footage-results.toml](real-footage-results.toml) |
| Real broadcasts with a documented outcome, most of them failures | The maintainer's storage | The list [broadcasts.toml](broadcasts.toml) |

Openly licensed footage that flashes stays at its original sources. [real-footage.toml](real-footage.toml)
names each file by address and digest, and [Real footage](real-footage.md) has the method, the
results and what they show about the analysis.

## Reference disagreements

Keep the original expectation even when its source contradicts it. [ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md)
sets the evidence required to resolve such a disagreement for release acceptance. The
[Trace case ledger](trace-disagreements.md) separates five accepted source-conflict videos from
six accepted Trace timing videos, two accepted Trace kind-only videos, and the six broadcast
timing videos and two broadcast kind-only videos accepted under
[ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md).
With [Trace's corrected WCAG masks](trace-disagreements.md#corrected-wcag-masks), the flash
verdicts match 611 of 642 published expectations and all applicable rules on 317 of 334 videos.
Accepting a source conflict does not increase those counts. Two of the 317 videos fail overall for
a regular pattern, which no list tests, and the ledger names them with their record,
[ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md).

## Luma's test clips

"Luma Test Cases" by Evan Levesque, 2022,
[doi 10.5281/zenodo.7049057](https://doi.org/10.5281/zenodo.7049057), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The clips are used unchanged. The
expected results are those of Tables 1 and 2 of the
[paper on Luma](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf)
(Topaloglu, 2022), kept as published. The paper describes eleven videos. Its video 8, a checkerboard
of fine squares, is not in the record, so clips 8 to 10 are its videos 9 to 11.

Each clip is 480 by 360 pixels at 30 frames per second and lasts 2 s. The WCAG verdicts:

| Clip | What it varies | The paper and Luma | seizurecheck, default | seizurecheck, 480 by 360 mm at 914 mm | Difference |
| --- | --- | --- | --- | --- | --- |
| `test_case_1` | 3 flashes a second | pass | pass | not run | none |
| `test_case_2` | luminance change under 10% | pass | pass | not run | none |
| `test_case_3` | darker state above 0.8 | pass | pass | not run | none |
| `test_case_4` | area of 65 by 45 pixels | pass | **fail** | pass | the default window |
| `test_case_5` | area of 110 by 90 pixels | fail | fail | fail | none |
| `test_case_6` | strip of 440 by 22 pixels | pass | **fail** | pass | the default window |
| `test_case_7` | two squares in opposite step | fail | fail | fail | none |
| `test_case_8` | red share under 0.8 | pass | pass | not run | none |
| `test_case_9` | red change under 20 | pass | pass | not run | none |
| `test_case_10` | red flash | fail | **pass** | not run | the edition of WCAG |

[ADR 0490](../adr/0490-published-test-clips-keep-the-result-their-makers-expect.md) says what the text
supports on the three clips that differ. On clips 4 and 6 it allows both results. The default window
fits a video that fills a 1920 by 1080 display, which is the stricter reading, and the paper's a
smaller screen. On clip 10 it supports the pass: seizurecheck measures the red 0.197 from its grey in
the CIE 1976 UCS diagram, under the 0.2 of the current WCAG 2.1 and 2.2. The paper uses the formula
of WCAG 2.0 and the 2018 edition of WCAG 2.1. `cargo xtask real-footage published` checks the table
([Real footage](real-footage.md#running-it)).

## Synthetic threshold tests

Every limit has a test just inside it and one just outside it
([ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md)). Trace's media are all 30 frames per second and
8-bit sRGB, so the tests in `crates/seizurecheck-core/tests/flash` and
`crates/seizurecheck-core/tests/pattern` add the other frame rates and kinds of content. Each test
runs over the shared tables in `seizurecheck_testgen::frame_rates` and the flash tests' `CONTENTS`,
so a new rate or kind of content is added in one place.

- Every rate means 24, 24,000/1,001, 25, 30,000/1,001, 30, 50, 60,000/1,001, 60 and 120 frames
  per second. The table of rates gives each one the frames that each time of the rule sets
  takes.
- Variable frame times put frames 17, 33 and 50 ms apart in turn, and a frame exactly where the
  limit lies.
- Every kind of content means 8-bit sRGB, 8-bit BT.709 video in narrow range, 10-bit PQ and
  10-bit HLG.
- A limit that the frame rate cannot move is run at 30 and at 25 frames per second, and its test
  says why the rate cannot matter.

| Limit | Frame rates | Variable frame times | Content |
| --- | --- | --- | --- |
| Flash count: six transitions in a row and seven; seven that span one second and one frame less | every rate | yes, and in two decoded Matroska files whose seventh transition comes 1,000 and 999 ms after the first | every kind |
| The 66 ms of a transition under the Trace proposal: a rise over the most frames that count and over one more, the last frame 66 ms after the first and 67, which the other rule sets count between turning points | every rate and 10 | yes | sRGB: a time, and the content changes only how bright each step is |
| Critical difference: 20 cd/m2, NHK/JBA's included, the darker state at 160 cd/m2, Michelson contrast 1/17 | 30 and 25: two frames' light | not timed | sRGB at both; BT.709, PQ and HLG at 25 |
| Flash area: a quarter of the frame and one pixel more | 30 and 25: one frame's pixels | not timed | every kind at 25 |
| WCAG and Trace windows | 30 and 25: one frame's pixels | not timed | every kind at 25 |
| Flashes that move: seven changes that span one second and one frame less | every rate | yes | sRGB: a time |
| Flashes that move: a quarter of the frame | 30 and 25: one frame's pixels | not timed | sRGB: a share of pixels, which the content can't move |
| Flashes that move: a quarter of a window, more than half shared with the last change, at most half as many pixels that change the other way | 30: one frame's pixels | not timed | sRGB: a share of pixels, which the content can't move |
| Red flash count | every rate | yes | every kind |
| The 66 ms of a red transition under the Trace proposal: a change over the most frames that count and over one more | every rate | yes | sRGB: a time |
| Ofcom's 9 frames read leniently as frames of the video: 9 frames apart and 8 | every rate | yes | sRGB: frames, which the content can't move |
| Red share of 0.8 and chromaticity distance of 0.2 | 30 and 25: two frames' colour | not timed | sRGB at both; BT.709, PQ and HLG at 25. On BT.709 the distance sits at the nearest values on both sides of 0.2 for each display, and one pair per display is just over 0.2 where rounding u' and v' would put it under ([ADR 0210](../adr/0210-red-distances-are-compared-on-the-exact-fractions.md)). The share in BT.709 primaries sits on both sides of 0.8 for PQ and HLG in BT.2020 primaries, Display P3 and 625-line content, the share in its own primaries for 525-line content, and a BT.2020 red of its own primaries sits on both sides of 0.2 from a red of BT.709 primaries only ([ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)) |
| Red flash area | 30 and 25 | not timed | every kind at 25 |
| Fast flashes merged at 1/65 s (ISO) and 15 ms (Trace) | 120, 129, 130, 144, 240; at 60 and below transitions in one direction are 33 ms apart or more | yes | sRGB |
| Trace synchrony gate of 20 ms | every rate, 49 and 240 | yes | sRGB: a time between two areas |
| NHK/JBA: more than 3 flashes, more than 5 in the relaxed tier, more than 3 red flashes, more than 3 scene changes | every rate | yes | every kind |
| NHK/JBA: the relaxed tier's 2 s | every rate | yes | every kind |
| NHK/JBA: a run's strength and a scene change over the most frames a change can take and over one more | every rate | yes | sRGB: a time |
| NHK/JBA: 40 cd/m2 of the relaxed tier and of a scene change | 30 and 25 | not timed | sRGB |
| NHK/JBA: the relaxed tier's quarter of the frame, a scene change's 80% | 30 and 25 | not timed | every kind at 25 |
| Extended flashing: 4 s near the limit, a video of 5 s, four runs a second | every rate | yes | every kind, luminance and red |
| Extended flashing: the area | 30 and 25 | not timed | every kind at 25, luminance and red |
| Extended flashing: over the count limit on a small area, six runs and seven | every rate | yes | every kind, luminance and red |
| Extended flashing: 1.5% of the frame over the count limit | 30 and 25 | not timed | every kind at 25, luminance and red |
| Pattern time on screen of 0.5 s | every rate | yes | sRGB: a time |
| Changing pattern: a quarter of the frame, more than 5 pairs | every rate | yes | sRGB |
| NHK/JBA rule 3 read leniently as more than half of the frame: exactly half and 9 pixels more | 30 and 25: one frame's pixels | not timed | sRGB |
| Stationary pattern: pairs, 40% of the frame, band of periods, contrast, the darker stripe's 160 cd/m2 | 30 and 25: one frame | not timed | sRGB at both; BT.709, PQ and HLG at 25 for the pairs, the area and both ends of the band; BT.709 at 30 for the 20 cd/m2 and the darker stripe's 160 cd/m2; PQ and HLG at 30 for the 20 cd/m2, the darker stripe's 160 cd/m2 and the Michelson contrast of 1/17 |

## Real broadcasts with a documented outcome

The broadcasts are copyrighted, so neither this repository nor the public media repository may
hold them. [broadcasts.toml](broadcasts.toml) lists 26 of them: what each clip is, who judged it,
in which bulletin or ruling, where the flashing is, and the verdict per rule set the finding
supports. The header of the file describes every field. The SHA3-256 digest that identifies the
maintainer's recording of a broadcast stays with the recording, in the pins file described below, so
the list carries no detail of a privately held recording
([ADR 0286](../adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)).

Each entry has a precision mark for how well the finding's numbers predict a verdict:

- **A**: the finding states a flash rate and a duration. Ten entries; each has a rebuild.
- **B**: it states durations or counts but no rate. The failure is certain under the rule set the
  regulator applied, but the stimulus can't be rebuilt and the verdict under other rule sets is
  not yet predictable.
- **C**: it says only that the clip failed or passed, or no primary text was read.

The field `checked` says whether the entry was read in the finding itself, rests on secondary
sources only, or still comes from the research summary. No entry comes from the summary any more.
Among the entries on secondary sources, Kaun Banega Crorepati (Sony TV, 2024) is the one where a
regulator did publish a finding, according to a press report, but Ofcom's text could not be
fetched. Its `kind` is empty, as is that of Girls & Boys (BBC Two, 2005), whose finding says
"flashing images" and no more: the test checks those two entries' verdict and not the kind of
their failures.

Left out: films, games and online clips with a flashing warning but no test result (Twilight:
Breaking Dawn Part 1, Incredibles 2, Star Wars: The Rise of Skywalker, Cyberpunk 2077 and others),
because nobody documented a verdict. Kanye West's video is listed because a Harding test was run
on it. Of the versions re-edited to pass, the list holds the one the studio names, with a named
shot in a dated post: the broadcast version of the Demon Slayer: Mugen Train Arc opening.

### Checking the maintainer's files

The test `crates/seizurecheck-decode/tests/broadcasts.rs` reads the list, looks for each broadcast in
the directory the variable `SEIZURECHECK_BROADCASTS` names, and prints one line per entry: "checked"
or "skipped" with the reason. Without the variable every entry is skipped, which is the normal
case on every machine but the maintainer's.

The directory also holds `pins.toml`, which identifies each recording by its SHA3-256 digest:

```toml
[sha3_256]
ofcom-obb-287-the-voice-uk-2015 = "<64 lowercase hexadecimal digits>"
```

The test reads it when it is there. A present file must match the digest pinned for its id,
in `pins.toml` or in the list. The test fails when `pins.toml` names an id the list lacks,
pins an entry that the list pins already, gives a digest that is not 64 lowercase hexadecimal
digits, or holds anything but that one table. The maintainer keeps the evidence that links each
recording to its finding in the same directory. Neither the pins nor that evidence enters the
repository, because they identify a recording that is held privately
([ADR 0286](../adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)).

Files run sequentially. Each analysis uses up to four workers, capped by the available CPU count,
with one worker if that count cannot be read. This bounds the catalog's CPU budget when other
tests run alongside it. It does not shorten the files or change the digest, verdict or failure-kind
checks. Public decoder fixtures check complete analysis equality at one and four workers; those
small fixtures do not establish the speedup on whole broadcasts.

To add a broadcast:

1. Put the file in the directory, named after its `id` with any extension, for example
   `ofcom-obb-275-clubaholic-trailer-2014.ts`. Cut nothing: the digest identifies the file as it
   was obtained.
2. Run the [broadcast test](../releasing.md#cut-a-release) with that directory.
   `ci/run` mounts it read-only in the container. The test fails for the new file and prints
   its digest.
3. Check that the file is the broadcast the finding describes, write down in the directory how
   you checked it, then add the line the test printed to `pins.toml`.
4. Run the same command again. The file must now get every verdict in `expected`, and for an
   expected fail at least one failure of the kind the finding names. Fix the cause of any
   difference, or record why the finding and seizurecheck disagree; never change `expected` to
   match seizurecheck.

The test does not check the time range: the list gives it in the broadcast's own time, and a file
may start anywhere in the broadcast. [ADR 0104](../adr/0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md)
records these choices.

A long recording could be checked in its failing part only, as the real footage is, with the
analysis's time range ([ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md)).
That needs the time range in the file's own time, so each entry would first need the offset of its
file into the broadcast. A range's verdict covers the range only, so a broadcast whose documented
outcome is a pass still needs the whole file. The test reads every file whole until then.

## Rebuilds

For the ten A entries and two documented passes, `seizurecheck_testgen::documented` renders a small
synthetic video from the finding's numbers, and
`crates/seizurecheck-core/tests/documented_cases.rs` checks it under the rule set the regulator
applied. Each value of a rebuild records whether the finding states it or the rebuild assumes it,
and why.

A rebuild proves less than the broadcast would. It shows that flashing at the rate and for the
time the regulator described gets the regulator's verdict, with luminance levels, an area and a
waveform that seizurecheck chose: for an expected fail the weakest the finding allows, for an
expected pass the strongest ([ADR 0103](../adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md)).
It says nothing about the broadcast's motion, its real levels or its real area. The go-public bar
([ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md)) asks for real broadcasts; rebuilds do not satisfy that gate.

| Rebuild | Finding | Checked under | Expected | seizurecheck |
| --- | --- | --- | --- | --- |
| `pokemon-episode-38` | Study group report, 1998: 12 Hz red and blue, 4 s (the 4 s from a secondary source) | ITU-R, Ofcom, ISO, WCAG, Trace 2024, NHK/JBA | Fail, red flashes only | Fail, red flashes only |
| `the-x-factor-2009` | Ofcom bulletin 150: about 15 flashes per second, two sequences, just over 3 s | Ofcom | Fail | Fail in both sequences |
| `bbc-news-at-ten-2010` | Ofcom bulletin 176: about 11 flashes per second for 13 s | Ofcom | Fail | Fail |
| `itv-news-2011` | Ofcom bulletin 181: about 7 flashes in one second | Ofcom | Fail | Fail |
| `clubaholic-trailer-2014` | Ofcom bulletin 275: about 9 flashes per second for about 1.5 s at about 25 s, the rest below the limits | Ofcom | Fail at 25 s only | Fail at 25 s only |
| `south-east-today-2014` | Ofcom bulletin 276: about 6 flashes per second for about 11 s | Ofcom | Fail | Fail |
| `the-voice-uk-2015` | Ofcom bulletin 287: about 12 flashes in just over 1.5 s, about 20 in over 3.5 s | Ofcom | Fail | Fail in both |
| `big-church-day-out-2015` | Ofcom bulletin 297: 9 flashes per second on the whole screen, just over 3 s in two sequences | Ofcom | Fail | Fail in both |
| `geo-news-2019` | Ofcom bulletin 383: 6 flashes in one second, then 4, then the 6 again | Ofcom | Fail | Fail in each |
| `citroen-yes-small-words-2012` | ASA ruling A11-164759: seven pairs of changes in just over half a second over nearly 40% | Ofcom | Fail | Fail |
| `citroen-yes-large-word-2012` | The same ruling: the large word, about 15%, no breach on its own | Ofcom | Pass | Pass |
| `dolce-gabbana-watches-2007` | ASA adjudication of 1 August 2007: flashing over the rate and amplitude limits, area not over 25%; Ofcom called it possibly borderline | Ofcom | Pass | Pass |

The Pokemon rebuild is checked under every rule set with a red flash rule, the NHK/JBA guideline
among them. No regulator applied a standard to the episode, so these verdicts follow from the rule
sets, not from the finding.

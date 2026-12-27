# Real footage

Until this page, seizurecheck had seen only generated frames and small decoder fixtures. This page
runs real video through the `seizurecheck` command: the 25 harmless clips of the public media
repository, five openly licensed files that flash and ten test clips that the makers of another
analyser published. It lists what seizurecheck said, compares that
with what each clip is expected to get, and says what the footage shows about the analysis.

[real-footage.toml](real-footage.toml) lists the footage and the findings.
[real-footage-results.toml](real-footage-results.toml) pins what seizurecheck said about each clip.
[ADR 0130](../adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)
records why it works this way.

## Running it

`cargo xtask real-footage` keeps the files in the directory that `SEIZURECHECK_FOOTAGE` names. Pick a
directory outside the checkout; the files take about 75 MB for the harmless clips, 600 MB for
the footage that flashes and 0.4 MB for the published clips. Run it through `ci/run`, which mounts that directory in the container:

```sh
export SEIZURECHECK_FOOTAGE=/path/to/footage
ci/run cargo xtask fetch-ffmpeg                     # prepare the libraries for the release build
ci/run cargo xtask real-footage check               # fill the cache for the complete check
ci/run cargo xtask real-footage harmless            # the harmless clips, downloaded if missing
ci/run cargo xtask real-footage flashing            # the footage that flashes
ci/run cargo xtask real-footage published           # the test clips other makers published
ci/run cargo xtask real-footage sea-waves-pier.webm # one clip by name
ci/run cargo xtask real-footage --offline           # only what the directory holds
ci/run cargo xtask real-footage --jobs 2            # two files side by side instead of four
ci/run cargo xtask real-footage --program PATH      # a program built before, in place of building one
ci/run cargo xtask real-footage --shared-pattern-scan # two clips on 4 threads, for the shared pattern scan
```

The last one fails unless the program used the pattern scan that answers for two rule sets at once.
No clip here makes that scan compare the lines of the two rule sets. A generated clip in the tests of
the command does. The other runs reach the scan only where a file gets four threads and enough memory
([ADR 0497](../adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md)).

For an empty cache, the task tries the primary address first. If the download fails or its
bytes differ from the pinned SHA3-256, it tries the HTTPS mirrors listed for that file in
order. It reports each source's error when none supplies the pinned file. An offline run
reads only the cache. A cached file with a different digest stays in place for inspection.
[ADR 0384](../adr/0384-use-verified-https-mirrors-for-pinned-downloads.md)

The task downloads the media repository's `manifest.json` at the pinned commit and takes each
clip's address and SHA3-256 digest from it. It downloads a missing file, refuses one whose digest
differs, builds the command in the release profile and runs `seizurecheck --json -` on up to four
files side by side; a file with frames larger than 1080p, or of a size the lists don't give, runs
alone, so that by the command's estimate memory stays under about 10.4 GB. A command that finds
enough spare memory uses more than its estimate, to go faster. On today's clips the four files side
by side still held at most 8,465 MiB together, on 25 December 2026 with 24 processors and spare
memory. Nothing in the code holds them to the count, so measure that peak again when you add a clip
of 1920 by 1080 that flashes over the whole frame
([issue 927](https://github.com/martinfrancois/seizurecheck/issues/927)). `--jobs N` changes the
four, and on fewer than four processors the default is one file per processor. The command without `--threads` analyses on one
thread per processor, so the task gives each command beside others `--threads` with an equal share
of the processors, the processors divided by the jobs and at least 1: 6 threads each for four
files on 24 processors. A file that runs alone gets every processor
([ADR 0128](../adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md)). The
thread count changes no result. The task starts the files it checks alone first, one after the
other, so that it never waits for every running file to end before one of them. It then starts
the others in three groups: unknown work first, ranges with an estimate next, and known whole
files last. Ranges use frame pixels times absolute end time, descending, because the selected
rules read from the start. Whole files keep width times height times frame count, descending
([ADR 0229](../adr/0229-the-real-footage-check-starts-the-longest-runs-first.md)). Time and frame
counts are not compared across groups. An unreadable or overflowing range estimate falls back
to unknown work without changing CLI validation. Equal estimates retain list order. This is a
scheduling estimate; a three-range timing comparison and its limits are recorded in
[ADR 0271](../adr/0271-order-footage-ranges-by-estimated-prefix-work.md). The output
and the results come in the order of the lists whatever the number and the start order, except
that the ranges a file's report gives their verdicts follow that file's `checked` line, before a
range with a run of its own. Each line of its output says `checked` with the time and the
verdicts, `derived` with the verdicts a time range takes from its whole file, `skipped` with the
reason, `changed` for a verdict, an analysis version or a report digest that differs from the
results file, `error` for a run that failed, a range the task cannot give verdicts, or a range run
that differs from its whole file, or `finding` for a difference from the expectation that no
finding explains. It ends with a count of the results, the skipped clips and the errors, and
fails when anything changed, failed or is unexplained.

`ci/run` with `SEIZURECHECK_FOOTAGE` set adds `cargo xtask real-footage --offline --require-all check`.
It requires the manifest, all 25 harmless clips, the ten published clips, Arm-Stroboscope, Lightningblackout1, DOD and
Lightningstorm01. It downloads nothing and fails on a missing file. An offline run by hand
without `--require-all` still skips missing files. The release check includes all five flashing files.
[ADR 0419](../adr/0419-require-four-flashing-files-in-the-complete-check.md) explains the selection.

With the pattern check the harmless clips took 31 minutes on a 24-core machine shared with other work, at a load average of 15 to 20, one clip at a time. Checking all 29 files
whole and the one range with a run of its own took 4,225 s of analysis, one run at a time on 4
processors of that machine
([ADR 0324](../adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md)).

### Time ranges

A long file that flashes names in `real-footage.toml` the spans that get a result of their own,
as `time_ranges` with times as `seizurecheck --from` and `--to` take them. The results pin each
under the file's name followed by the range, such as `tears_of_steel_720p.mov from 5:05 to 5:13`,
beside the result of the whole file under the file's name alone. The ranges were selected from
the measured whole-file failures and the spans this page discusses, with at least 3 s on both
sides, plus some passing spans. When a whole-file run shows a new failing span in a long file,
give it a range.

Every run checks every file whole. A range takes its verdicts from the whole file's report.
Under each rule set it fails when one of the whole file's failures reaches into it, and passes
otherwise, at the rule set's analysis version. A failure's start and end are the times of its
first and last frame, and a range reports the frames shown from `--from` to `--to`, both
included, so a failure reaches in when it starts by the end of the range and ends at or after its
start. The JSON report lists at least one failure for a fail and none for a pass. This costs no
analysis. A range that seizurecheck would refuse for the file, because it is empty or reversed, or
starts or ends after the file, is an error and gets no verdicts.
[ADR 0324](../adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md)
records why, with the measurement behind it.

One range, Tears of Steel from 0:08 to 0:17, has `own_run = true`. Only runs that include the
whole film, such as release verification, check it separately. The complete check leaves it out.
When selected, the task checks it with
`seizurecheck --from 0:08 --to 0:17`, so the command's time-range option keeps a check on real
footage. That run must give the verdicts, or the lack of one, that the whole file gives the
range, and it is compared with its pinned verdicts like every other result. A difference from the
whole file is an error of the run. Its failures and warnings are not compared with the whole
file's: a range run can cut one that crosses an edge of the range, with other times, area and
counts, and give a warning at an edge that the whole file lacks, as the core's time-range tests
allow. Those tests check the details on generated video. When a range run differs from the whole
file, find out why. Don't widen the range to make it agree. The historical flash comparison is in [Results in time ranges](#results-in-time-ranges).

A range run is the result of a video holding only the frames seizurecheck read for it, from its
margin before to its margin after
([ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md)). The
footage task selects all six rule sets, including WCAG. Its luminance analysis retains turning
points without an age cutoff, so a range run reads from the start of the file
([ADR 0235](../adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md)), and a range that
ends late costs about as much as its whole file. That is why only one short range early in a file
has a run of its own.

### When the results change

A change to the analysis can move a verdict on real footage. The task then fails and prints each
change. Find out why the verdict moved, looking at the stills of the HTML report
(`seizurecheck --html report.html <file>`). If the change is right, record the new results and say in
the pull request which clips changed and why:

```sh
ci/run cargo xtask real-footage --record
```

A record that gives an error, such as a failed run or a range a whole file cannot give verdicts,
writes nothing, so that every range keeps the verdicts of the whole file next to it. A record of a
selection writes the clips it checked and keeps the others.

A change that alters a verdict also raises that rule set's analysis version
([ADR 0032](../adr/0032-tool-version-and-analysis-version-per-standard.md)), so the recorded
version moves with it.

For each whole file and each run on a stated screen, the results also pin the report digest: the
SHA3-256 digest of the JSON report without `tool_version`, as the smoke test computes it. Any changed time, area, count or
word of the report changes it, and so does a new field. A whole file whose digest is not pinned
also counts as a change. After a change to the report or to any result, record again and say
which digests changed and why. `--record` writes the digest of every file. The time ranges pin
no digest: the digest of the whole file covers every failure in them
([ADR 0290](../adr/0290-pin-the-report-digest-of-each-whole-footage-file.md)).

### Moving to a new commit of the media repository

Change `commit` and `manifest_sha3_256` in `real-footage.toml`, run the task with `--record`, and
explain every new or changed result.

## What each clip is expected to get

**Harmless clips: a pass under every rule set.** The media repository chose them as ordinary
footage with no flash in it, and its README says a checker that flags one has a false positive.
The broadcast rule sets (ITU-R BT.1702-3, Ofcom, ISO 9241-391) must pass them. WCAG 2.3.1 and the
Trace 2024 proposal limit a much smaller area (WCAG: a quarter of a 341 by 256 window, about 1%
of a 1920 by 1080 frame, by default), so a small part that really flashes can fail them by
design. A fail under those two was looked at frame by frame before calling it right or wrong.
The NHK/JBA guideline has a verdict on every clip since the command offered it; the
[results](#results) say which harmless clips fail it and why.

Trace 2024 is a proposal, not a standard
([reading the output](../reading-the-output.md#proposals)).

**Footage that flashes: no outside verdict.** Nobody has published a verdict for these files. The
results are observations, checked against the stills of the HTML report and against contact sheets
of the failing seconds: does seizurecheck report flashing where and when the frames show it?

**Published test clips: what their makers expect.** Luma's ten clips have an expected WCAG verdict
each, kept as published, and none under the other rule sets. Four are also checked on a stated
screen, with the results named `luma-test_case_4.mp4 on 480x360mm at 914mm` and the like. The
[reference set](README.md#lumas-test-clips) has the table and
[ADR 0490](../adr/0490-published-test-clips-keep-the-result-their-makers-expect.md) the reasons for
each difference.

**Every clip: a verdict.** A file that seizurecheck refuses is a finding.

Every difference is a `[[finding]]` in `real-footage.toml`. No threshold, interpretation or
expectation was changed to make a difference go away.

## How the frames were looked at

Flashing video can be a hazard to watch, so nobody played any of these files. The stills come from
the HTML reports, which never animate. For each failure, FFmpeg cut the failing second into a
contact sheet: every frame of the failing window side by side, cropped to the window the report
names, as one still image.

## Recording refresh of 30 November 2026

On 30 November 2026, a Linux x86-64 GNU build of the detector at revision
`6fc411ac70c22e58723b8ba1a0d1b371b8343f7a` recorded all 55 entries again: the 26 marked time
ranges and the 29 whole files, with `cargo xtask real-footage --offline --record` and the same
with `--whole-file`, one file group at a time. Every run ended with no skips or errors. Of the
330 rule-set results, 275 changed analysis version and every verdict matched the previous
recording. ITU-R, Ofcom and ISO then used version 34, NHK/JBA 33, WCAG 16 and
Trace 12. The versions rose with [PR 308](https://github.com/martinfrancois/seizurecheck/pull/308)
for the pattern check and [PR 309](https://github.com/martinfrancois/seizurecheck/pull/309) for WCAG
red flashes.

All 29 report digests changed. Every report names the analysis versions and lists the
interpretations. PR 308 reworded the two on the pattern check and PR 309 the one on red
flashes.

The whole-file reports of the previous recording are older than
[PR 306](https://github.com/martinfrancois/seizurecheck/pull/306), which reworded the interpretation
on balanced transitions. Compared with them, 173 of the 174 rule-set results are equal in
everything but the analysis version and the interpretations: the same failures, warnings,
transition counts and evidence notes. The one that differs is the WCAG result of the DOD
recording. It has one more stretch in which it counts one red transition, from 63.030 to 63.864
seconds, and two such stretches end one frame later, at 61.295 instead of 61.261 seconds and at
102.102 instead of 102.069 seconds. Its four failures are the same.

The x86-64 Linux musl archive built from `6b5d2e89b9c3ddd9481af3325b9234c11ba306e0` then checked
the 29 whole files against this recording: 29 checked, no skips or errors, and every verdict,
analysis version and report digest equal. The executable's SHA-256 was
`da79511d0461becadc2e72b7bf09a93415bcfea17033fd187d8c439a45c73ca9`. Between `6fc411ac` and
`6b5d2e89` only documentation and one test file changed.

This refresh compared only the verdicts of the time ranges, not their failures with those of
the whole files. The whole-file failures are those of the previous recording, but its
comparison below was made at the earlier analysis versions.

## Recording refresh of 20 November 2026

The packaged x86-64 Linux musl archive
analysed 29 whole files and 26 marked time ranges. Each ran separately through the packaged
CLI under all six rule sets. All 55 reports matched their input digests. Of the 330 rule-set results,
275 changed analysis version and every verdict matched the previous recording. ITU-R, Ofcom
and ISO then used version 33, NHK/JBA 32, WCAG 15 and Trace 12.
The executable's SHA-256 was `3d1686db4861c89cd5831a6e189154d945baf2937ddebf572937c4ff2b1721f7`.

Nine of the 24 harmless clips fail at least one rule set. The original pass labels differ from
22 of the 144 verdicts. ITU-R, Ofcom, ISO and NHK/JBA each account for two of
those differences, WCAG for eight and Trace for six. The footage manifest lists all 22.
The [motion findings](#1-motion-counts-as-flashing) describe the scenes and the reasons for review.

On the three files with marked ranges, all 209 whole-file failures inside those ranges
matched the corresponding range reports, including their endpoints, counts and areas.
The 26 range runs produced no additional failures. Four whole-file WCAG luminance failures
fall outside the marked ranges. In the DOD recording one spans 251.017–251.218 seconds.
In *Tears of Steel* the spans are 303.958–304.083, 378.875–378.958 and 512.250–512.292 seconds.
All four have the same endpoints in the archived WCAG version 12 and 14 measurements.

## Recording refresh of 19 November 2026

On 19 November 2026, the detector at revision
`08a6608b02488b83f347f0af4d90b83e81b7452a` checked the 26 flashing ranges, two short whole
files and three remaining long whole files against the digest-checked local cache. Both tasks
completed: 28 range-or-short-file records and three long-file records, with no skips or errors.
Every verdict matched its previous recording. Recording these observations changed 127 analysis
version fields across 31 records, without changing a verdict or an original expectation in
`real-footage.toml`.

Together with the 24 harmless records refreshed for
[PR 274](https://github.com/martinfrancois/seizurecheck/pull/274), the combined recording in `5208e44c` listed
ITU-R, Ofcom and ISO analysis version 28, NHK/JBA version 27, WCAG version 13 and Trace version 12.
The refresh checks recorded verdicts. It is not a new comparison of every failure span between
ranges and whole files, and does not show that the selected ranges cover every current failure.

The two recording commands, with `SEIZURECHECK_FOOTAGE` set as above, were:

```sh
ci/run cargo xtask real-footage --offline --record --jobs 4 flashing
ci/run cargo xtask real-footage --offline --record --whole-file --jobs 2 \
  DOD_100849516-720x406-800k.mp4 Lightningstorm01.webm tears_of_steel_720p.mov
```

They ran in separate checkouts of the same detector revision to avoid concurrent writes to the
results file. The final recording combines their measured records. The host was shared and CPU
allocations changed during the run, so these runs provide validation, not a speed comparison.

## Results

The runs used `main` at 5250b88, built in the release profile in the CI container, on an x86-64
machine with 24 cores, one clip at a time. Every rule set reported analysis version 3, except WCAG
2.3.1 and the Trace 2024 proposal at 2. On `main` at 56331e0, which adds NHK/JBA to the core, all
29 files got the same results again.

Once the command offered the NHK/JBA guideline
([ADR 0147](../adr/0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md)), a
run at analysis version 2 gave every clip the NHK/JBA verdict it gets under ITU-R BT.1702-3. The
two harmless clips that fail it are motion (finding 1): the street pan breaks the strength limit
of the relaxed tier at 7.95 s over 26.4% of the frame, and the credits crawl breaks its strength
limit from 0.91 s over 34.6% and the tier's duration limit of 2 s from 2.04 s. The run used the
commit that offered the guideline; the tables below have no NHK/JBA column. Their verdicts are the
ones `real-footage-results.toml` records and `cargo xtask real-footage` checks, and the spans and
shares under footage that flashes come from whole-file reports of `main` at 22d3b6ab.

### Harmless clips

| Clip | ITU-R | Ofcom | ISO | WCAG | Trace 2024 |
| --- | --- | --- | --- | --- | --- |
| `tears-of-steel-bridge-daylight.mov` | pass | pass | pass | pass | pass |
| `tears-of-steel-street-pan.mov` | fail | fail | fail | fail | fail |
| `tears-of-steel-dark-interior.mov` | pass | pass | pass | fail | pass |
| `tears-of-steel-credits-crawl.mov` | fail | fail | fail | fail | pass |
| `tears-of-steel-robots-bridge-1080p.mov` | pass | pass | pass | pass | pass |
| `sintel-cave-dark.mkv` | pass | pass | pass | pass | pass |
| `sintel-credits-slow-fade.mkv` | pass | pass | pass | pass | pass |
| `big-buck-bunny-meadow-1080p60.mp4` | pass | pass | pass | fail | fail |
| `big-buck-bunny-forest-2160p60.mp4` | pass | pass | pass | pass | fail |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | pass | pass | pass | fail | fail |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | pass | pass | pass | pass | pass |
| `cosmos-laundromat-4k-10bit.mp4` | pass | pass | pass | pass | pass |
| `lucy-spacecraft-portrait.mp4` | pass | pass | pass | pass | pass |
| `lucy-dinkinesh-approach-10fps.mp4` | pass | pass | pass | pass | pass |
| `dog-cart-1947-4x3.mpg` | pass | pass | pass | fail | fail |
| `car-park-portrait-25fps.mpg` | pass | pass | pass | fail | fail |
| `fence-line-prairie.webm` | pass | pass | pass | pass | pass |
| `sea-waves-pier.webm` | pass | pass | pass | fail | pass |
| `bird-720p.webm` | pass | pass | pass | pass | pass |
| `arctic-ice-graphics-50fps.webm` | pass | pass | pass | pass | pass |
| `iss-lab-interlaced-sd.mpg` | pass | pass | pass | pass | pass |
| `jwst-structure.gif` | pass | pass | pass | pass | pass |
| `bouncing-beach-ball.png` | pass | pass | pass | pass | pass |
| `simple-animated-clock.webp` | pass | pass | pass | pass | pass |
| `lucy-dinkinesh-approach.avif` | pass | pass | pass | pass | pass |

Every one of the 25 clips got a verdict. Under the broadcast rule sets 23 pass and 2 fail. Under
WCAG 17 pass and 8 fail; under the Trace proposal 19 pass and 6 fail. 16 pass every rule set.
Every fail comes from motion, not from a flash (finding 1).

### Footage that flashes

| File | ITU-R | Ofcom | ISO | WCAG | Trace 2024 | Where seizurecheck reports it |
| --- | --- | --- | --- | --- | --- | --- |
| `Lightningblackout1.webm` | fail | fail | fail | fail | fail | 1.12 to 1.68 s, 74% to 78% of the frame under ITU-R, Ofcom and ISO |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | fail | fail | fail | fail | fail | 6.43 to 12.40 s, 79% to 82% of the frame under ITU-R, Ofcom and ISO; WCAG and Trace also earlier and later |
| `DOD_100849516-720x406-800k.mp4` | fail | fail | fail | fail | fail | 151.68 to 152.32 s; ITU-R, Ofcom and ISO within 151.78 to 152.25 s, 27% to 32% of the frame |
| `Lightningstorm01.webm` | fail | fail | fail | fail | fail | 65.47 to 65.82 s and 194.32 to 194.81 s, 58% to 91% of the frame under ITU-R, Ofcom and ISO; WCAG also at 69.12 s, Trace also at 62.18 and 69.12 s |
| `tears_of_steel_720p.mov` | fail | fail | fail | fail | fail | 17 spans under ITU-R and 16 under Ofcom and ISO, among them 308.4 to 309.0 s and 491.8 to 494.2 s |

What is on screen, from the stills and contact sheets:

- `Lightningblackout1.webm`: four lightning flashes light the whole sky between 0.6 and 1.2 s.
  seizurecheck fails every rule set when the seventh transition arrives at 1.12 s, which matches the
  research's frame-average measurement (flashes at 0.64, 0.78, 0.99 and 1.13 s). The second burst at
  9.8 to 10.4 s has three flashes, six transitions, which no rule set counts as a flash failure;
  NHK/JBA fails a scene change from 10.25 to 11.16 s.
- `Arm-Stroboscope_RaumZeitPiraten.mp4`: a strobe lights spinning discs from 6.2 to 10.2 s, the
  whole frame alternating every one to three frames. The broadcast rule sets fail from 6.43 s:
  ITU-R to 10.90 s over 79.3% of the frame and again from 11.00 to 11.93 s over 26.3%, Ofcom and
  ISO to 12.40 s over 82.2%. WCAG fails already at 0.73 s, where the strobe's LEDs blink on the
  circuit board: a small light, but more than a quarter of the WCAG window, which is the rule
  working as written. A green-lit disc under the strobe then fills the WCAG window and fails WCAG
  from 18.70 s and the Trace proposal from 19.73 s, but covers too little of the frame for the
  broadcast rule sets.
- `DOD_100849516-720x406-800k.mp4`: a night-vision shot of a soldier firing. Between 151.3 and 151.7
  s three muzzle flashes light the whole frame green. That is three flashes, six transitions, which
  the broadcast rule sets allow; the next transition falls in a smaller part of the frame, enough
  for the WCAG window and the Trace proposal at 151.7 s. Counted between turning points as well,
  the slower pixels at the edge of the lit area take it to 27.5% of the frame under ITU-R, which
  fails from 151.85 s, and to 32.1% under Ofcom and ISO, which fail from 151.78 s
  ([ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)).
  This matches the frames. At 212.1 s two lights flicker in the night-vision picture, which fails
  WCAG and the Trace proposal, the second on 0.9% of the frame.
- `Lightningstorm01.webm`: lightning lights the whole sky several times in under a second at 65.5 s
  and at 194.3 s, with the bands of a rolling shutter. The fails match.
- `tears_of_steel_720p.mov`, the whole 734 s film: ITU-R fails in 17 spans, Ofcom and ISO in 16.
  Two are the ranges the research found. At 308.4 to 309.0 s a robot's blue hologram flickers every
  two frames over 42% to 45% of the frame; at 491.8 to 494.2 s rifle fire lights the church, over
  81% to 85% of the frame. Both match the frames. At 48.3 s, over 35% to 40% of the frame, the
  camera moves past glowing holographic panels; the contact sheet does not settle whether the
  panels flicker or only move. Four spans are motion (finding 1): a grid of laser beams crosses the
  frame at 210.3 to 211.4 s, the two between 271.7 and 284.7 s are the street pan that the harmless
  clip `tears-of-steel-street-pan.mov` was cut from, and 655.9 to 695.0 s is the end credits crawl.
  Two last a few frames: a hologram that turns into a robot at 417.0 s and a blurred object close
  to the camera at 521.8 s, see [Changes over two frames](#changes-over-two-frames). The remaining
  spans, eight under ITU-R and six under Ofcom and ISO, between 465.5 and 473.6 s and between 494.5
  and 503.7 s, are fast fight scenes with robots, debris and gunfire; the contact sheets show fast
  motion over most of the frame and don't tell how much of the fail is flashing and how much is
  motion. Telling the two apart is open research (issue #37, issue #397). Ofcom and ISO also
  fail one frame at 602.0 s, over 25.3% of the frame, among the flashes from 594.4 to 610.8 s that
  WCAG and the Trace proposal fail. WCAG fails in 77 spans and the Trace proposal in 41, many of
  them in the same scenes.

In every file, seizurecheck reports flashing where the frames show it, at the time they show it. Where
it reports more, the cause is motion (finding 1), or, for six to eight spans of Tears of Steel,
something the stills can't settle.

### Results in time ranges

The results above come from whole files. The three long files that flash also have time ranges,
26 in all, whose verdicts come from their whole files as [Time ranges](#time-ranges) says.
`Lightningblackout1.webm` and `Arm-Stroboscope_RaumZeitPiraten.mp4` have none: the first is 15 s
long, and the second fails almost throughout its 47 s, so its ranges would cover the whole file.
The comparisons below ran each range on its own.

After the flash analysis began expiring a pixel's last direction after the counting window
([ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md)), the
historical comparison found 227 failures and warnings of the three whole files reaching into
a range. Each appeared in the range's report with equal times, counts, area and bounds. None
crossed an edge of its range. This measured comparison does not establish universal range
equivalence, particularly for the pattern check's earlier opposing motion observations.

| File | Ranges | Failures in the ranges | Different from the whole file |
| --- | --- | --- | --- |
| `DOD_100849516-720x406-800k.mp4` | 4 | 6 | none |
| `Lightningstorm01.webm` | 3 | 17 | none |
| `tears_of_steel_720p.mov` | 19 | 186 | none |

Before that, the analysis kept each pixel's last direction for the whole file. A range starts
without it at its margin, so it counted a run where the whole file continued one, and 16 of the 23
ranges of that time found more than the whole file: a larger area, a failure one frame longer or
earlier, or one more failure. The largest was the Trace failure on the hologram at 308.42 s of
Tears of Steel, 151,056 pixels in the range 5:05 to 5:13 and 105,885 in the whole file. In DOD 3:04
to 3:11 WCAG failed at 187.05 s, where the whole file passed it ([issue
66](https://github.com/martinfrancois/seizurecheck/issues/66)). The whole files then gave the ranges'
numbers: 151,056 pixels for the hologram, and the WCAG failure at 187.05 to 187.42 s on 4,975
pixels. Both are 212,181 and 7,315 pixels since a change over two frames counts, in the ranges and
in the whole files.

NHK/JBA and ITU-R BT.1702-3 agree on every range except Lightningstorm 2:00 to 2:10.
NHK/JBA fails it on scene changes from 2:04.98 to 2:05.75 over 96.2% of the frame. ITU-R
BT.1702-3 has no scene-change limit. The whole file fails NHK/JBA in the same span.

### Vivid red in the luminance flash area

In *Tears of Steel* from 3:25 to 3:35, the grid of orange laser beams now fails NHK/JBA.
Version 1 gave a relaxed-tier warning. Version 2 reports a luminance flash failure under
rule 1 (3) from 210.46 to 211.25 s over 39.4% of the frame. A red transition inside the
flashing area rules out the relaxed tier
([ADR 0407](../adr/0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md)).
This is the only change of verdict in the 26 ranges. All 29 whole-file verdicts stay the same.

Six whole files have new NHK/JBA failures under rule 1 (3). Those six reports and the report
for `DOD_100849516-720x406-800k.mp4` also explain how vivid red rules out the relaxed tier.
The two lightning reports now list the BT.709 red test among the readings evaluated
for three luminance failures. In the other 22 reports, only the NHK/JBA analysis version changes.
All 29 report digests include that version.

| File | Failures before | Failures now | Warnings before | Warnings now |
|---|---:|---:|---:|---:|
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | 3 | 6 | 1 | 0 |
| `Lightningblackout1.webm` | 2 | 3 | 0 | 0 |
| `Lightningstorm01.webm` | 4 | 6 | 0 | 0 |
| `tears-of-steel-credits-crawl.mov` | 2 | 3 | 0 | 0 |
| `tears-of-steel-street-pan.mov` | 1 | 2 | 0 | 0 |
| `tears_of_steel_720p.mov` | 25 | 38 | 2 | 0 |

### Changes over two frames

A change counts when it reaches the critical difference at most 66 ms after the first frame that
shows it ([ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)).
At the 24 and 25 frames per second of these files that is a change over two frames, where it was
one. A run of every clip, the long files in the time ranges they had then, at analysis version 10
of ITU-R, Ofcom and ISO, 5 of WCAG and the Trace proposal and 8 of NHK/JBA, gave 17 of the 294
verdicts as a fail where they were a pass, and no pass where there was a fail. One harmless clip is
among them:

- `car-park-portrait-25fps.mpg` failed the Trace proposal from 4.32 to 4.52 s on 355 pixels and
  from 4.8 to 5.08 s on 655, of 921,600. The contact sheet shows the handheld pan past the white
  car that fails WCAG already, and no flash (finding 1). The table of harmless clips above has
  the new verdict.

The other 16 were in seven ranges of Tears of Steel. WCAG had failed in each of them before.

- 0:08, 2:37, 5:28 and 9:27 failed the Trace proposal too: from 12.42 s on 2.0% of the frame, from
  162.04 s on 1.2%, from 332.12 s on 0.8% and from 335.58 s on 4.4%, and from 571.08 s on 1.6%.
- 3:27, now the range from 3:25: a grid of orange laser beams crosses the frame while the camera
  tilts down. Ofcom and ISO failed from 210.38 to 211.29 s over 42.9% of the frame, ITU-R from
  210.62 to 211.0 s over 28.5%, the Trace proposal on 1.1%. NHK/JBA passed. The beams are thin bright
  lines that move across the pixels, which is motion (finding 1).
- 6:53: a pale hologram turns blue and gives way to a dark robot within half a second. ITU-R,
  Ofcom and ISO failed from 416.96 to 417.12 s over 27.4% of the frame, and NHK/JBA on the strength
  of its relaxed tier over 27.5%.
- 8:38: a blurred object passes close to the camera in front of a bright hall. Ofcom and ISO failed
  from 521.75 to 521.96 s over 30.6% of the frame, ITU-R from 521.83 s over 27.3%, and NHK/JBA on
  the strength of its relaxed tier over 27.1%.

The contact sheets of the last two show an effect and fast motion over more than a quarter of
the frame. They don't tell how much of each fail is flicker and how much is motion, like the
fight scenes above (issue #37).

The whole files, analysed before and after that change, showed what those ranges left out. Tears
of Steel then failed WCAG in 74 spans where it had failed in 50, and the Trace proposal in 41 where
it had failed in 25. 22 of the WCAG spans and 7 of the Trace spans were not 3 s inside a range, so
the file got two new ranges, 3:43 to 4:07 and 6:24 to 6:41, and nine longer ones. The last of them,
11:49 to 12:01, also held a new warning of Ofcom and ISO. The stills of those spans show people who
talk and gesture close to the camera, a walker in front of a building, a hand on a console, the
animated credits and a camera move over a heap of robot parts. That is motion, which counts as
flashing (finding 1). The DOD file had one new span, the two lights at 212.1 s, and got a range for
it. `Lightningstorm01.webm` failed in the same spans as before. No verdict of a whole file moved.

### Time

Measured around each run of `main` at 97a828f3 on 2026-11-14: the wall time of the command.
"Frames per second" is the clip's frame count divided by the time. For the animated images
seizurecheck also analyses the loop for 5 s past the end
([ADR 0078](../adr/0078-animated-images-are-analysed-as-loops.md)), so it handles more frames than
the count says. The analysis has changed since that commit. The peak memory of today's analysis
is in
[ADR 0576](../adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md) and,
for the clips not measured again since version 0.5.0, in
[ADR 0572](../adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md).

| Clip | Size | Frame rate | Frames | Seconds | Frames per second |
| --- | --- | --- | --- | --- | --- |
| `tears-of-steel-bridge-daylight.mov` | 1280x534 | 24 | 193 | 6.2 | 31 |
| `tears-of-steel-street-pan.mov` | 1280x534 | 24 | 193 | 7.3 | 26 |
| `tears-of-steel-dark-interior.mov` | 1280x534 | 24 | 193 | 4.9 | 39 |
| `tears-of-steel-credits-crawl.mov` | 1280x534 | 24 | 193 | 9.8 | 20 |
| `sintel-cave-dark.mkv` | 1280x544 | 24 | 194 | 7.2 | 27 |
| `sintel-credits-slow-fade.mkv` | 1280x544 | 24 | 194 | 6.3 | 31 |
| `big-buck-bunny-meadow-1080p60.mp4` | 1920x1080 | 60 | 482 | 49.3 | 10 |
| `big-buck-bunny-forest-2160p60.mp4` | 3840x2160 | 60 | 386 | 156.4 | 2 |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 1920x1080 | 30 | 242 | 20.2 | 12 |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 1920x1080 | 30 | 242 | 17.8 | 14 |
| `cosmos-laundromat-4k-10bit.mp4` | 4096x2160 | 24 | 204 | 90.9 | 2 |
| `lucy-spacecraft-portrait.mp4` | 1080x1920 | 30 | 241 | 27.6 | 9 |
| `lucy-dinkinesh-approach-10fps.mp4` | 1600x700 | 10 | 98 | 2.8 | 36 |
| `dog-cart-1947-4x3.mpg` | 352x240 | 30000/1001 | 127 | 1.5 | 84 |
| `car-park-portrait-25fps.mpg` | 720x1280 | 25 | 130 | 6.5 | 20 |
| `fence-line-prairie.webm` | 1920x1080 | 30000/1001 | 180 | 13.6 | 13 |
| `sea-waves-pier.webm` | 1920x1080 | 30 | 179 | 15.8 | 11 |
| `bird-720p.webm` | 1280x720 | 30000/1001 | 255 | 10.7 | 24 |
| `arctic-ice-graphics-50fps.webm` | 1280x720 | 50 | 400 | 9.9 | 40 |
| `iss-lab-interlaced-sd.mpg` | 720x512 | 30000/1001 | 120 | 2.6 | 45 |
| `jwst-structure.gif` | 500x332 | 4 | 40 | 0.5 | 80 |
| `bouncing-beach-ball.png` | 100x100 | 40/3 | 20 | 0.05 | 400 |
| `simple-animated-clock.webp` | 211x211 | 25 | 287 | 0.6 | 495 |
| `lucy-dinkinesh-approach.avif` | 1600x700 | 10 | 80 | 3.5 | 23 |
| `Lightningblackout1.webm` | 720x1280 | 57/4 | 213 | 7.8 | 27 |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | 1920x1080 | 30 | 1423 | 128.0 | 11 |
| `DOD_100849516-720x406-800k.mp4` | 720x406 | 30000/1001 | 10753 | 112.6 | 95 |
| `Lightningstorm01.webm` | 1280x720 | 57/4 | 2833 | 98.5 | 29 |
| `tears_of_steel_720p.mov` | 1280x534 | 24 | 17620 | 595.4 | 30 |

The 24 harmless clips took 472 s together, 247 s of it for the two clips at 4K. The row of
`dog-cart-1947-4x3.mpg` was measured on its own (finding 2).

## Findings

The numbered findings below are what the runs showed. The footage findings in
`real-footage.toml`, one per clip and rule set, point to findings 1 and 2.

### 1. Motion counts as flashing

Two clips fail ITU-R, Ofcom and ISO during sustained motion.

- `tears-of-steel-credits-crawl.mov`: dense columns of small white text scroll up over a dark
  background. ITU-R fails from 0.92 s over 34.9% of the frame; Ofcom and ISO from 0.83 s over
  37.8%; WCAG over 47.8% of its window. Each pixel in a column of text sees strokes pass several
  times a second.
- `tears-of-steel-street-pan.mov`: the camera follows a man walking past railings, windows and
  brick facades. Ofcom and ISO fail from 7.71 s over 31.9% of the frame, ITU-R from 7.96 s over
  26.6%, the Trace proposal from 7.5 s, WCAG from 6.96 s over 81% of its window.

Seven fail only WCAG, the Trace proposal or both. One is the rotating spoked wheel in
`dog-cart-1947-4x3.mpg`, which now gives a verdict as described in finding 2. The other six show
a butterfly beating its wings in front of the rabbit
(`big-buck-bunny-meadow-1080p60.mp4`, WCAG 43.4% of the window), a bow and arrow moving through a
close-up (`big-buck-bunny-fade-to-black-1080p30.mp4`, WCAG 29.3%; the fade to black itself
passes), a swinging branch in the forest (`big-buck-bunny-forest-2160p60.mp4`, Trace 1.1% of the
frame), a handheld pan past a white car (`car-park-portrait-25fps.mpg`, WCAG up to 65.4%, Trace
655 pixels), a pan past a ferris wheel over waves (`sea-waves-pier.webm`, WCAG 32.7%) and a pan
across lamp rigs in the dark (`tears-of-steel-dark-interior.mov`, WCAG 43.7%).

Every one of these failures reports at least 7 transitions in one second, where more than 6
fails. The cause is the per-pixel reading of
[ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md): an edge that moves
back and forth across a pixel, or a line of text that passes it, gives that pixel opposing
changes over the critical difference, the same as a flash would. ITU-R BT.1702-3 Annex 3 names
motion estimation and compensation as a step of the measurement; seizurecheck has none. The research
listed motion as a gap with no published method, to be settled by step 2 of the four-step
procedure ([ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)) with harmless
footage. These clips are the first of that footage.

What each fail is, judged from the frames and the numbers above:

| Clip | Rule sets | Judgement |
| --- | --- | --- |
| `tears-of-steel-credits-crawl.mov` | ITU-R, Ofcom, ISO | Defect: a false alarm. Text that scrolls is not a flash, and ITU-R BT.1702-3 puts motion compensation in the measurement to stop exactly this. |
| `tears-of-steel-street-pan.mov` | ITU-R, Ofcom, ISO | Defect: a false alarm, for the same reason, from a tracking shot. |
| `tears-of-steel-credits-crawl.mov`, `tears-of-steel-street-pan.mov` | WCAG, and Trace for the pan | The rule working as written, as seizurecheck reads it. |
| The seven clips that fail only WCAG or Trace | WCAG, Trace | The rule working as written, as seizurecheck reads it. |

"As written" means this. WCAG 2.3.1 defines a flash by opposing changes in relative luminance over
an area and says nothing about motion. The paper that publishes the Trace proposal states that "no
specific, actionable guidance" exists on motion compensation; it quotes Binnie on motion such as
"running feet, trains passing, … fast pans", but sets no rule for it, so the proposal as written
counts a fast pan like any other change. In each of these clips the pixels seizurecheck counts do go
lighter and darker by more than the limits, more than three times in a second, over more than the
area the rule set allows. Nothing in the counting is wrong. Whether a beating wing or a passing car
should count is a question for the interpretation, not a bug in the code. None of these clips looks
like a flash to a viewer, so the expectation stays a pass, and each fail stays a footage finding.
The first release keeps motion in the count; telling motion from flashing is open research (issue
397). A fix changes verdicts, so nothing here changes the analysis; the
question is [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37).

### 2. Zero stuffing in an MPEG-1 clip was read as damage

seizurecheck used to give no verdict for `dog-cart-1947-4x3.mpg` and said the file was damaged at
frame 56. With `-err_detect bitstream`, which seizurecheck sets
([ADR 0080](../adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md)), FFmpeg's MPEG-1 decoder
found 2598 bits left over after the last macroblock of the picture's last slice. It then conceals
that slice and marks the frame corrupt. The media repository's FFmpeg 8.1.2 decodes all 127 frames
without the flag and without a message.

Three pictures of the clip end that way, with 2598, 5888 and 2661 bits left over, and every one
of those bits is zero. A sequence header follows each of them. ISO/IEC 11172-2 lets an encoder
put any number of zero bytes before a start code, so these bits are stuffing, not damage. Since
[ADR 0172](../adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md)
the decoder leaves such zero bytes at the end of an MPEG-1 packet out before FFmpeg reads it,
where the group time codes and temporal references show that no picture is missing there, and
FFmpeg still checks every other bit. Each of the three pictures ends a group of 15, and the next
group's time code is 15 pictures on. Since
[ADR 0183](../adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)
the zero bytes stay in the packet, and the same count shows them to be stuffing. The clip passes
the broadcast rule sets and NHK/JBA, and
fails WCAG and the Trace proposal on the turning wheel of the cart (finding 1). Its row of the
time table was measured on 2026-11-15 with that change, at a load average of 11 to 15, and not
with the other rows. [Issue 38](https://github.com/martinfrancois/seizurecheck/issues/38) has the
analysis.

Every other file decoded, including the animated WebP that the media repository's own FFmpeg
8.1.2 can't decode, the interlaced MPEG-2 4:2:2 clip, the 10-bit AV1 clip without colour tags and
the animated AVIF.

### 3. The report didn't show where a Trace failure was

A failure under the Trace proposal named the whole frame as its region, and the HTML report
outlined the whole frame, although the pixels over the limit could be 0.007% of it (143 pixels on
the fade-to-black clip). WCAG failures outlined their window. A reader of a Trace failure couldn't
find the flashing part from the still:
[issue 39](https://github.com/martinfrancois/seizurecheck/issues/39).

Fixed since: the still of a Trace failure outlines the Trace window with the most failing pixels at
its first reported failing frame
([Trace display focus](../reading-the-output.md#trace-display-focus),
[ADR 0253](../adr/0253-trace-focus-shows-the-first-reported-failing-frame.md)).

### 4. The count in a failure is a lower bound

Every failure on real footage read "at least 7 transitions in one second". On the strobe, the
research counted 18 to 25 transitions per second in the frame average. The JSON marked the value
as a lower bound, so this was the report doing what it says, but a reader learned nothing about how
far over the limit a video went.

Since [issue 33](https://github.com/martinfrancois/seizurecheck/issues/33), the transition-count
chart of the HTML report covers every reported frame, passing frames too. Since
[issue 431](https://github.com/martinfrancois/seizurecheck/issues/431), a failure gives its highest count,
and most counts are exact ([ADR 0532](../adr/0532-a-failure-reports-its-highest-count.md)). The few
that can still be higher are marked `lower_bound` in the JSON, and the HTML report labels them
"at least" ([The transition-count chart](../reading-the-output.md#the-transition-count-chart)).

### 5. Speed and memory

At 1920 by 1080, in either orientation, seizurecheck handled 9 to 14 frames per second on
2026-11-14; at 1280 by 534 about 20 to 39; at 4K about 2. A 10-minute 4K film at 24 frames per
second would have taken about two hours. Peak memory follows the frame size: on 2026-12-07 it was
1.6 to 1.8 GiB at 1920 by 1080, and 6.7 GiB at 4K on 2026-12-03, as
[ADR 0337](../adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)
gives. These numbers are the baseline for work on speed and memory.

### 6. Time ranges shorten the run

The command analysed the whole file. `tears_of_steel_720p.mov` took 595 s for 734 s of film, of
which 2.5 s are the ranges the research found. The DVIDS clip took 112.6 s for 359 s of video
where 1.2 s matter. [Issue 40](https://github.com/martinfrancois/seizurecheck/issues/40) asked for an
option, and `--from` and `--to` now give it. With the three long files in their ranges, four files
side by side, the whole run took 11 min 40 s on the branch that added them, against 34 min 0 s for
whole files one at a time on `main` at 613346f, though the machine was less loaded in the second
run ([ADR 0155](../adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md)). The 17
ranges of Tears of Steel took 94 s at most each. Both runs came before the pattern check, which
reads every pixel of every frame; with it, the run in ranges took 24 min 22 s. A range reports
the whole file's flash failures on its frames, see
[Results in time ranges](#results-in-time-ranges).

## Licences

The harmless clips' licences are in the media repository's manifest. For the footage that
flashes, each licence was read at its source on 2026-11-14 and is in `real-footage.toml` with the
page that states it.

Left out because the licence could not be confirmed:

- **Sparks** (Netflix). The open content page states CC BY 4.0 for all of Netflix's open content,
  but the README of the encodes says each title's licence is in its own directory, the Sparks
  licence file it names no longer exists, and Netflix's licence file for Meridian in the same
  place says CC BY-NC-ND 4.0. It would also have taken about two hours at 4K.
- **Cosmos Laundromat** (Blender Foundation, Netflix's encode). The Blender Studio licence page
  for it returns 404 now. The research also measured cuts in it, not flashes.

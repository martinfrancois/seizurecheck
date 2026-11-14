# Real footage

Until this page, psecheck had seen only generated frames and small decoder fixtures. This page
runs real video through the `psecheck` command: the 24 harmless clips of the public media
repository and five openly licensed files that flash. It lists what psecheck said, compares that
with what each clip is expected to get, and says what the footage shows about the analysis.

[real-footage.toml](real-footage.toml) lists the footage and the findings.
[real-footage-results.toml](real-footage-results.toml) pins what psecheck said about each clip.
[ADR 0130](../adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)
records why it works this way.

## Running it

`cargo xtask real-footage` keeps the files in the directory that `PSECHECK_FOOTAGE` names. Pick a
directory outside the checkout; the files take about 75 MB for the harmless clips and 600 MB for
the footage that flashes. Run it through `ci/run`, which mounts that directory in the container:

```sh
export PSECHECK_FOOTAGE=/path/to/footage
ci/run cargo xtask real-footage harmless            # the harmless clips, downloaded if missing
ci/run cargo xtask real-footage flashing            # the footage that flashes
ci/run cargo xtask real-footage sea-waves-pier.webm # one clip by name
ci/run cargo xtask real-footage --offline           # only what the directory holds
ci/run cargo xtask real-footage --whole-file        # every file whole, before a release
ci/run cargo xtask real-footage --jobs 2            # two files side by side instead of four
```

The task downloads the media repository's `manifest.json` at the pinned commit and takes each
clip's address and SHA3-256 digest from it. It downloads a missing file, refuses one whose digest
differs, builds the command in the release profile and runs `psecheck --json -` on up to four
files side by side; a file with frames larger than 1080p, or of a size the lists don't give, runs
alone, so that memory stays under about 6 GB. `--jobs N` changes the four, and on fewer than four
processors the default is one file per processor. The command without `--threads` analyses on one
thread per processor, so the task gives each command beside others `--threads` with an equal share
of the processors, the processors divided by the jobs and at least 1: 6 threads each for four
files on 24 processors. A file that runs alone gets every processor
([ADR 0128](../adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md)). The
thread count changes no result. The output and the results come in the order of the lists
whatever the number. Each line of its output says `checked` with the time and the verdicts,
`skipped` with the reason, `changed` for a verdict or analysis version that differs from the
results file, or `finding` for a difference from the expectation that no finding explains. It ends
with a count of checked, skipped and failed clips, and fails when anything changed or is
unexplained.

`ci/run` with `PSECHECK_FOOTAGE` set adds `cargo xtask real-footage --offline harmless` to the
checks. It downloads nothing. With the pattern check it took 31 minutes on a 24-core machine
shared with other work, at a load average of 15 to 20, one clip at a time. A run of every clip
with the pattern check, four files side by side and the long files in their time ranges, took
24 min 22 s on the same machine at a load average of 6 to 9.

### Time ranges

A long file that flashes names in `real-footage.toml` the time ranges to check, as `time_ranges`
with times as `psecheck --from` and `--to` take them. The task then runs psecheck once per range
instead of once on the whole file, and pins each result under the file's name followed by the
range, such as `tears_of_steel_720p.mov from 5:03 to 5:14`. A result under the file's name alone
comes from the whole file. The ranges hold every span where a rule set fails on the whole file and
every span this page discusses, each with at least 3 s on both sides, and some that pass.

A range's result is the result of a video holding only the frames psecheck read for it, from its
margin before to its margin after
([ADR 0153](../adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)). The whole
file can give another result in the same range, because the analysis remembers each pixel's last
direction of change for the whole file, and two ranges do differ today, see
[Results in time ranges](#results-in-time-ranges). The pins are there to show which clips change
when the analysis changes, and a range shows that as well as the whole file does. Don't widen a
range to make it agree with the whole file.

`--whole-file` checks every file whole and compares with the results of the whole files, which
stay pinned. Run it before a release, and when a change could move a failure into a part of a long
file that no range covers. When a whole-file run shows a new failing span, give it a range.
[ADR 0155](../adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md) records why.

### When the results change

A change to the analysis can move a verdict on real footage. The task then fails and prints each
change. Find out why the verdict moved, looking at the stills of the HTML report
(`psecheck --html report.html <file>`). If the change is right, record the new results and say in
the pull request which clips changed and why:

```sh
ci/run cargo xtask real-footage --record
ci/run cargo xtask real-footage --record --whole-file   # the whole-file results, before a release
```

A change that alters a verdict also raises that rule set's analysis version
([ADR 0032](../adr/0032-tool-version-and-analysis-version-per-standard.md)), so the recorded
version moves with it.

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
The command does not offer NHK/JBA yet
([issue 41](https://github.com/martinfrancois/psecheck/issues/41)), so it is not covered.

Every ISO verdict on this page is provisional, and Trace 2024 is a proposal, not a standard
([reading the output](../reading-the-output.md#provisional-verdicts-and-proposals)).

**Footage that flashes: no outside verdict.** Nobody has published a verdict for these files. The
results are observations, checked against the stills of the HTML report and against contact sheets
of the failing seconds: does psecheck report flashing where and when the frames show it?

**Every clip: a verdict.** A file that psecheck refuses is a finding.

Every difference is a `[[finding]]` in `real-footage.toml`. No threshold, interpretation or
expectation was changed to make a difference go away.

## How the frames were looked at

Flashing video can be a hazard to watch, so nobody played any of these files. The stills come from
the HTML reports, which never animate. For each failure, FFmpeg cut the failing second into a
contact sheet: every frame of the failing window side by side, cropped to the window the report
names, as one still image.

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
commit that offered the guideline; the tables below come from the earlier runs and have no NHK/JBA
column.

### Harmless clips

| Clip | ITU-R | Ofcom | ISO | WCAG | Trace 2024 |
| --- | --- | --- | --- | --- | --- |
| `tears-of-steel-bridge-daylight.mov` | pass | pass | pass | pass | pass |
| `tears-of-steel-street-pan.mov` | fail | fail | fail | fail | fail |
| `tears-of-steel-dark-interior.mov` | pass | pass | pass | fail | pass |
| `tears-of-steel-credits-crawl.mov` | fail | fail | fail | fail | pass |
| `sintel-cave-dark.mkv` | pass | pass | pass | pass | pass |
| `sintel-credits-slow-fade.mkv` | pass | pass | pass | pass | pass |
| `big-buck-bunny-meadow-1080p60.mp4` | pass | pass | pass | fail | fail |
| `big-buck-bunny-forest-2160p60.mp4` | pass | pass | pass | pass | fail |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | pass | pass | pass | fail | fail |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | pass | pass | pass | pass | pass |
| `cosmos-laundromat-4k-10bit.mp4` | pass | pass | pass | pass | pass |
| `lucy-spacecraft-portrait.mp4` | pass | pass | pass | pass | pass |
| `lucy-dinkinesh-approach-10fps.mp4` | pass | pass | pass | pass | pass |
| `dog-cart-1947-4x3.mpg` | no verdict | no verdict | no verdict | no verdict | no verdict |
| `car-park-portrait-25fps.mpg` | pass | pass | pass | fail | pass |
| `fence-line-prairie.webm` | pass | pass | pass | pass | pass |
| `sea-waves-pier.webm` | pass | pass | pass | fail | pass |
| `bird-720p.webm` | pass | pass | pass | pass | pass |
| `arctic-ice-graphics-50fps.webm` | pass | pass | pass | pass | pass |
| `iss-lab-interlaced-sd.mpg` | pass | pass | pass | pass | pass |
| `jwst-structure.gif` | pass | pass | pass | pass | pass |
| `bouncing-beach-ball.png` | pass | pass | pass | pass | pass |
| `simple-animated-clock.webp` | pass | pass | pass | pass | pass |
| `lucy-dinkinesh-approach.avif` | pass | pass | pass | pass | pass |

Of the 24 clips, 23 got a verdict. Under the broadcast rule sets 21 pass and 2 fail. Under WCAG 16
pass and 7 fail; under the Trace proposal 19 pass and 4 fail. 15 pass every rule set. Every fail
comes from motion, not from a flash (finding 1).

### Footage that flashes

| File | ITU-R | Ofcom | ISO | WCAG | Trace 2024 | Where psecheck reports it |
| --- | --- | --- | --- | --- | --- | --- |
| `Lightningblackout1.webm` | fail | fail | fail | fail | fail | 1.12 to 1.68 s, 74% to 78% of the frame |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | fail | fail | fail | fail | fail | 6.43 to 10.83 s, 77% to 80% of the frame; WCAG and Trace also later |
| `DOD_100849516-720x406-800k.mp4` | pass | pass | pass | fail | fail | 151.68 to 152.25 s, WCAG and Trace only |
| `Lightningstorm01.webm` | fail | fail | fail | fail | fail | 65.47 to 65.82 s and 194.32 to 194.81 s, 52% to 90% of the frame |
| `tears_of_steel_720p.mov` | fail | fail | fail | fail | fail | 11 spans under ITU-R, Ofcom and ISO, among them 308.5 to 309.0 s and 492.0 to 494.0 s |

What is on screen, from the stills and contact sheets:

- `Lightningblackout1.webm`: four lightning flashes light the whole sky between 0.6 and 1.2 s.
  psecheck fails every rule set when the seventh transition arrives at 1.12 s, which matches the
  research's frame-average measurement (flashes at 0.64, 0.78, 0.99 and 1.13 s). The second burst at
  9.8 to 10.4 s has three flashes, six transitions, which no rule set counts as a fail.
- `Arm-Stroboscope_RaumZeitPiraten.mp4`: a strobe lights spinning discs from 6.2 to 10.2 s, the
  whole frame alternating every one to three frames. The broadcast rule sets fail at 6.43 to 10.83 s
  over 77% to 80% of the frame. WCAG fails already at 0.9 s, where the strobe's LEDs blink on the
  circuit board: a small light, but more than a quarter of the WCAG window, which is the rule
  working as written. From 18.9 s, a green-lit disc under the strobe fills the WCAG window and fails
  WCAG and the Trace proposal, but covers too little of the frame for the broadcast rule sets.
- `DOD_100849516-720x406-800k.mp4`: a night-vision shot of a soldier firing. Between 151.3 and 151.7
  s three muzzle flashes light the whole frame green. That is three flashes, six transitions, which
  the broadcast rule sets allow; the next transition falls in a small part of the frame only, enough
  for the WCAG window and the Trace proposal at 151.7 s. This matches the frames.
- `Lightningstorm01.webm`: lightning lights the whole sky several times in under a second at 65.5 s
  and at 194.3 s, with the bands of a rolling shutter. The fails match.
- `tears_of_steel_720p.mov`, the whole 734 s film: the broadcast rule sets fail in 11 spans. Two are
  the ranges the research found. At 308.5 to 309.0 s a robot's blue hologram flickers every two
  frames over 33% to 36% of the frame; at 492.0 to 494.0 s rifle fire lights the church, over 72% to
  77% of the frame. Both match the frames. At 48.3 s, over 26% to 30% of the frame, the camera moves
  past glowing holographic panels; the contact sheet does not settle whether the panels flicker or
  only move. Three spans are motion (finding 1): the two between 272.3 and 284.0 s are the street
  pan that the harmless clip `tears-of-steel-street-pan.mov` was cut from, and 656.1 to 694.8 s is
  the end credits crawl. The five remaining spans, between 465.5 and 473.6 s and between 496.0 and
  500.4 s, are fast fight scenes with robots, debris and gunfire; the contact sheets show fast
  motion over most of the frame and don't tell how much of the fail is flashing and how much is
  motion. A motion interpretation (issue #37) is what would separate the two. WCAG fails in 49 spans
  and the Trace proposal in 25, many of them in the same scenes.

In every file, psecheck reports flashing where the frames show it, at the time they show it. Where
it reports more, the cause is motion (finding 1), or, for six spans of Tears of Steel, something
the stills can't settle.

### Results in time ranges

The results above come from whole files. A run without `--whole-file` checks the three long files
that flash in their time ranges instead, 23 ranges in all, and `Lightningblackout1.webm` and
`Arm-Stroboscope_RaumZeitPiraten.mp4` whole: the first is 15 s long, and the second fails almost
throughout its 47 s, so its ranges would cover the whole file. The ranges were compared with the
whole files on the branch that added them, failure by failure:

| File | Ranges | Same failures as the whole file | Where the range finds more |
| --- | --- | --- | --- |
| `DOD_100849516-720x406-800k.mp4` | 3 | 1:00 to 1:10, 2:21 to 2:36 | 3:04 to 3:11: WCAG fails at 187.05 to 187.42 s on 4,975 pixels, where the whole file passes WCAG; the Trace failure there covers 5,410 pixels instead of 3,079 |
| `Lightningstorm01.webm` | 3 | 0:59 to 1:13, 2:00 to 2:10 | 3:11 to 3:18: the failures at 194.32 to 194.81 s cover up to 1.3% more pixels under ITU-R, Ofcom, ISO and Trace |
| `tears_of_steel_720p.mov` | 17 | 0:08 to 0:17, 3:27 to 3:35, 11:50 to 11:57 | the other 14: a larger area for at least one failure, up to 151,056 pixels instead of 105,885 for the Trace failure on the hologram at 308.4 s; in five ranges a failure starts one frame earlier, and in one a WCAG failure ends one frame later |

Every verdict is the same as the whole file's, except WCAG in DOD 3:04 to 3:11. Both are pinned:
the whole file fails WCAG for the flashes at 151.7 s, and the range fails it for 187.05 s. In
none of the ranges is a failure of the whole file missing, shorter or smaller.

The cause is the direction each pixel's last change took. The analysis keeps it for the whole
file, so in the whole file a change can continue a run that began long before, and does not count
again. A range starts without it, from its margin before, and counts that change as a new run.
Starting earlier removes the difference: DOD from 3:00 instead of 3:04, and Lightningstorm from
2:30 instead of 3:11, give the whole file's failures, while Lightningstorm from 3:05 still finds
more. That a range finds more and never less is what these comparisons show for today's analysis,
not a promise. [Issue 66](https://github.com/martinfrancois/psecheck/issues/66) asks whether the
direction should expire.

After the pattern check merged, the ranges' reports were made again: their failures and warnings
did not change, and none holds a pattern failure or warning. DOD and Lightningstorm, analysed whole
again, hold none either and give the same differences.

Once the command offered the NHK/JBA guideline, a run of all six rule sets read 4.066 s before
each range, the margin of its relaxed tier, instead of 1.101 s. With the extended-flashing warning
it reads about 6.081 s, the margin ISO 9241-391 needs for the five seconds of the warning's span
([ADR 0149](../adr/0149-extended-flashing-is-timed-on-whole-frames.md)), and no verdict of a range
or a whole file moved with it. DOD 3:04 to 3:11 then starts at 2:57.91, and WCAG passes there as it
does on the whole file; WCAG alone still reads from 3:02.91 and fails. The table above comes from
the 1.101 s margin. The NHK/JBA verdict of each range is the ITU-R BT.1702-3 verdict, except
Lightningstorm 2:00 to 2:10: NHK/JBA fails it on scene changes from 2:04.98 to 2:05.75 over 96.2%
of the frame, a limit ITU-R BT.1702-3 doesn't have, and the whole file fails NHK/JBA in the same
span.

### Time and peak memory

Measured around each run: the wall time of the command and the peak resident memory of its
process, read with `getrusage`. "Frames per second" is the clip's frame count divided by the
time. For the animated images psecheck also analyses the loop for 5 s past the end
([ADR 0078](../adr/0078-animated-images-are-analysed-as-loops.md)), so it handles more frames than
the count says.

| Clip | Size | Frame rate | Frames | Seconds | Frames per second | Peak MiB |
| --- | --- | --- | --- | --- | --- | --- |
| `tears-of-steel-bridge-daylight.mov` | 1280x534 | 24 | 193 | 6.2 | 31 | 296 |
| `tears-of-steel-street-pan.mov` | 1280x534 | 24 | 193 | 7.3 | 26 | 297 |
| `tears-of-steel-dark-interior.mov` | 1280x534 | 24 | 193 | 4.9 | 39 | 297 |
| `tears-of-steel-credits-crawl.mov` | 1280x534 | 24 | 193 | 9.8 | 20 | 301 |
| `sintel-cave-dark.mkv` | 1280x544 | 24 | 194 | 7.2 | 27 | 318 |
| `sintel-credits-slow-fade.mkv` | 1280x544 | 24 | 194 | 6.3 | 31 | 318 |
| `big-buck-bunny-meadow-1080p60.mp4` | 1920x1080 | 60 | 482 | 49.3 | 10 | 942 |
| `big-buck-bunny-forest-2160p60.mp4` | 3840x2160 | 60 | 386 | 156.4 | 2 | 3689 |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 1920x1080 | 30 | 242 | 20.2 | 12 | 870 |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 1920x1080 | 30 | 242 | 17.8 | 14 | 864 |
| `cosmos-laundromat-4k-10bit.mp4` | 4096x2160 | 24 | 204 | 90.9 | 2 | 3795 |
| `lucy-spacecraft-portrait.mp4` | 1080x1920 | 30 | 241 | 27.6 | 9 | 872 |
| `lucy-dinkinesh-approach-10fps.mp4` | 1600x700 | 10 | 98 | 2.8 | 36 | 455 |
| `dog-cart-1947-4x3.mpg` | 352x240 | 30000/1001 | 127 | 0.3 | none, refused | 41 |
| `car-park-portrait-25fps.mpg` | 720x1280 | 25 | 130 | 6.5 | 20 | 346 |
| `fence-line-prairie.webm` | 1920x1080 | 30000/1001 | 180 | 13.6 | 13 | 816 |
| `sea-waves-pier.webm` | 1920x1080 | 30 | 179 | 15.8 | 11 | 814 |
| `bird-720p.webm` | 1280x720 | 30000/1001 | 255 | 10.7 | 24 | 369 |
| `arctic-ice-graphics-50fps.webm` | 1280x720 | 50 | 400 | 9.9 | 40 | 397 |
| `iss-lab-interlaced-sd.mpg` | 720x512 | 30000/1001 | 120 | 2.6 | 45 | 145 |
| `jwst-structure.gif` | 500x332 | 4 | 40 | 0.5 | 80 | 56 |
| `bouncing-beach-ball.png` | 100x100 | 40/3 | 20 | 0.05 | 400 | 12 |
| `simple-animated-clock.webp` | 211x211 | 25 | 287 | 0.6 | 495 | 25 |
| `lucy-dinkinesh-approach.avif` | 1600x700 | 10 | 80 | 3.5 | 23 | 448 |
| `Lightningblackout1.webm` | 720x1280 | 57/4 | 213 | 7.8 | 27 | 352 |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | 1920x1080 | 30 | 1423 | 128.0 | 11 | 866 |
| `DOD_100849516-720x406-800k.mp4` | 720x406 | 30000/1001 | 10753 | 112.6 | 95 | 148 |
| `Lightningstorm01.webm` | 1280x720 | 57/4 | 2833 | 98.5 | 29 | 359 |
| `tears_of_steel_720p.mov` | 1280x534 | 24 | 17620 | 595.4 | 30 | 309 |

The 24 harmless clips took 471 s together, 247 s of it for the two clips at 4K.

## Findings

The numbered findings below are what the runs showed. The footage findings in
`real-footage.toml`, one per clip and rule set, point to findings 1 and 2.

### 1. Motion counts as flashing

Eight of the 24 harmless clips fail at least one rule set, and none of them flashes. Two fail the
broadcast rule sets:

- `tears-of-steel-credits-crawl.mov`: dense columns of small white text scroll up over a dark
  background. ITU-R fails from 0.92 s over 34.9% of the frame; Ofcom and ISO from 0.83 s over
  37.8%; WCAG over 47.8% of its window. Each pixel in a column of text sees strokes pass several
  times a second.
- `tears-of-steel-street-pan.mov`: the camera follows a man walking past railings, windows and
  brick facades. Ofcom and ISO fail from 7.71 s over 31.9% of the frame, ITU-R from 7.96 s over
  26.6%, the Trace proposal from 7.5 s, WCAG from 6.96 s over 81% of its window.

Six fail WCAG or the Trace proposal only: a butterfly beating its wings in front of the rabbit
(`big-buck-bunny-meadow-1080p60.mp4`, WCAG 43.4% of the window), a bow and arrow moving through a
close-up (`big-buck-bunny-fade-to-black-1080p30.mp4`, WCAG 29.3%; the fade to black itself
passes), a swinging branch in the forest (`big-buck-bunny-forest-2160p60.mp4`, Trace 1.1% of the
frame), a handheld pan past a white car (`car-park-portrait-25fps.mpg`, WCAG up to 65.4%), a pan
past a ferris wheel over waves (`sea-waves-pier.webm`, WCAG 32.7%) and a pan across lamp rigs in
the dark (`tears-of-steel-dark-interior.mov`, WCAG 43.7%).

Every one of these failures reports at least 7 transitions in one second, where more than 6
fails. The cause is the per-pixel reading of
[ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md): an edge that moves
back and forth across a pixel, or a line of text that passes it, gives that pixel opposing
changes over the critical difference, the same as a flash would. ITU-R BT.1702-3 Annex 3 names
motion estimation and compensation as a step of the measurement; psecheck has none. The research
listed motion as a gap with no published method, to be settled by step 2 of the four-step
procedure ([ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)) with harmless
footage. These clips are the first of that footage.

What each fail is, judged from the frames and the numbers above:

| Clip | Rule sets | Judgement |
| --- | --- | --- |
| `tears-of-steel-credits-crawl.mov` | ITU-R, Ofcom, ISO (provisional) | Defect: a false alarm. Text that scrolls is not a flash, and ITU-R BT.1702-3 puts motion compensation in the measurement to stop exactly this. |
| `tears-of-steel-street-pan.mov` | ITU-R, Ofcom, ISO (provisional) | Defect: a false alarm, for the same reason, from a tracking shot. |
| `tears-of-steel-credits-crawl.mov`, `tears-of-steel-street-pan.mov` | WCAG, and Trace for the pan | The rule working as written, as psecheck reads it. |
| The six clips that fail only WCAG or Trace | WCAG, Trace | The rule working as written, as psecheck reads it. |

"As written" means this. WCAG 2.3.1 defines a flash by opposing changes in relative luminance over
an area and says nothing about motion. The paper that publishes the Trace proposal states that "no
specific, actionable guidance" exists on motion compensation; it quotes Binnie on motion such as
"running feet, trains passing, … fast pans", but sets no rule for it, so the proposal as written
counts a fast pan like any other change. In each of these clips the pixels psecheck counts do go
lighter and darker by more than the limits, more than three times in a second, over more than the
area the rule set allows. Nothing in the counting is wrong. Whether a beating wing or a passing car
should count is a question for the interpretation, not a bug in the code. None of these clips looks
like a flash to a viewer, so the expectation stays a pass, and each fail stays a footage finding
until issue 37 settles it. A fix changes verdicts, so nothing here changes the analysis; the
question is [issue 37](https://github.com/martinfrancois/psecheck/issues/37).

### 2. The decoder refuses an MPEG-1 clip that FFmpeg plays

psecheck gives no verdict for `dog-cart-1947-4x3.mpg` and says the file is damaged at frame 56:
the MPEG-1 decoder found 2598 bits left over at the end of the slice in the last macroblock row.
FFmpeg 8.1.2 decodes all 127 frames without a message unless `-err_detect bitstream` is set,
which psecheck sets ([ADR 0080](../adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md)); with
it, FFmpeg conceals that slice and marks the frame corrupt. The refusal follows the rule as
written. Whether the bits are damage or encoder padding is open:
[issue 38](https://github.com/martinfrancois/psecheck/issues/38).

Every other file decoded, including the animated WebP that the media repository's own FFmpeg
8.1.2 can't decode, the interlaced MPEG-2 4:2:2 clip, the 10-bit AV1 clip without colour tags and
the animated AVIF.

### 3. The report doesn't show where a Trace failure is

A failure under the Trace proposal names the whole frame as its region, and the HTML report
outlines the whole frame, although the pixels over the limit can be 0.007% of it (143 pixels on
the fade-to-black clip). WCAG failures outline their window. A reader of a Trace failure can't
find the flashing part from the still:
[issue 39](https://github.com/martinfrancois/psecheck/issues/39).

### 4. The count in a failure is a lower bound

Every failure on real footage reads "at least 7 transitions in one second". On the strobe, the
research counted 18 to 25 transitions per second in the frame average. The JSON marks the value
as a lower bound, so this is the report doing what it says, but a reader learns nothing about how
far over the limit a video went. [Issue #33](https://github.com/martinfrancois/psecheck/issues/33)
covers the counts below the limit; the counts above it are part of the same question.

### 5. Speed and memory

At 1920 by 1080, in either orientation, psecheck handles 9 to 14 frames per second; at 1280 by
534 about 20 to 39; at 4K about 2. Peak memory follows the frame size: about 300 MiB at 1280 by
534, 814 to 942 MiB at 1920 by 1080, and 3.6 to 3.7 GiB at 4K. A 10-minute 4K film at 24 frames
per second would take about two hours today. These numbers are the baseline for work on speed.

### 6. Time ranges shorten the run

The command analysed the whole file. `tears_of_steel_720p.mov` took 595 s for 734 s of film, of
which 2.5 s are the ranges the research found. The DVIDS clip took 112.6 s for 359 s of video
where 1.2 s matter. [Issue 40](https://github.com/martinfrancois/psecheck/issues/40) asked for an
option, and `--from` and `--to` now give it. With the three long files in their ranges, four files
side by side, the whole run took 11 min 40 s on the branch that added them, against 34 min 0 s for
whole files one at a time on `main` at 613346f, though the machine was less loaded in the second
run ([ADR 0155](../adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md)). The 17
ranges of Tears of Steel took 94 s at most each. Both runs came before the pattern check, which
reads every pixel of every frame; with it, the run in ranges took 24 min 22 s. A range can find
more than the whole file in the same span, see [Results in time ranges](#results-in-time-ranges).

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

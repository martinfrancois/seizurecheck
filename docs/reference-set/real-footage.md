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
```

The task downloads the media repository's `manifest.json` at the pinned commit and takes each
clip's address and SHA3-256 digest from it. It downloads a missing file, refuses one whose digest
differs, builds the command in the release profile and runs `psecheck --json -` on one clip at a
time. Each line of its output says `checked` with the time and the verdicts, `skipped` with the
reason, `changed` for a verdict or analysis version that differs from the results file, or
`finding` for a difference from the expectation that no finding explains. It ends with a count
of checked, skipped and failed clips, and fails when anything changed or is unexplained.

`ci/run` with `PSECHECK_FOOTAGE` set adds `cargo xtask real-footage --offline harmless` to the
checks. That takes about 8 minutes and downloads nothing.

### When the results change

A change to the analysis can move a verdict on real footage. The task then fails and prints each
change. Find out why the verdict moved, looking at the stills of the HTML report
(`psecheck --html report.html <file>`). If the change is right, record the new results and say in
the pull request which clips changed and why:

```sh
ci/run cargo xtask real-footage --record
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

The verdicts and the places below were recorded again with the motion test and the join
([ADR 0140](../adr/0140-balanced-motion-is-not-counted.md),
[ADR 0141](../adr/0141-a-flashing-patch-takes-the-pixels-that-moved-with-it.md)), at analysis
version 4 for ITU-R, Ofcom and ISO and 3 for WCAG 2.3.1 and the Trace 2024 proposal. The
[motion prototype](../research/motion-prototype.md) has the areas before and after for every
clip. The times and the peak memory further down are those of the first runs.

### Harmless clips

| Clip | ITU-R | Ofcom | ISO | WCAG | Trace 2024 |
| --- | --- | --- | --- | --- | --- |
| `tears-of-steel-bridge-daylight.mov` | pass | pass | pass | pass | pass |
| `tears-of-steel-street-pan.mov` | pass | pass | pass | fail | fail |
| `tears-of-steel-dark-interior.mov` | pass | pass | pass | fail | pass |
| `tears-of-steel-credits-crawl.mov` | pass | pass | pass | pass | pass |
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
| `car-park-portrait-25fps.mpg` | pass | pass | pass | pass | pass |
| `fence-line-prairie.webm` | pass | pass | pass | pass | pass |
| `sea-waves-pier.webm` | pass | pass | pass | pass | pass |
| `bird-720p.webm` | pass | pass | pass | pass | pass |
| `arctic-ice-graphics-50fps.webm` | pass | pass | pass | pass | pass |
| `iss-lab-interlaced-sd.mpg` | pass | pass | pass | pass | pass |
| `jwst-structure.gif` | pass | pass | pass | pass | pass |
| `bouncing-beach-ball.png` | pass | pass | pass | pass | pass |
| `simple-animated-clock.webp` | pass | pass | pass | pass | pass |
| `lucy-dinkinesh-approach.avif` | pass | pass | pass | pass | pass |

Of the 24 clips, 23 got a verdict. Under the broadcast rule sets all 23 pass, where 2 failed
before the motion test. Under WCAG 19 pass and 4 fail, where 7 failed. Under the Trace proposal
19 pass and 4 fail, as before. 18 pass every rule set. Every fail comes from motion, not from a
flash (finding 1).

### Footage that flashes

| File | ITU-R | Ofcom | ISO | WCAG | Trace 2024 | Where psecheck reports it |
| --- | --- | --- | --- | --- | --- | --- |
| `Lightningblackout1.webm` | fail | fail | fail | fail | fail | 1.12 to 1.68 s, 82% to 85% of the frame |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | fail | fail | fail | fail | fail | 6.43 to 12.90 s, 90% to 92% of the frame, and 23.07 to 26.90 s, 28% to 29%; WCAG and Trace also earlier and later |
| `DOD_100849516-720x406-800k.mp4` | pass | pass | pass | fail | fail | 151.68 to 152.25 s, WCAG and Trace only; WCAG also at 187.05 and 211.98 s |
| `Lightningstorm01.webm` | fail | fail | fail | fail | fail | 65.47 to 66.04 s and 194.32 to 194.81 s, 66% to 97% of the frame |
| `tears_of_steel_720p.mov` | fail | fail | fail | fail | fail | 6 spans under ITU-R and 9 under Ofcom and ISO, among them 308.4 to 309.0 s and 491.9 to 494.0 s |

What is on screen, from the stills and contact sheets:

- `Lightningblackout1.webm`: four lightning flashes light the whole sky between 0.6 and 1.2 s.
  psecheck fails every rule set when the seventh transition arrives at 1.12 s, which matches the
  research's frame-average measurement (flashes at 0.64, 0.78, 0.99 and 1.13 s). The second burst at
  9.8 to 10.4 s has three flashes, six transitions, which no rule set counts as a fail.
- `Arm-Stroboscope_RaumZeitPiraten.mp4`: a strobe lights spinning discs from 6.2 to 10.2 s, the
  whole frame alternating every one to three frames. The broadcast rule sets fail at 6.43 to 12.90 s
  over 90% to 92% of the frame. WCAG fails already at 0.7 s, where the strobe's LEDs blink on the
  circuit board: a small light, but more than a quarter of the WCAG window, which is the rule
  working as written. From 18.6 s, a green-lit disc under the strobe fills the WCAG window and fails
  WCAG and the Trace proposal. From 23.1 to 26.9 s the strobe is lit in every other frame over 28%
  to 29% of the frame, which the broadcast rule sets fail too. At 41.9 to 42.8 s it lights a hand
  and a keyboard in some frames: 25.7% of the frame under Ofcom and ISO, which fail it, and 24.1%
  under ITU-R, which passes it.
- `DOD_100849516-720x406-800k.mp4`: a night-vision shot of a soldier firing. Between 151.3 and 151.7
  s three muzzle flashes light the whole frame green. That is three flashes, six transitions, which
  the broadcast rule sets allow; the next transition falls in a small part of the frame only, enough
  for the WCAG window and the Trace proposal at 151.7 s. This matches the frames. WCAG also fails
  at 187.05 s, where shots brighten the sky in its window, and at 211.98 s, where two flares
  flicker. The largest area under the broadcast rule sets is 19.4% of the frame.
- `Lightningstorm01.webm`: lightning lights the whole sky several times in under a second at 65.5 s
  and at 194.3 s, with the bands of a rolling shutter. The fails match.
- `tears_of_steel_720p.mov`, the whole 734 s film: ITU-R fails in 6 spans, Ofcom and ISO in 9. Two
  are the ranges the research found. At 308.4 to 309.0 s a robot's blue hologram flickers every two
  frames over 51% to 52% of the frame; at 491.9 to 494.0 s rifle fire lights the church, over 78% to
  84% of the frame. Both match the frames. Two spans between 273.2 and 279.9 s are the fastest part
  of the tracking shot that the harmless clip `tears-of-steel-street-pan.mov` was cut from: motion
  with no flash, over 37% to 39% of the frame (finding 1). Two spans between 465.5 and 473.6 s are
  fight scenes in which robots as large as the frame cover and uncover a bright background under a
  shaking camera, over 47% to 92% of the frame; no light source flashes there, and the frames don't
  settle whether that is a hazard. Under Ofcom and ISO three short spans between 495.0 and 497.9 s
  fail over 26% to 30% of the frame: a fight with thin beams and sparks, and a man who climbs a
  rope past organ pipes, which is motion. ITU-R passes both with 24.6% and 24.9%. The camera move
  past glowing panels at 48.3 s, the end of the tracking shot at 283.5 s, the span at 500.3 s and
  the end credits crawl, which failed before the motion test, pass. WCAG fails in 38 spans and
  the Trace proposal in 25, many of them in the same scenes.

In every file, psecheck reports flashing where the frames show it, at the time they show it. Where
it reports more, the cause is fast motion of large things (finding 1).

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

### 1. Fast motion of large things counts as flashing

Before the motion test, eight of the 24 harmless clips failed at least one rule set, and none of
them flashes. Two failed the broadcast rule sets: scrolling credits and a tracking shot
([issue 37](https://github.com/martinfrancois/psecheck/issues/37)). The cause was the per-pixel
reading of [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md): an edge
that moves across a pixel gives it opposing changes over the critical difference, the same as a
flash would.

The motion test of [ADR 0140](../adr/0140-balanced-motion-is-not-counted.md) drops transitions that
balance inside a box of 128 pixels at 1920 by 1080. With it no harmless clip fails a broadcast
rule set, and the largest area under Ofcom is 11.9% of the frame where it was 37.8%. Three clips
that failed WCAG pass: the credits crawl, the pan past a white car and the pan past a ferris
wheel.

Five clips still fail WCAG or the Trace proposal, and none of them flashes:

- `tears-of-steel-street-pan.mov`: railings, a white bicycle and door frames pass through WCAG's
  window while the camera follows a man. WCAG fails from 7.33 s over 57.8% of its window (81.0%
  before), the Trace proposal from 7.92 s over 352 pixels.
- `tears-of-steel-dark-interior.mov`: dark outlines of lamp rigs pass a pale wall. WCAG fails at
  2.38 s over 35.0% of its window (43.7% before).
- `big-buck-bunny-fade-to-black-1080p30.mp4`: a bow and arrow move through a close-up. WCAG fails
  at 3.83 s over 28.2% of its window, the Trace proposal over 143 and 276 pixels. The fade to
  black itself passes.
- `big-buck-bunny-meadow-1080p60.mp4`: a butterfly beats its wings in front of the rabbit. WCAG
  fails at 1.63 s over 25.6% of its window, 0.6 points over the limit (43.4% before), the Trace
  proposal over up to 0.4% of the frame.
- `big-buck-bunny-forest-2160p60.mp4`: a swinging branch and a bird. The Trace proposal fails at
  2.32 s over 0.4% of the frame (1.1% before).

In each of these the thing that moves is larger than the motion box, so its edge leaves one
direction in the box and the transitions stay. The same holds for the tracking shot in the whole
film, which still fails the broadcast rule sets.

| Clip | Rule sets | Judgement |
| --- | --- | --- |
| `tears_of_steel_720p.mov`, 273.2 to 279.9 s | ITU-R, Ofcom, ISO (provisional) | Defect: a false alarm from a tracking shot. Two settings that pass it were measured and not adopted, because they leave a real flash 1.1 to 2.8 points over its limit. |
| The five clips above | WCAG, Trace | The rule working as written, as psecheck reads it. |

"As written" means this. WCAG 2.3.1 defines a flash by opposing changes in relative luminance over
an area and says nothing about motion. The paper that publishes the Trace proposal states that "no
specific, actionable guidance" exists on motion compensation; it quotes Binnie on motion such as
"running feet, trains passing, … fast pans", but sets no rule for it. In each of these clips the
pixels psecheck counts do go lighter and darker by more than the limits, more than three times in a
second, over more than the area the rule set allows. None of these clips looks like a flash to a
viewer, so the expectation stays a pass, and each fail stays a footage finding.
[Issue 64](https://github.com/martinfrancois/psecheck/issues/64) follows them up.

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

### 6. A time range would save most of the time on long files

The command analyses the whole file. `tears_of_steel_720p.mov` took 595 s for 734 s of film, of
which 2.5 s are the ranges the research found. The DVIDS clip took 112.6 s for 359 s of video
where 1.2 s matter. [Issue 40](https://github.com/martinfrancois/psecheck/issues/40) proposes an
option for it.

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

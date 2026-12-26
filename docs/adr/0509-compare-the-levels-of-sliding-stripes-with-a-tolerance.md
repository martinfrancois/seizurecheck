---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Compare the levels of sliding stripes with a tolerance

## Context and Problem Statement

[ADR 0455](0455-count-a-displayed-pulse-during-a-pan.md) counts the pulse of stripes that slide by
more than two samples a frame when the neighbouring stripes have the same level. It looked for them
two stripe widths away, which is one light and dark pair only where both are equally wide, and it
asked for exactly equal luminance. [Issue 1077](https://github.com/martinfrancois/seizurecheck/issues/1077)
shows the result: pulsing stripes on 30.6% of the frame fail in place and pass all rule sets when
they slide three pixels a frame, if they are 7 of 20 pixels wide, if widths of 10 and 9 pixels take
turns, or if the video is H.264 at CRF 18.

Which stripes are neighbours, and how much may their levels differ?

## Decision Drivers

* The same pulse must give the same verdict in place and while it slides, also in encoded video.
* A pan over steady stripes of different levels must pass. At 23 pixels a frame over a period of 20
  it shows the same path as a slide of three, on which the level goes up and down.
* A tolerance needs a reason that does not come from the clips it is meant to catch.
* The work for a pixel must not grow with the width of its stripe.

## Considered Options

* Half the critical difference, and no stripe in view with the earlier level
* Half the critical difference alone
* A tolerance per frame that a steady pan can't add up to a pulse
* A fixed number of code values

## Decision Outcome

Chosen option: "Half the critical difference, and no stripe in view with the earlier level",
because it keeps the pulse in every encoded clip tried except the weakest, and fails three of the
570 random pans that passed before.

The neighbours are found by the edges the scan has measured: from the end of the stripe across the
next one to the next of the same polarity. The stripe in the frame before is the nearest one of the
same polarity, less than half a period away, whose width differs by at most one sample.
Compression moves an edge by that much. Each level is the mean of up to eight samples inside the
stripe. Single samples do not work: at CRF 23 the samples inside one stripe differ by up to
37 cd/m2.

Two levels agree when they differ by less than half the critical difference, which is less than
10 cd/m2 in SDR. The rules count a change from a whole critical difference on. If each of two
stripes is within half of it, neither can be on the far side of a step.

ITU-R, Ofcom and ISO count a change in SDR only where the darker level is below 160 cd/m2. The
comparison of stripes leaves that limit out, because it asks which stripes belong together and not
whether a change counts. So all rule sets find the same neighbours. They have to, because NHK/JBA
follows the detector of ITU-R until the video has a change that only NHK/JBA counts.

The tolerance alone lets small differences add up. Where steady stripes differ by 8 cd/m2 from one
to the next, a pan shows a path that climbs by 20 cd/m2 in three frames and falls again. The
picture tells the two apart. In a pan the stripe that had the earlier level is still in view a few
stripes away. In a pulse all stripes have left that level. So a step back does not count while one
of the 15 nearest stripes on a side differs from the current one by the critical difference toward
the earlier level. Fifteen stripes are half of the 30 frames that 0.5 s has at 60 frames a second,
for a pan of about one period a frame. The test is left out for one step that ADR 0455 counted
already: the step comes in the frame of a larger move, both neighbours have exactly the level of
the stripe, and the stripes are as wide as their gaps. For stripes of other widths leaving it out
was tried too. It failed 27 of 430 pans over steady stripes in groups of equal ones that pass
without the change, all from about two periods a frame on.

A pan rarely moves by whole samples. At 22.2 pixels a frame the path moves by two samples in most
frames and by three in the others, so a whole way up or down can have moves of two only. One larger
move marks the track, also a track that starts with this move. The mark stays until the track starts
again, or until its level steps in a frame in which both ends of the stripe stay where they were. It
has to be both ends to the sample. Four weaker forms were tried: dropping the mark at every step,
dropping it where the ends moved by up to one sample, starting a track without it, and setting none
where both neighbours have exactly the same level. Each failed pans that pass without the change.
The mark takes a bit of the frame number that no video reaches, so a track still costs 8 bytes a
pixel.

### Consequences

* Good, because narrow stripes, stripes of two widths and encoded stripes keep their pulse.
* Good, because a stripe can slide by up to half a period. Before, more than half of it had to
  stay in place.
* Bad, because a pulse beside steady stripes of the earlier level can be missed within 15 stripes
  of them. Before, encoded stripes were missed everywhere.
* Bad, because stripes below seven samples are still followed only up to a shift of two. The level
  of a narrow stripe changes with where its soft edges fall between the samples.
* Bad, because neighbours that pulse in opposite phase still do not agree.
* Neutral, because a pan over steady stripes in groups of equal ones can still show a pulse from
  about two periods a frame on, where the stripes are as wide as their gaps. The next stripes have
  the same level there, and the path skips from group to group. ADR 0455 counts such a picture as a
  displayed pulse, and this stays as it was.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --test pattern pulse::`. The `issue_1077_` tests hold
the pulses that must fail and the pans that must pass.

## Pros and Cons of the Options

### Half the critical difference, and no stripe in view with the earlier level

The tolerance decides which stripe is followed, and the second test decides whether its step back
counts.

* Good, because the two mistakes are kept apart: noise is a small difference between neighbours, a
  pan is a whole step between stripes that are in view together.
* Bad, because a step back needs a look at up to 30 stripes. It runs only for stripes that slide
  by more than two samples at some time and then step back.

### Half the critical difference alone

Follow the stripe when both neighbours agree, and count every step back.

* Good, because it is shorter.
* Bad, because steady stripes of ten levels, 5 code values apart, fail at 23 pixels a frame and 15
  frames a second. They pass without the change.

### A tolerance per frame that a steady pan can't add up to a pulse

A path that goes up and down by the critical difference within the window has a frame in which it
changes by at least twice that over the frames of the window. Below this value no steady pan can
give a pulse.

* Good, because it can be proven for a pan of one period a frame.
* Bad, because it is 5.7 cd/m2 at 15 frames a second, 3.3 at 25 and 1.3 at 60. One code value near
  white is 1.9 cd/m2, so an encoded pulse would be lost.

### A fixed number of code values

Allow as many code values as encoders were seen to add.

* Good, because it follows the measurement directly.
* Bad, because the number holds for the clips measured, and one code value is a different step in
  each colour description.

## More Information

The spread of the levels was measured on the light stripes of the issue's pulsing clip, 1920 by 272
pixels, 42 frames, 10 of 20 and 7 of 20 pixels wide, encoded with x264 by FFmpeg 8 as 8-bit 4:2:0.
The values are differences in cd/m2 between the means of neighbouring light stripes. "Pan" is the
control of ADR 0455 at 23 pixels a frame, whose stripes differ on purpose.

| CRF | Pulse, half | Pulse, 99% | Pulse, largest | Pan, half |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.0 and 0.3 | 1.5 and 2.4 | 3.2 and 3.9 | 20.7 |
| 18 | 0.7 and 0.8 | 4.5 and 5.6 | 6.4 and 9.7 | 20.5 |
| 23 | 1.0 and 1.6 | 6.3 and 9.9 | 11.3 and 17.6 | 19.4 |

The rule was tried on 293 generated clips of 30 frames, at 15, 25 and 30 frames a second, without
loss and in H.264 (CRF 8, 18 and 23), HEVC (CRF 23) and MPEG-2. In 99 of them stripes on 30.6% of
the frame pulse while they slide by two to seven pixels a frame. 19 of these failed before the
change. All 99 fail with it, two of them only under ITU-R and NHK/JBA.

The other 194 show pans over steady stripes of equal, stepped and random levels, soft edges, sine
waves, a single step, a pulse on half of the patch or neighbours in opposite phase. None of them
changes its verdict. Six of those fail with and without the change, because stripes that drift by
4.5 pixels a frame count as changing by themselves.

Another 1,499 clips show pans at random speeds from 2 to 70 pixels a frame over steady stripes, at
15 to 60 frames a second, 233 of them in H.264. 927 fail with and without the change, because so
fast a drift counts as changing by itself. Of the 570 that passed, three fail one rule set with the
change, with 25.6% of the frame against the limit of 25%. Two of them were followed step by step.
They move 2.3 periods a frame over levels that repeat every 20 stripes, so the stripe with the
earlier level lies just beyond the 15 looked at. Looking further would miss more pulses beside
steady stripes.

Three more of them change under one rule set. A pan at 39.1 pixels a frame in H.264 failed NHK/JBA
before and now fails ITU-R as well. Its stripes seem to move by one or two pixels back, which counts
as a pulse in place, and where compression moved an edge the track is no longer lost. Two pans, at
37.9 and 62.3 pixels a frame, failed NHK/JBA and now pass. Their path moves by two pixels in most
frames and by three in some, and the mark now covers the moves of two.

A last set of 960 pans, 140 of them in H.264, has stripes whose period is not a whole number of
pixels, at a speed near one, two or three periods a frame. None of them fails a rule set that it
passed before. 15 that failed now pass, and three fail one rule set instead of four.

How strong the pulse must be depends on the encoder. The table gives the pulse as the light level's
way down from 200 cd/m2, for stripes that slide three pixels a frame, and the rule sets that fail.
The brackets hold what the same stripes give in place.

| Pulse | CRF 8 | CRF 18 | CRF 23 |
| ---: | --- | --- | --- |
| 44 cd/m2 | ITU-R, NHK/JBA (the same) | ITU-R, NHK/JBA (the same) | none (ITU-R, NHK/JBA) |
| 52 cd/m2 | all four (the same) | all four (the same) | ITU-R, NHK/JBA (the same) |
| 67 cd/m2 | all four (the same) | all four (the same) | all four (the same) |

Ofcom and ISO count a pulse only where the darker level is below 160 cd/m2, which 44 cd/m2 below
200 only just reaches. So a slide costs a verdict only for the weakest pulse at CRF 23.

The change costs work only where stripes slide. Instructions of a release build with all six rule
sets and one thread:

| Clip | Before | With the change |
| --- | ---: | ---: |
| Street pan of *Tears of Steel*, 1280 by 534 pixels, 31 frames | 39.70 billion | +0.37% |
| Recorded walk along a fence, 1920 by 1080 pixels, 60 frames | 184.30 billion | +0.06% |
| Stripes that slide and pulse, lossless, fail before and after | 122.26 billion | +3.4% |
| Steady stripes that slide, H.264, pass before and after | 123.74 billion | +14% |
| Stripes that slide and pulse, H.264, passed before | 156.86 billion | +24% |

The neighbours are compared once per stripe and line. Compared for each pixel, the last clip cost
128% more. The first and the last clip were counted with the final code, the other three just
before a track could start with the mark.

37 public clips, among them pans, credits, animation and storms, give the same report as before.

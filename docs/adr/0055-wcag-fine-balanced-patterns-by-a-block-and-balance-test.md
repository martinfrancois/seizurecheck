---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Exempt WCAG's fine balanced patterns by a block test and a balance test

## Context and Problem Statement

WCAG 2.2 exempts from its flash limits "flashing that is a fine, balanced, pattern such as white
noise or an alternating checkerboard pattern with squares smaller than 0.1 degree". It gives no
measure for "fine" beyond the 0.1 degree, and none for "balanced". No other standard has the
exemption for flashes, and no test media cover it. Per-pixel analysis sees an alternating
checkerboard as a full-frame flash. How does seizurecheck apply the exemption?

## Decision Drivers

* A uniformly flashing area must never be exempt, also at its edges.
* A checkerboard with squares of 0.1 degree or more must never be exempt.
* Trace's WCAG area sets must keep their results.
* The size comes from WCAG's text: 0.1 degree is 3.41 pixels at 341 pixels per 10 degrees.
* The test must be integer arithmetic on what the detector already has.

## Considered Options

* No exemption
* Blur the luminance over 0.1 degree before detection
* Drop a transition whose neighbourhood holds a balanced mix of rising and falling transitions
* Drop a transition that is in no uniform block of 0.1 degree and has a balanced neighbourhood

## Decision Outcome

Chosen option: "Drop a transition that is in no uniform block of 0.1 degree and has a balanced
neighbourhood", because it exempts what WCAG names, keeps every square of 0.1 degree or more, and
changes no uniformly flashing area.

For the WCAG rule set only, with `k` the scale of the frame as for the area window:

- `m = ceil(3.41 * k)` is the side in pixels of the smallest square that is not smaller than
  0.1 degree: 4 at 1920 x 1080.
- A transition at a pixel is coarse when some `m` x `m` block that contains the pixel has a
  transition in the same direction at that frame in every one of its pixels.
- `b = floor(6.82 * k)`, at least 2, is the side of the balance box: 6 at 1920 x 1080. The box
  covers the columns `x - floor(b / 2)` to `x - floor(b / 2) + b - 1` and the same rows around
  `y`, clipped to the frame. `up` and `down` are the numbers of its pixels with a rising and a
  falling transition at that frame.
- The transition is dropped when it is not coarse and `4 * |up - down| <= up + down`.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): the
size of the block is WCAG's own text. No source gives a measure of balance, so the limit of 1/4
is ours and waits for step 2. The one published method, a blur before detection (step 1c), was
not taken for the reason given under its option. Until step 2 has run, a WCAG verdict in which
this test dropped a transition carries the step 4 note of that procedure.

### Consequences

* Good, because a prototype on synthetic frames drops every transition of alternating
  checkerboards with squares of 1, 2 and 3 pixels and keeps every transition of squares of 4 to 8
  pixels, at the 1920 x 1080 scale.
* Good, because a uniform area has `down = 0` and is kept everywhere, as are thin lines that all
  flash in one direction.
* Good, because white noise keeps about 14% of its transitions in the same prototype, below the
  25% that fails.
* Bad, because the limit of 1/4 has no published source. It goes to measurement on the reference
  set.
* Bad, because bars that alternate in direction behave unevenly: at the 1920 x 1080 scale, bars
  3 pixels wide are dropped, bars 2 pixels wide keep half of their transitions, and bars 4 pixels
  wide keep all. WCAG's text names noise and checkerboards only.
* Neutral, because the test runs between detection and counting, so the WCAG rule set keeps its
  own counts and shares only the detection with ITU-R and Ofcom.

### Confirmation

Tests seizurecheck generates: alternating checkerboards with squares of 1, 2 and 3 pixels over the
whole 1920 x 1080 frame pass under WCAG and fail under ITU-R; squares of 4 and 5 pixels fail under
both; white noise passes under WCAG. Trace's three WCAG area sets keep the results in
[Trace test media](../research/trace-test-media.md).

## Pros and Cons of the Options

### No exemption

Every transition counts.

* Good, because it is the strictest reading.
* Bad, because it fails content WCAG's text says does not violate the thresholds, such as noise.

### Blur the luminance over 0.1 degree before detection

A box filter averages each pixel with its neighbours, so a fine balanced pattern cancels. The
[Luma paper](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf#page=4)
applies a uniform filter for this exception, but does not state its size. It takes a square of
16 x 12 pixels on a frame of 480 x 360 for 0.1 degree, which is 1 degree by its own 10 degree window
of 160 x 120 pixels (pages 6 and 7).

* Good, because it models how the eye merges fine detail.
* Bad, because it also dims the edge of every flashing area, so a flash near the critical
  difference loses its edge pixels. Trace's closest failing WCAG mask fills 25.66% of a window,
  576 pixels above the limit, and a band of edge pixels one pixel wide is more than that.

### Drop a transition whose neighbourhood holds a balanced mix of rising and falling transitions

Only the balance test in the box of 0.2 degree decides.

* Good, because it is one pass and keeps every uniform area.
* Bad, because the box of 6 pixels is also balanced over squares of 4 pixels, and over most
  positions in squares of 5 pixels. Both are larger than 0.1 degree and would be exempt.

### Drop a transition that is in no uniform block of 0.1 degree and has a balanced neighbourhood

The block test says whether the pattern is fine, the balance test whether it is balanced.

* Good, because the block test follows the size WCAG states, exactly.
* Good, because both tests are sums over integral images, like the area windows.
* Neutral, because any flashing square of 0.1 degree or more counts in full, also inside noise.

## More Information

In a box of 36 pixels, white noise has an expected imbalance of about 0.13, so most but not all of
its transitions are dropped. The prototype's numbers come from frames of 120 x 120 pixels in which
every pixel has a transition, with the 12 pixels at each edge left out of the share. The model is
in the
[analysis model](../architecture/analysis-model.md#fine-balanced-patterns-under-wcag).

Correction of 2026-12-23: this record first said that the Luma paper publishes a blur over
0.1 degree ([issue 434](https://github.com/martinfrancois/seizurecheck/issues/434)). That option lost
because it dims the edge of every flashing area, whoever publishes it, so the decision stands.

---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Read motion evidence in its observation frame

## Context and Problem Statement

At revision a8f16492384977c53e368fbe0df6e2c7250dc760, inserting pixel-identical frames
changes four pattern verdicts from Fail to Pass. [Issue 281](https://github.com/martinfrancois/seizurecheck/issues/281)
reproduces this with a 960 by 540 image containing period-ten upright stripes between
x=50 and x=349 on a grey background. The left half shifts one sample at 100 ms and returns
at 300 ms. The right half shifts at 200 ms and returns at 1600 ms. The sparse timestamps
are 0, 100, 200, 300, 1500, 1600, 1700, 2000, 2500 and 2600 ms, ending at 2700 ms.
Adding identical held pictures every 100 ms leaves the displayed pixels unchanged.
The sparse analysis reports Changing at 1700 to 2000 ms; the dense analysis reports none.

ADR 0167 and ADR 0269 date expiry from the frame after an observation. A long gap after
the observation therefore extends its eligibility. Simply dating expiry from the observation
fixes this example but loses the qualified three-second diagonal oscillation. That experiment
kept the old ordering, which reads marks before completing the current frame's observations.
How should classification consume an observation without letting a later timestamp extend it?

## Decision Drivers

* Remove the reproduced dependence on duplicate held frames.
* Preserve detection of the qualified two- and three-second diagonal oscillations.
* Keep finite retention, continuous support, and stopped-pattern controls.
* Update movement and pulse history exactly once per frame.

## Considered Options

* Keep following-frame dating and delayed reads
* Change expiry dating while keeping delayed reads
* Complete current observations before reading marks

## Decision Outcome

Chosen option: "Complete current observations before reading marks", because focused tests
remove the cadence false positive without losing either qualified oscillation.

Count movements and update tracks once. Finish the current window's totals and marks before
reading any stripe endpoints for classification. The read pass uses immutable frame maps and
completed marks, with private band counts reduced into the frame's tile counts. It does not
update movement or pulse history and adds no persistent per-pixel plane.

An observed turn is readable in its observation frame. Its date remains fixed. Retained turns
expire when their observation is exactly one second old; aggregate and pulse turns expire at
half a second. Current-window agreement is read from the completed current frame. Existing
timestamp cutoffs remain strict. Correspondence, vote scope, direction and evidence-kind
requirements remain unchanged.

This narrows the following-frame timing in ADR 0167 and ADR 0269. ADR 0220 still suppresses
an aggregate turn that duplicates a recent instantaneous turn, but recency now uses the
instantaneous observation's date. None of these durations is a clinical threshold. This evidence
does not establish a fix for the four-second witness in issue 137 or universal cadence invariance.

Raise ITU-R, Ofcom and ISO analysis versions from 29 to 30 and NHK/JBA from 28 to 29.
WCAG and Trace remain at 13 and 12. Historical footage observations retain the versions
actually measured; original reference expectations remain unchanged.

### Consequences

* Good, because a following timestamp cannot extend an old turn's lifetime.
* Good, because the current observation contributes without waiting for a duplicate frame.
* Bad, because a second endpoint scan adds work that needs whole-analysis measurement.
* Neutral, because generated failure spans move when observations become readable sooner.

### Confirmation

The public cadence regression and two same-frame ordering unit tests failed before the change.
The expiry-only experiment passed the cadence regression but failed the three-second positive;
a baseline rerun confirmed that positive still failed all four pattern rules as expected.
The two-stage implementation passed both tests together and the two-second positive.
All 122 pattern tests pass, including the fixed-rate expiry boundaries and thread-count parity.
The seven active digest tests also pass with original result hashes unchanged. The existing
reference-writing test stays ignored.

Run the motion unit tests, the full pattern tests and the flash time-range tests. Preserve
nonvacuous positive coverage, exact 999/1000-ms expiry boundaries, replacement and stationary
suffix controls, exposure and held-frame behavior, and agreement across thread counts. In the
variable-rate fixture, place the returns at the named timestamps themselves. The earlier fixture
placed returns one sample before those timestamps, so its two boundary cases both had actual
returns exactly 1000 ms apart.

The release smoke report equals the previous report after only the four analysis-version
increments. Its new SHA3-256 digest is
`3412ce94e426ccab1f8d9919aee73b755071ede89780c9ece0826236d5be4f52`.
Compare original result digests and classify differences before updating generated pins. Run
ordinary local checks and compare whole-analysis performance with the previous implementation.

## Pros and Cons of the Options

### Keep following-frame dating and delayed reads

Retain the original observation/update ordering and date expiry from the next sample.

* Good, because existing generated span pins remain unchanged.
* Bad, because identical displayed videos produce different verdicts in the reproduced case.

### Change expiry dating while keeping delayed reads

Use the observation date for expiry but continue reading marks from the previous frame.

* Good, because it removes the reproduced stale-turn false positive with a small change.
* Bad, because it loses the qualified three-second positive in an actual public-API run.

### Complete current observations before reading marks

Update history once, complete the marks, then read them before classifying the current frame.

* Good, because observation and consumption share one timestamp without extending retention.
* Bad, because it separates history updates from classification reads and adds a scan.

## More Information

The synthetic comparison uses the 60-frame, 1920 by 1080, ITU-only inputs from ADR 0273:
period-20 panning stripes, oscillating stripes and a 960 by 660 stationary patch. The baseline
is a8f16492. Both builds use release-optimized core code on Linux x86_64, Intel Core Ultra 9
285, CPUs 4 through 7. Timing covers pushes and finish, excluding generated-picture creation
and report writing. There is no scheduled warmup. Three four-thread pairs alternate order;
the one-thread screen uses one baseline/candidate pair per case.

| Case | Threads | Baseline seconds | Candidate seconds | Paired time increase |
| --- | ---: | --- | --- | ---: |
| pan | 4 | 5.405/5.548/5.549 | 5.698/5.714/5.782 | 4.21% |
| oscillate | 4 | 5.405/5.492/5.451 | 5.660/5.675/5.657 | 3.79% |
| still | 4 | 1.295/1.296/1.289 | 1.294/1.289/1.295 | -0.10% |
| pan | 1 | 19.179 | 19.809 | 3.29% |
| oscillate | 1 | 18.167 | 18.622 | 2.51% |
| still | 1 | 3.610 | 3.563 | -1.29% |

For the three-pair rows, the increase is the median of paired percentages. Negative values mean
less time. The extra scan adds about 4% on these moving four-thread inputs; stationary time is
nearly unchanged. Accept that measured cost to correct the demonstrated timing defect. These
samples do not predict arbitrary footage or whole-suite runtime.

All 24 synthetic invocations exited zero. Complete results match across builds after only the
ITU analysis-version increment, and each build's complete results match across thread counts.
The original regression and slow-oscillation fixtures provide the behavior-change evidence;
these benchmark inputs measure cost and check other results.

The baseline probe SHA256 is
`88afb3b1b0756f1300039597411c5e0a1e1df4cb303c1a2730dfea3804789c58`;
the candidate probe is
`876cad89da9947002ca80fd0c25af32dd4ae06a48f16dcc9cde5e165db8941db`.

A separate all-six-rule CLI screen uses digest-verified Big Buck Bunny fast-cuts and
fence-line-prairie footage, four threads and the same CPUs. One baseline/candidate pair per
clip takes 24.402/24.600 seconds and 17.750/17.814 seconds respectively, increases of 0.81%
and 0.36%. These single pairs are a cost screen, not a general performance estimate. All four
runs exit zero, and both complete JSON reports match after only the four version increments.
The original reference expectations and the historical footage records remain unchanged.

---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A definite pass or fail per named standard and version, without seeking a listing

## Context and Problem Statement

What a tool claims about a video decides most of its design. martinfrancois's first complaint about
EA IRIS was its disclaimer. He wrote
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 2026-11-13 17:16:19 UTC):

> The biggest problem for me with IRIS is this part: IRIS is not intended to guarantee, certify or
> otherwise validate visual content's compliance with legal, regulatory or other requirements.

Facts on the table when the question was asked (17:16:54 UTC):

- IRIS names no standard or version for its thresholds and adds failure rules of its own, so it has
  nothing to give a verdict against.
- Harding FPA issues PDF pass certificates. Its site calls it "an allowable PSE device according to
  DPP Technical Standards v4.0 and later", a status the UK broadcasters' delivery body granted.
- The Trace Center publishes generated test videos with an expected pass or fail per standard, so a
  tool's accuracy can be measured and published.
- Every open-source licence disclaims warranty, so a "guarantee" in the legal sense is off the table
  for any open tool.

What should seizurecheck claim about a video?

## Decision Drivers

* martinfrancois's complaint: a tool that disclaims any verdict hands the decision back to the user.
* martinfrancois's model was the Trace Center's open-source tool project, whose stated aim is to say
  where the hazard is instead of "this may have a hazard".
* No standard supports a claim that a video is safe; a pass has never meant no viewer can have a
  seizure.
* A claim must be checkable by others on published test material.

## Considered Options

* Conformance verdict per named standard and version
* Conformance verdict plus broadcaster acceptance through a listing
* Medical claim that a video is safe to watch
* Conformance verdict built to the rigor of a listed device, without seeking a listing

## Decision Outcome

Chosen option: "Conformance verdict built to the rigor of a listed device, without seeking a
listing", because it is what martinfrancois asked for: the definite verdict of level 1, built as
carefully as a tool that broadcasters could accept in place of a Harding certificate, while leaving
out the effort to get it listed by an outside body.

Origin: interview decision by martinfrancois, Q1, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 17:19:45 UTC):

> Could we go with level 2 but without going as far as having the tool listed - I just want it to
> be as good as it can reasonably be, kind of like what the goals with
> https://trace.umd.edu/open-source-photosensitive-epilepsy-analysis-tool/ were

The agent had recommended level 1 "built so level 2 stays reachable". It recorded the answer at
17:23:14 UTC as a definite pass or fail per named standard, "built to the rigor that would stand
beside Harding, with no effort to get it listed anywhere and no 'safe' claim".

### Consequences

* Good, because every report gives a pass or a fail for each selected standard, naming the standard
  and its edition, with the measurements behind a fail.
* Good, because the only disclaimer is the licence's warranty clause; there is no "not intended to
  validate" wording.
* Good, because results on the reference set, including every Trace test video, are published with
  each release, which no tool does today.
* Bad, because the rigor of level 2 pulls toward matching Harding FPA's verdicts on borderline
  cases, even where Harding and a standard's text disagree. The agent named this cost when it
  offered level 2. [ADR 0008](0008-standards-text-decides-over-harding.md) settles which one wins.
* Bad, because without a listing, UK broadcasters still need a certificate from a listed device;
  seizurecheck does not replace one.
* Neutral, because the report says "passes" or "fails" a standard and never "safe", and there is no
  overall verdict across standards.

### Confirmation

The report and the command-line output give one verdict per selected standard and never use the word
"safe"; the tests of the report change check this. Each release publishes the reference-set results
per standard ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). The README says the tool
reports pass or fail per standard and never says a video is safe.

## Pros and Cons of the Options

### Conformance verdict per named standard and version

The report says, for example, "Fails ITU-R BT.1702-3: 5 flashes within 1 second covering 31% of the
screen, at 00:02:14", with the standard, its version and the measurements. The tool's results on the
Trace videos are published per release. This was the agent's recommendation.

* Good, because it removes the disclaimer martinfrancois objected to.
* Good, because it can be checked against published test material.
* Bad, because it sets no bar for how close the tool must come to the established commercial device.

### Conformance verdict plus broadcaster acceptance through a listing

Level 1 plus the goal that broadcasters accept the report in place of a Harding certificate. That
needs an outside body such as the UK DPP to list the tool.

* Good, because it would let UK broadcasters use seizurecheck for delivery.
* Bad, because the listing depends on an outside body, its process and its timeline.
* Bad, because it pushes the design toward Harding's verdicts on borderline cases.

### Medical claim that a video is safe to watch

The report says "this video is safe to watch".

* Good, because it is the simplest message for a lay reader.
* Bad, because no standard supports it: the guidelines set thresholds that lower risk.
* Bad, because a false "safe" could lead someone to show a hazardous video.

### Conformance verdict built to the rigor of a listed device, without seeking a listing

Level 2's rigor without its defining element, the listing. martinfrancois proposed this variant.

* Good, because it keeps the definite verdict and aims as high as the established device.
* Good, because nothing depends on an outside body.
* Bad, because "the rigor of a listed device" is not a published bar; it is met through the
  go-public bar ([ADR 0019](0019-go-public-bar.md)) and the published results.

## More Information

- Correction made during the interview (17:23:14 UTC): the Jordan 2025 paper on evaluating tools
  does not score existing tools; it describes how the Trace test videos are built. No published
  per-tool score was found, so publishing seizurecheck's would be new.
- The Trace project, the IRIS disclaimer and Harding's status: [existing
  tools](../research/existing-tools.md).
- Related: [ADR 0014](0014-fill-gaps-with-named-interpretations.md) keeps the verdict definite where a standard
  gives no number; [ADR 0009](0009-six-rule-sets-in-version-1.md) says which standards get verdicts.
- The interview trace: [design interview](../design-interview-2026-11-13.md), Q1.

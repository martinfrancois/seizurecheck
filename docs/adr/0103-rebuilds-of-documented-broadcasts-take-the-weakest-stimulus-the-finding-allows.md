---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Rebuilds of documented broadcasts take the weakest stimulus the finding allows

## Context and Problem Statement

The go-public bar asks for real broadcasts with a documented outcome
([ADR 0019](0019-go-public-bar.md)), and those broadcasts are copyrighted
([ADR 0031](0031-reference-set-storage.md)). Ten published findings state a flash rate and a
duration: the 1997 Pokemon episode, the Citroen advertisement ruled on by the ASA in 2012, and
eight Ofcom Broadcast Bulletin findings. From those numbers seizurecheck can render a small synthetic
video, a rebuild, at test time. Two more findings describe a pass precisely enough to rebuild:
the Dolce & Gabbana advertisement (ASA, 2007) and the large word of the Citroen advertisement.

Every finding leaves values out. None gives the luminance levels; most give no area figure and
no frame rate; several give a total duration for two sequences or a rate for one second of a
longer span. A rebuild must fill each gap with some value, and the value decides what the test
proves. What rule picks the values a finding does not state?

## Decision Drivers

* The test claims "content as described gets the regulator's verdict". A value the description
  does not support would make the claim false.
* A filled-in value must not make the verdict easier to reach than the finding makes it.
* Two people applying the rule to the same finding should build the same video.
* The tests share a machine with other work, so a rebuild must be small and fast.
* A rebuild proves less than the broadcast would; the rule must not hide that.

## Considered Options

* The weakest stimulus the finding allows for an expected fail, the strongest for an expected
  pass
* Values typical of the broadcast, such as black to white over the whole screen
* Both ends of every unstated value

## Decision Outcome

Chosen option: "The weakest stimulus the finding allows for an expected fail, the strongest for
an expected pass", because a fail of the weakest video the description allows implies a fail of
every stronger one, so the test claims no more than the finding states, and the rule gives one
video per finding.

The rule and the values it gives, as `crates/seizurecheck-testgen/src/documented.rs` applies them:

* Every value is a `Value` with a `Basis`: `Stated` with the finding's words, `Reported` when
  only a secondary source states it, or `Assumed` with the reason. The Pokemon duration of 4 s is
  the only `Reported` value: the 1998 study group report says "several seconds", and a co-author
  of a 2004 study, quoted by HealthDay, says four.
* A count of flashes is read in Ofcom's unit, a pair of opposing changes. Every Ofcom finding
  compares its count with the limit of "three flashes per second", so it counts in the limit's
  unit; the Citroen ruling says "pairs of changes" outright. Bulletins 176 and 181 write
  "brightness transitions ('flashes')", and reading those counts as single changes would put
  bulletin 276's six per second at three flashes, under the limit Ofcom found broken.
* Luminance, expected fail: the weakest change past the critical difference of the rule set
  applied. For Ofcom that is narrow-range code 16 to code 90, 20.47 cd/m2 on Ofcom's table,
  where code 89 is 19.91. Where a finding calls a sequence brighter than another, the brighter
  one takes the next code value.
* Area, expected fail: the smallest area over the limit, 901 of 3,600 pixels where the limit is a
  quarter of the frame, unless the finding states an area ("the whole screen area", "nearly 40%").
* Expected pass: the strongest change, code 16 to 235, the highest rate 25 frames per second can
  show, and the largest area the finding allows: 900 pixels, exactly a quarter, for "the
  permitted flash area of 25% was not exceeded".
* A stated rate over a stated duration gives a whole number of flashes, spread as evenly as whole
  frames allow; a total duration over two sequences is split equally.
* Frame rate: 25 frames per second for UK television. The X Factor 2009 finding counts about 15
  flashes per second, 30 changes, which 25 frames can't show, so that rebuild runs at 50 frames
  per second, one frame per field of 50i. The Pokemon rebuild runs at 30000/1001, the NTSC rate
  the study group names.
* The Pokemon scene alternates red and blue with no level given. The rebuild takes the BT.709
  blue primary and the red of nearly the same luminance, code 156, so the luminance change stays
  under every critical difference and only a red flash rule can fail it.
* Where the finding places nothing in time, the flashing starts after one second of black, two
  sequences are two seconds apart, and the video ends one second after the last sequence.
* Every rebuild is 80 by 45 pixels of 8-bit narrow-range BT.709 video. Every rule set measures
  area as a share of the frame or of a window scaled to it
  ([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)), so the small frame gives the
  verdict a broadcast frame would.

Where a finding gives a range, both ends get a rebuild only when the verdict could differ between
them. In the twelve rebuilds no range could change a verdict: every stated rate is above three
flashes per second over at least a second, and every stated pass area is at or under a quarter.

### Consequences

* Good, because each rebuild test states exactly what it proves: flashing at the described rate
  and for the described time fails, or passes, at the weakest, or strongest, level the finding
  allows.
* Good, because a reader can check every number against the finding through its `Basis`.
* Bad, because the rebuilds sit at the critical difference and the area limit, so they also test
  those limits; a change to Ofcom's photometric model could flip them without the finding
  changing. That is intended: such a change must be noticed.
* Bad, because a rebuild says nothing about what the broadcast looked like: its luminance, its
  area and its motion are seizurecheck's choices. Only the real file, listed in
  `docs/reference-set/broadcasts.toml`, can show that seizurecheck gets the broadcast right.

### Confirmation

`crates/seizurecheck-core/tests/documented_cases.rs` renders every rebuild and asserts its verdict,
the kind of every failure and that the failures overlap the sequences the finding says broke the
limits. `crates/seizurecheck-testgen/tests/documented.rs` pins the SHA3-256 digest of each rebuild's
frames and checks each rebuild against its entry in the list.

## Pros and Cons of the Options

### The weakest stimulus the finding allows for an expected fail, the strongest for an expected pass

Each unstated value is set to the end of what the finding allows that makes the expected verdict
hardest to reach.

* Good, because the verdict then holds for every video the description allows, under the
  assumption that a stronger stimulus never turns a fail into a pass.
* Good, because it gives one video per finding with no judgement call.
* Bad, because a finding that says "significantly exceeded" gets the same level as one that says
  "exceeded": the word gives no number, so the rebuild can't use it.

### Values typical of the broadcast, such as black to white over the whole screen

Unstated values are set to what a camera flash, a strobe or a laser would plausibly give.

* Good, because the video looks more like the broadcast.
* Bad, because "plausible" is a judgement, and a fail of a strong stimulus says nothing about a
  weaker one the description also allows.

### Both ends of every unstated value

Each gap gets a rebuild at its weakest and at its strongest value.

* Good, because it shows the verdict over the whole range.
* Bad, because the strong end adds nothing for a fail: if the weakest video fails, so does the
  strongest. It doubles or quadruples the rebuilds for no evidence.

## More Information

* The findings, with citations, are in `docs/reference-set/broadcasts.toml`; the page
  `docs/reference-set/README.md` lists each rebuild with its expected and actual verdict.
* The Pokemon rebuild is checked under the five rule sets with a red flash rule.
  [Issue #28](https://github.com/martinfrancois/seizurecheck/issues/28) adds NHK/JBA.

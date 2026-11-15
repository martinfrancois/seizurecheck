# Tasks

## 1. Tests first

- [x] 1.1 Core: Ofcom's nine frames at 30 frames per second fail on the 360 ms reading alone, and
      eight frames fail under both readings
- [x] 1.2 Core: a failure that the expiry and the nine-frame readings remove only together
- [x] 1.3 Core: the expiry reading for rule sets without a tier and for the NHK/JBA tier
- [x] 1.4 Core: the red rule and the NHK/JBA duration, each on both sides
- [x] 1.5 Core: the pattern readings, alone and as a pair
- [x] 1.6 Core: a failure that remains names the readings not evaluated
- [x] 1.7 Core: the highest frame number on both sides
- [x] 1.8 Core: the record's table and the classes in the code are the same
- [x] 1.9 Report: the new fields, their checks and the words of the HTML report

## 2. Implementation

- [x] 2.1 The classes and `RuleSet::lenient_of`
- [x] 2.2 The stages report the readings per frame, and failures combine them
- [x] 2.3 Schema 2.3, the HTML report, the mapping and the summary

## 3. Records and docs

- [x] 3.1 ADR 0165, ADR 0110 narrowed, the docs index
- [x] 3.2 `CONTEXT.md` and `docs/reading-the-output.md`
- [x] 3.3 `docs/performance.md` with the cost measured before and after

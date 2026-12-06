# Tasks

## 1. Tests first

- [x] 1.1 Read the synthetic set with `seizurecheck-testgen` and pin the digest of each video
- [x] 1.2 A test that runs the 118 tests of the set under ITU-R, Ofcom and ISO and compares each
      verdict and expected warning
- [x] 1.3 Tests at 24, 25, 30,000/1,001, 50 and 60 frames per second, one frame short of 0.5 s
      and the first frame at or over it
- [x] 1.4 Tests of SDR video, PQ and HLG stripes on both sides of 20 cd/m2, 160 cd/m2 and a
      Michelson contrast of 1/17
- [x] 1.5 Tests of a 4:3 and a portrait frame for the band and the area limit
- [x] 1.6 Tests of a turning pattern, camera shake of 1 and 5 pixels, and pans across fences
- [x] 1.7 A test of each warning and of its counterpart

## 2. The check

- [x] 2.1 Band setup, scan, frame map, time on screen, motion, pattern area and events
- [x] 2.2 The pattern rules of ITU-R, Ofcom and ISO as data, with their interpretations, and
      analysis version 4
- [x] 2.3 Detectors shared between rule sets with equal parameters
- [x] 2.4 The flash part of the digests on Trace's media unchanged, the new digests pinned

## 3. Report and command

- [x] 3.1 Pattern failure kinds, the stripe pair quantity, the four warnings and the pattern rule
      flag in the report, schema 1.3, and their wording in the HTML report
- [x] 3.2 The command fills the flag and refuses pattern findings it cannot map yet

## 4. Measure and document

- [x] 4.1 Time and memory per 1920 x 1080 frame for the six pictures of the model's cost table
- [x] 4.2 The model page's known limits for turning patterns and pans across unequal stripes
- [x] 4.3 CONTEXT.md, the README and the docs index

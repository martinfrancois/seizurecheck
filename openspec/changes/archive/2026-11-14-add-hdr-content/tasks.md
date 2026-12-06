# Tasks

## 1. Reference values

- [x] 1.1 Model the PQ and HLG curves of ITU-R BT.2100, the system gamma and the integer steps of
      the analysis outside the code base in 60-digit decimal arithmetic, and check it against
      the code values Annex 2 of ITU-R BT.1702-3 names for 20 and 160 cd/m2
- [x] 1.2 Derive the integer matrix of P3 with the D65 white the way the BT.2020 matrix was
      derived, and check that the method gives the BT.2020 matrix again
- [x] 1.3 Compute the digest of every PQ and HLG table at every bit depth from 8 to 16, both
      ranges, and of the system gamma table
- [x] 1.4 Search code values and colours on both sides of every HDR limit, and colours of exactly
      160 and 180 cd/m2 under PQ

## 2. Tests first

- [x] 2.1 Photometry tests for PQ and HLG: greys on both sides of 20 and 160 cd/m2 at 10 and 12
      bit, narrow and full range, code values above nominal peak, BT.2020 and P3 primaries,
      the system gamma table, frames and their refusal
- [x] 2.2 Pin the digests of the new tables next to the SDR ones, which stay as they were
- [x] 2.3 Rule set tests: the HDR critical difference of each rule set and its boundary at 1/17
- [x] 2.4 Flash tests with `seizurecheck-testgen` at 10 and 12 bit for PQ and HLG under the five rule
      sets: both sides of 20 cd/m2, of 160 cd/m2 and of 1/17, exactly 1/17 at exactly 160 cd/m2,
      red flashes in BT.2020 against BT.709 primaries, and PQ read as SDR video
- [x] 2.5 See the tests fail to build before the models exist

## 3. The models and the rules

- [x] 3.1 Add the PQ and HLG models, the system gamma table and the P3 primaries
- [x] 3.2 Widen `MAX_LIGHT` and the chromaticity division
- [x] 3.3 Give every rule set its HDR critical difference, its HDR interpretations and a new
      analysis version
- [x] 3.4 Detect HDR content with the HDR critical difference and name the photometric model in
      each result
- [x] 3.5 Add the PQ and HLG encodings to `seizurecheck-testgen`
- [x] 3.6 Make the tests pass, with the pinned SDR digests unchanged

## 4. Measurement and records

- [x] 4.1 Measure time per frame and memory with 10-bit PQ and HLG against SDR video
- [x] 4.2 Record the open points in ADR 0090 and update the analysis model, the glossary, the
      README and the crate documentation

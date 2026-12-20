# Tasks

## 1. Tests first

- [x] 1.1 `tests/pattern/coarse_stripes.rs`: still gratings of 1,400 and 1,440 pixels a pair over
      7680 x 240 fail ITU-R, Ofcom and NHK/JBA for a stationary pattern only and pass ISO; a
      grating of 5,000 pixels a pair over 30,000 x 64 reports a period of 80,000 sixteenths

## 2. Implementation

- [x] 2.1 `ChainSample` and `MapPixel` hold 16-bit distances and a 20-bit period in 8 bytes
- [x] 2.2 The scan, the frame map, the motion, level, area and detector stages read them
- [x] 2.3 The unit tests that pinned the reach at 254 and 255 samples pin it at `OUT_OF_REACH`
- [x] 2.4 The analysis versions of ITU-R, Ofcom, ISO and NHK/JBA
- [x] 2.5 The checkerboard test compares periods in 20 bits, and the fast lanes that bound the
      covered pixels step aside for a band whose fine end lies at 4,096 pixels or more
- [x] 2.6 The interpretation of a changing tile names the reach of 65,535 samples

## 3. Records

- [x] 3.1 ADR 0434, the note in ADR 0167, `docs/README.md` and the pattern model
- [x] 3.2 The real-footage results recorded again for the new analysis versions

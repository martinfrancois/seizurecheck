# Tasks

## 1. Tests first

- [x] 1.1 Cuts inside the `IEND` chunk and an `IEND` chunk that states data in the unit test of
      `apng.rs`
- [x] 1.2 The fixtures `damaged-apng-cut-inside-its-iend-chunk.apng`,
      `damaged-apng-with-a-data-chunk-named-iend.apng` and
      `damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng`, and their
      decoder test
- [x] 1.3 A command test of a GIF without its trailer and an APNG file cut inside its `IEND` chunk

## 2. Implementation

- [x] 2.1 `apng::chunks` counts an `IEND` chunk that states no data and holds the CRC of an
      `IEND` chunk

## 3. Records

- [x] 3.1 ADR 0304, the requirement, the limits page and the fixtures README

## Workflow follow-up

The change is archived in the same pull request.

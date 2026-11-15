# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the delays: delays FFmpeg holds, 1/30 s, mixed denominators with
      FFmpeg's rounded times, a zero numerator and denominator, the 32-bit limit on both sides
- [x] 1.2 A fixture of 31 frames of 1/30 s from `generate.sh`, its digest, and decoder tests once
      and in a loop
- [x] 1.3 The interpretation for rounded delays in the command
- [x] 1.4 A decoder test that delays of 1/10 s keep FFmpeg's times, and a command test that
      delays no 32-bit time base holds are listed as rounded

## 2. Implementation

- [x] 2.1 The reader of the `fcTL` delays and the exact time base
- [x] 2.2 The check against FFmpeg's times and the exact times in the decoder
- [x] 2.3 The note and the interpretation for rounded delays
- [x] 2.4 Exact delays in the command tests' APNG writer
- [x] 2.5 The analysis versions

## 3. Records

- [x] 3.1 ADR 0170

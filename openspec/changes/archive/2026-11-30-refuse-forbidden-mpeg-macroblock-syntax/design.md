## Context

ADR 0186 keeps the macroblock layer of MPEG video with FFmpeg. The build seizurecheck links already
refuses invalid motion codes, coefficient arithmetic it cannot do and a zero macroblock
quantiser. The macroblock inventory still listed four kinds of value as unverified.

## Goals / Non-Goals

**Goals:** refuse the forbidden macroblock syntax that FFmpeg 9.0.2 was measured to decode
without an error, and give every value the inventory kept as unverified a test or a reason.

**Non-Goals:** a macroblock reader in seizurecheck; checks that need state across pictures; MPEG-1
intra DC values below zero, for which no rule was found.

## Decisions

- The checks live in the FFmpeg build, as its fourth patch, under the strict policy of the
  earlier ones (`AV_EF_EXPLODE`, not the VCR2 codec tag). seizurecheck's code does not change: an
  `InvalidData` from the decoder is already `Damaged`.
- `ffmpeg-pin.toml` moves to the release with the patch.
- The fixtures are literal bytes from the generator the build keeps, written by `generate.sh`.
- The decoder tests name, for each damaged file, the frames before the damage, the byte of the
  packet and FFmpeg's message.

## Risks / Trade-offs

A stream from an encoder that breaks one of the rules loses its verdict. No pinned fixture
digest changed, and the 23 MPEG-2 samples of FFmpeg's test suite and the three MPEG files of the
real footage gave the same exit code and report with both builds.
[ADR 0309](../../../../docs/adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md)
has the measurements and the options that lost.

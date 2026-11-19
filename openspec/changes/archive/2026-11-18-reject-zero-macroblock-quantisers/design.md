# Design

Use three tiny literal MPEG-2 streams and their nonzero controls in the canonical
fixture generator. The damaged twins differ only in the five-bit macroblock
quantiser update. Cover intra, implicit-zero-motion P and explicit-motion P paths.

The helper returns InvalidData, which the existing decoder maps to Damaged.
The CLI must return exit 2 without a verdict or fresh JSON/HTML report. No new
parser, diagnostic matching, production mapping or analysis version is needed.

H.262, February 2000, sections 6.2.5, 6.3.16, 6.3.17 and 7.4.2.2, Table 7-6,
forbid code zero. Full released-helper integration remains necessary; focused
candidate evidence does not establish the pin or all-codec catalog validation.

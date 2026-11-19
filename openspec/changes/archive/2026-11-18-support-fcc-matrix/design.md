## Conversion

ITU-T H.273 V4, July 2024, section 8.3, Table 4 assigns matrix code 4 weights
0.30 and 0.11 to red and blue, leaving 0.59 for green. Equations 45 to 47 define
the colour differences; equations 30 to 38 define narrow and full range scaling.
Use the existing fixed-point conversion with these exact rational weights. Do not use FCC
weights for photometry, which continues to use the independently stated primaries.

## Missing primaries

Require supported stated primaries for FCC. The matrix does not uniquely state primaries,
and the historical set is not implemented. Preserve the existing defaults for every other
matrix, transfer and range. ADR 0260 narrows ADR 0075 and the missing-colour-tags requirement.

## Verification

First demonstrate the public VideoFile refusal on a canonically generated FCC fixture.
Check literal RGB and luminance, independent tags, both ranges, all supported depths,
endpoints, chroma contributions and sample preservation. A separate fixture omits primaries.
Keep the pre-existing media hashes and digest rows unchanged after canonical regeneration.
Run focused checks, archive the spec, full local CI and native Codex review, at most three rounds.

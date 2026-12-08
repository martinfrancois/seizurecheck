## Decision review

[ADR 0370](../../../../docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)
records martinfrancois's naming of 2026-12-07 (`--shown-at` with `px` in the value) and the
agent's decisions: each rule set's CSS-pixel window scaled from the size shown at, each direction
scaled on its own for a size of another shape, the default's pattern distances, no mix with `--screen` or
`--distance`, the report fields and the words. It names the options that lost: a stated screen
at 96 CSS pixels per inch from 711 mm, and `--shown-at-css-px` with bare numbers. It narrows ADR
0021 and ADR 0106. The analysis versions and the schema version stay as they are before the first
release ([ADR 0329](../../../../docs/adr/0329-the-version-numbers-restart-at-the-first-release.md)).

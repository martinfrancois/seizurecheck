## Context

The analysis gives each failure a first and a last frame, `start` and `end`, and the CLI's
`StillOf` already carries both. The CLI asked for a still of `start` only. The report crate gets
stills as a list of rule set, failure index, time, size, outline and image, and finds a field
failure's source sample by its index.

## Goals / Non-Goals

**Goals:** the HTML report shows a failure's last frame beside its first, each captioned with
which it is, and the cost of reading the last frames is measured on a long file.

**Non-Goals:** the tint of the pixels over the count that issue 457 offers as optional; a change
to the JSON report's fields; keeping last frames while the analysis runs.

## Decisions

- `frames_shown` in `crates/seizurecheck-cli/src/run.rs` gives a failure's first frame and, when
  `end` is another frame, its last frame. `wanted_stills` asks for both with the failure's one
  outline, so the second still outlines the same rectangle.
- The report names a still by comparing its time with the failure's `start` and `end`, exactly.
  The still interface keeps its seven fields, so no caller changes. A failure whose start and end
  are one time keeps the caption "Frame at".
- For a field failure the report looks up the whole `PresentationFailure` and takes, as a
  still's source, the `still` sample or the `last` sample whose time equals the still's. A still
  at neither time is refused as before.
- The last frames come from the second reading of ADR 0108, through the keyframe seeking of
  ADR 0397. No kept thumbnail covers them, since ADR 0393 keeps flash and pattern starts.

## Risks / Trade-offs

- A file whose first frames all sat in the kept thumbnails was not read again; now it is read
  again for its last frames. `docs/performance.md` gives the measured cost on a long file.
- The HTML report holds up to twice the images and grows by about the size of one more PNG per
  failure.

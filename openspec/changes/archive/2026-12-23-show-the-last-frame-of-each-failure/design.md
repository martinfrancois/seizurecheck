## Context

The analysis gives each failure a first and a last frame, `start` and `end`, and the CLI's
`StillOf` already carries both. The CLI asked for a still of `start` only. The report crate gets
stills as a list of rule set, failure index, time, size, outline and image, and finds a field
failure's source sample by its index. The analysis counts the transitions of every pixel, and keeps
the number and the rectangle of the pixels over the limit, not the pixels.

## Goals / Non-Goals

**Goals:** the HTML report shows a failure's last frame beside its first, each captioned with
which it is, and marks the pixels over the limit at the first frame. A video without a failure and a
run without an HTML report do no extra work.

**Non-Goals:** a change to the JSON report's fields; marks for moving flashes, patterns, scene
changes, synchronized red flashes and failures found in the fields.

## Decisions

- `Captures` in `crates/seizurecheck-core/src/analysis/parallel.rs` hands out the frame at the end of
  a flash failure when the failure closes, or when the frames end, as it does for the start. The
  frame is one of the 32 it already holds.
- `frames_shown` in `crates/seizurecheck-cli/src/run.rs` gives a failure's first frame and, when
  `end` is another frame, its last frame. `wanted_stills` asks for both with the failure's one
  outline, so the second still outlines the same rectangle.
- The report names a still by comparing its time with the failure's `start` and `end`, exactly.
  The still interface keeps its seven fields. A failure whose start and end are one time keeps
  the caption "Frame at".
- For a field failure the report looks up the whole `PresentationFailure` and takes, as a
  still's source, the `still` sample or the `last` sample whose time equals the still's. A still
  at neither time is refused as before.
- `Marker` in `crates/seizurecheck-core/src/analysis/marking.rs` analyses a short run of frames and
  keeps which pixels are over the limit where a given failure starts. It gives them only when they
  agree with `Failure::at_start`, the flash area the first analysis recorded for that frame.
- `crates/seizurecheck-cli/src/marks.rs` plans which failures are marked, joins stretches that
  overlap, reads them after the stills are complete, and gives each other failure its reason.
- The caller passes a `Mark` per failure to `to_html_with_marks` or the CLI's writer: a picture or a
  `NotMarked` reason. The report crate writes the sentences.

## Risks / Trade-offs

- A count that depends on frames before the stretch can come out different. The comparison with
  `at_start` turns that into a sentence in the report. Under WCAG it compares
  the count of the densest window and the rectangle, so pixels outside that window can differ
  unnoticed (ADR 0511).
- Up to three stretches of a few seconds per rule set are decoded and counted again. ADR 0511 gives the frames
  counted for a file with many failures.
- The HTML report holds up to twice the still frames, and up to three marked pictures per rule set.

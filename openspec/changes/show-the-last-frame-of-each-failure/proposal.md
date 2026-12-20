## Why

The HTML report shows one still per failure, its first frame. For a failure that lasts several
seconds an editor sees where it starts but not where it ends or what is on screen by then, so the
report does not say where to cut. Harding FPA's certificate shows the first and the last image of
each failed sequence (issue 457).

## What Changes

- A failure whose last frame is another frame than its first shows a second still, its last
  frame, after the first. A failure of one frame keeps one still.
- The last still is the frame at the failure's end time and outlines the same rectangle as the
  first.
- Each still's caption says which frame it is: "First frame at", "Last frame at", or "Frame at"
  for a failure of one frame.
- For a failure found in the fields, the last still names the source picture, field and
  presentation sample of the failure's last sample.
- With `--html`, the file is read again up to the end of its last failure. No verdict, exit code
  or JSON value changes; one description of the JSON schema now says which still `still` names.
- The optional tint of the pixels over the count that issue 457 proposes is not part of this
  change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the HTML report holds the first and the last frame of each failure.
- `report`: the report names each still by the frame it shows and accepts a field failure's last
  still at its last sample.

## Impact

`crates/seizurecheck-cli` (`wanted_stills` in `run.rs`, the module comment of `stills.rs`),
`crates/seizurecheck-report` (the caption in `html/view.rs`, the source check in `html/mod.rs`,
one doc comment of `PresentationFailure` and the generated schema), ADR 0454 and its note in
ADR 0108, `docs/README.md`, `CONTEXT.md`, `README.md`, `docs/reading-the-output.md` and
`docs/performance.md`.

## Why

The HTML report shows one still per failure, its first frame. For a failure that lasts several
seconds an editor sees where it starts but not where it ends or what is on screen by then, so the
report does not say where to cut. Harding FPA's certificate shows the first and the last image of
each failed sequence (issue 457). The outline on the still is the rectangle around the flash area,
so the reader also cannot tell which pixels inside it were counted.

## What Changes

- A failure whose last frame is another frame than its first shows a second still, its last
  frame, after the first. A failure of one frame keeps one still.
- The last still is the frame at the failure's end time and outlines the same rectangle as the
  first.
- Each still's caption says which frame it is: "First frame at", "Last frame at", or "Frame at"
  for a failure of one frame.
- For a failure found in the fields, the last still names the source picture, field and
  presentation sample of the failure's last sample.
- The first three failures of each rule set that are counted for each pixel show a marked picture:
  the first frame in dark grey with the pixels over the limit in white, and a caption that says what
  white means and how many pixels it is. Every other failure says why no pixels are marked.
- The analysis keeps the last frame of a flash failure as it keeps the first, so the still needs no
  second reading of the file.
- No verdict, exit code or JSON value changes; one description of the JSON schema now says which
  still `still` names.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the HTML report holds the first and the last frame of each failure and marks the
  pixels over the limit.
- `report`: the report names each still by the frame it shows, accepts a field failure's last
  still at its last sample, and shows a marked picture or the reason for its absence.

## Impact

`crates/seizurecheck-core` (`analysis/marking.rs`, `analysis/parallel.rs`, `Failure::at_start`),
`crates/seizurecheck-decode` (`seek_replay_from`), `crates/seizurecheck-cli` (`run.rs`, `marks.rs`,
`stills.rs`), `crates/seizurecheck-report` (`html/`, the template, one doc comment of
`PresentationFailure` and the generated schema), ADR 0454 and ADR 0511 with notes in ADR 0107, 0108
and 0393, `docs/README.md`, `CONTEXT.md`, `README.md`, `docs/reading-the-output.md` and
`docs/performance.md`.

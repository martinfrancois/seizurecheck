## Context

See proposal.md for why. Before this change the command opened a file once, with
`Presentation::StoredPictures` by default or `SpatialBobRepeat` under `--presentation`, and fed
one analyzer. The field model refuses a file at its first picture when the file is outside its
domain, and can also refuse a later picture, for example one without a timestamp.

## Goals / Non-Goals

**Goals:**

- One decoding and analysis pass for the frames, exactly as for a progressive file, and a second
  one for the fields when the file has an interlaced frame and the model admits it.
- One `RuleSetResult` per rule set in the report, so every reader of the report, the summary and
  the exit code see one verdict.

**Non-Goals:**

- Widening the model's domain to MXF and MOV
  ([issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)).
- Measuring the fields only. The experiments of ADR 0364 found failures the fields miss.

## Decisions

- **Two passes, not one decoder feeding two analyzers.** The field model needs a source opened
  with its own timestamp settings, which ADR 0264 keeps apart from the stored-picture path.
  Two passes keep the frames' path and report of a progressive file unchanged. Feeding both
  analyzers from one field decoder would need the woven picture back from the fields and would
  change the frames' path for files the model refuses part way.
- **Combined result per rule set.** `RuleSetResult::measured_both_ways` takes the two results
  of one rule set, fails when either fails, keeps the frames' failures then the fields', each
  tagged with `found_in`, keeps each interpretation and evidence note once, and takes the higher
  transition count of the two at each time. It refuses two results of different rule sets or
  settings. The alternative, two results per rule set in the report, would give readers of the
  JSON report two verdicts for one rule set.
- **`found_in` only when both were measured.** The field is left out of the JSON report of a
  file measured once, so a progressive file's report keeps every byte.
- **The `presentation` object keeps its meaning.** Its `failures` map each failure found in the
  fields, by its index in the combined list, to its source picture and field. A new `stopped`
  says where and why the model stopped, or is null.
- **A model that stops part way.** The failures the fields found before the stop stay. A missed
  hazard is the worse error, and a failure found in what was measured is a failure. The
  not-checked list keeps flashes between the two fields, since the rest of the file was not
  measured that way.
- **A model that splits no picture.** When the first picture's field order is progressive, the
  model would emit the frames again. The command skips that pass and keeps the note.
- **Memory.** The fields come at twice the frame rate, so the memory estimate of ADR 0337 runs
  again with twice the rate before the second pass. Too little memory leaves the fields out with
  a note in the summary, instead of losing the verdict on the frames.

## Risks / Trade-offs

- [An interlaced file the model admits takes longer: 16.1 s instead of 4.9 s
  on a remuxed real clip, ADR 0364] → A file measured once is not affected.
- [The fields fail still detail one row high, which a viewer on a progressive screen may not
  see] → The failure says it was found in the fields, and the report names the model as an
  assumption about the player.
- [Two passes read the file twice, and it may change in between] → The command already reads
  the file again after the analysis and the stills and gives no verdict when its bytes changed.
  It now does so after both passes, so a change still there at the end is caught; a change
  undone before that read is not, as with one pass.

## Migration Plan

None before the first release ([ADR 0357](../../../../docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md)):
`--presentation` goes with no alias.

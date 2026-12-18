## Context

`time_range::beyond_the_file` refuses a range whose start or end is after the end of the file,
after decoding. The end is only known then (`Decoded::end`), because many containers state no
length or a wrong one.

## Goals / Non-Goals

**Goals:**

- Check exactly the frames a `--to` after the end asked for that exist.
- State the end of the file as the end of the range in every output.

**Non-Goals:**

- Learning the length before decoding. Many formats state none, and the check measures it.
- A `--duration` option; ADR 0154 rejected a start and a length.

## Decisions

- `time_range::starts_after_the_file` replaces `beyond_the_file`: only a range that starts at or
  after the end gives no verdict.
- `time_range::stated` clamps `to` to the end when the end is known, and marks the stated range
  as ending at the file end. A range without `--to` already ends there.
- `report::TimeRange` carries `ends_at_the_file_end`, skipped by serde and the schema, so the
  summary's brief words and the HTML sentences can say "where the file ends" without a new JSON
  field.

## Risks / Trade-offs

- A `--to` after the end still decodes the whole file, so it takes as long as a whole-file check.
  The verdict arrives, which is the point of the change.
- The margin after the range is stated as asked even though no frames follow the end, as it
  already is for a range without `--to`.

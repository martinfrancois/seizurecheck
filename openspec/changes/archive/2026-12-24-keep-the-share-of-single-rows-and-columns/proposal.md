# Proposal

## Why

[Issue 930](https://github.com/martinfrancois/seizurecheck/issues/930): seizurecheck repeats whole rows or columns
to make pixels square and to enlarge a smaller picture. From 720 to 1080 lines every second row was repeated,
so a flash in the other rows counted with a third of the picture and not half. Such a flash could pass.

## What Changes

- The repeated rows and columns are spread so that a flash in every second one, or in any other one up to every
  eighth, keeps its share of the picture.
- The pattern check still reads the picture with evenly spaced rows and columns.
- The analysis version of every rule set goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on which rows and columns are repeated, and the scenarios that name repeated
  columns.

## Impact

`crates/seizurecheck-decode/src/pixel_shape.rs` chooses the rows and columns, and `Frame` in the core says where
the picture for the pattern check is. Videos of square pixels and one
size are read as before.

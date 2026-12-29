# Proposal

## Why

The report promises that an identifier keeps its meaning in every later release. Nothing said what happens when the
thing it names is gone, for example a reading that another one replaces. A program could rely on finding it, and a
maintainer could not tell whether its end needs a new major version.

## What Changes

- A new requirement says which identifiers can stop appearing, and what a rename or a removal raises.
- The descriptions in the JSON Schema say that an entry can stop appearing.
- The reports stay as they are.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: identifiers and fixed values that a later release no longer writes.

## Impact

None on a report. A program must not rely on finding a certain interpretation, evidence note or entry of
`not_covered`.

# Proposal

## Why

In 8-bit SDR video checked on several threads, a row counted as one that may hold flat stripes only
from 11 transitions on. The exact check, which one thread uses, asks for five. So a report could
leave out the interpretation `bounded-flat-stripe-turns` on several threads and name it on one.

## What Changes

Both ways take the limit from the least number of stripe pairs. The specification states the case
of flat rows with few edges. The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and
NHK/JBA go up by one, because a report can change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis` names flat steps with few edges in a row among the cases that get the same result
  on any number of threads.

## Impact

The change affects the scan of rows on quantized levels in the core. The command, the options and
the report's format stay the same.

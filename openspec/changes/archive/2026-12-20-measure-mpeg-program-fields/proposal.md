## Why

An MPEG program stream often holds several pictures in one packet. Only the first
picture that begins there has a presentation time. The field pass skips such files,
so a flash between fields goes unreported. See [issue 614](https://github.com/martinfrancois/seizurecheck/issues/614).

## What changes

Use the MPEG-2 sequence period and the recorded presentation times to measure fields
in program streams. Refuse the field measurement when those clocks disagree. Keep
the frame measurement and any failures the fields already showed.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `field-presentation` reads the timing of MPEG-2 frame pictures in program streams.

## Impact

The decoder and CLI gain tests for reordered pictures and packets with multiple
pictures. The new measurement affects all six analysis versions. The report already
names the MPEG-2 sequence as an interval origin.

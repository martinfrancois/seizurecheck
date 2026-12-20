## Context

`DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS` in `viewing_condition.rs` holds the
nearest default distance. `Band::new` turns it into the fine limit, the report's mapping into
the nearest distance it records, and a size shown at into CSS pixels.

## Goals / Non-Goals

**Goals:** stripes inside the band from 3 picture heights count by default; both ends of the
default band come from one published table; the report says which distances it assumed.

**Non-Goals:** a change under a stated viewing condition; a change of the band in cycles per
degree or of the widening of its ends; a distance that follows the video's resolution.

## Decisions

- The constant goes from 32 to 30 tenths of a picture height. Every place that reads it follows:
  the fine limit, the cycles per degree a failure gives, the recorded nearest distance and the
  3,240 CSS pixels of a size shown at.
- The fine limit keeps its test, `16 * (per16 + 1) > pmin256`. With `pmin256` at 783 a chain of
  exactly 3 pixels a pair counts at 1920 x 1080. ADR 0431 records that consequence.

## Risks / Trade-offs

- Stripes at the fine end of ordinary pictures can now count. The real-footage results and the
  Trace media show which recorded verdicts move, and ADR 0431 lists them.

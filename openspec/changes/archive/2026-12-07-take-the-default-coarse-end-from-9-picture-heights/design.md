## Context

`Band::new` in `pattern/band.rs` computes the pixels per degree once per video and from
it the shortest period, the longest period and the longest period along a scan line. Under the
default viewing condition one distance, 3.2 picture heights, gave all three.

## Goals / Non-Goals

**Goals:** coarse stripes that have the pairs, the area, the contrast and the time on screen of
a pattern rule fail by default; no picture pinned as a failure passes; the report says which distances
it assumed; no second scan.

**Non-Goals:** another band in cycles per degree; a change under a stated viewing condition; a
viewer closer than 3.2 or further away than 9 picture heights, which stays a documented limit.

## Decisions

- The band keeps one pair of limits. By default the coarse limit is computed from the pixels per
  degree at 9 picture heights, and the fine limit and the tile stay as they were.
- `Band` keeps the pixels per degree of the farthest default distance as an option, which is
  `None` under a stated viewing condition. A stripe period carries the cycles per degree from
  it in the same way, so the report can print both figures.
- The far distance is one constant in `viewing_condition.rs`, next to the near one. The band and
  the report's mapping read it there.

## Risks / Trade-offs

- Coarse regular structure in ordinary pictures can now count. The real-footage results show
  which recorded verdicts move, and ADR 0339 lists them.
- The default no longer describes one viewer. The report gives both distances and both figures.

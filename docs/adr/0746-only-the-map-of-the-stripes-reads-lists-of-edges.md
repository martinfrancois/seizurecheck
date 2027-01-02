---
status: accepted
date: 2027-01-02
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Only the map of the stripes reads lists of edges

## Context and Problem Statement

The pattern check reads rows, columns and both diagonals of a frame and looks for strong runs: regular stripes with
enough pairs for a pattern. First it bounds the area that the strong runs cover. Only a frame that exceeds the limit
goes on to a map, which shows each stripe.

The scan of [ADR 0402](0402-quantized-row-major-pattern-bounding-and-compaction.md) kept a list of all edges for each
line, and a probe then searched the lists of the lines with enough edges. In a feature film the grain makes many edges,
but most lists hold no strong run. Filling them, working out the places of their edges and probing them took most of
the time of the search. In a dense passage of a film, two thirds of the time of the pattern check went to frames that
read every line and then stayed within the limit. Nobody read their edges again. Can the area come from the runs alone?

## Decision Drivers

* The reports stay byte-identical: the same runs, the same frames above the limit and the same maps.
* No strong run may be left out, and a bound may never be lower than what the old search proved.
* The whole check takes fewer instructions and fewer clock cycles. Fewer instructions alone don't count.
* A processor without AVX2 takes the way it takes today and is not slower.

## Considered Options

* Strong runs alone, and lists only for a frame that goes on to the map
* Fill the lists of all lines in the kernel, strip by strip
* Write lists from a log at the end, for the lines that may hold a strong run

## Decision Outcome

Chosen option: "Strong runs alone, and lists only for a frame that goes on to the map", because it is the only one of
the three that saves clock cycles.

* A kernel with AVX2, the sift in `pattern/scan_q/sift.rs`, reads 16 lines at a time and gives the strong runs of each,
  with both ends and whether the run is fine enough for a pattern. It also names the rows that may hold a plateau.
* `pattern/scan/strong_lines.rs` works out the area from these runs. All runs are known by then, so the search no longer
  orders the lines by promise and no longer tests after each of them whether it may stop.
* If part of the lines proves too little, the sift reads only the lines that were left out, and their runs join those
  that are known.
* If a rule exceeds the limit, the full scan fills the lists for the map, as before. Such a frame is read twice. They
  are few, because after one of them the next frames go straight to the map
  ([ADR 0700](0700-a-search-reads-every-line-at-once-where-the-frame-before-needed-them.md)).
* A search that has to prove a frame empty fills the lists only if the frame has a few short strong runs. Only then can
  the cache of edges show that they make no pattern.
* The old search stays for processors without AVX2, for planes without 16-bit levels and for very small or very large
  frames.

### Consequences

Measured on one-minute passages of a feature film at 1080p with all six rule sets, 4 threads on reserved performance
cores, two rounds in opposite order, every report identical:

| Passage | Instructions | Clock cycles |
| --- | ---: | ---: |
| dense | -29.2% and -29.7% | -20.9% and -22.9% |
| sparse | -11.7% and -11.8% | -9.8% and -9.0% |
| most stripes | -5.8% and -5.4% | -3.7% and -7.1% |

* Good, because the check of most passages gets clearly faster, the more so the more frames stay within the limit.
* Good, because the dense passage holds 0.2 GiB less at its highest point.
* Neutral, because a passage where most frames go on to the map gains little. The map still reads lists.
* Bad, because there are now two searches that must agree, one with runs and one with lists.

### Confirmation

`a_search_with_a_sift_finds_what_lists_of_edges_show` in `crates/seizurecheck-core/src/pattern/scan/strong_lines.rs`
compares the search on random planes with the one that reads lists: which rules exceed the limit, the covered pixels, the
rows and columns with stripes, the plateaus, and whether part of the lines was enough. It also checks every group noted
as clean against the runs of all lines, and repeats each search with what the one before had noted.
`a_sift_finds_the_strong_runs_of_the_lists` in `pattern/scan_q/sift.rs` compares the runs themselves.

## Pros and Cons of the Options

### Strong runs alone, and lists only for a frame that goes on to the map

The kernel follows each line to its end and keeps only the strong runs. A second scan fills the lists for the map.

* Good, because nothing is written for a line without a strong run.
* Good, because the area is exact for every frame within the limit, where the old search often stopped at a bound.
* Bad, because a frame above the limit is read a second time for its lists.

### Fill the lists of all lines in the kernel, strip by strip

The kernel settles the place of each edge while its samples are near and pushes it to the list of its line.

* Good, because every frame is read once, and the map finds its lists.
* Bad, because the ends of about 8,000 lists are spread over more memory than the second cache holds. The whole check
  took 4 to 10% fewer instructions, but 0.3 to 2.6% more clock cycles.

### Write lists from a log at the end, for the lines that may hold a strong run

The kernel logs its edges strip by strip. Once all lines are read, it writes a list for each line that may hold a strong
run.

* Good, because most lines get no list.
* Bad, because the list needs two samples of each edge, whose rows have left the caches by then. This was the largest
  source of cache misses in the search. The whole check took 2 to 7% fewer instructions and as many clock cycles as before.

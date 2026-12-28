---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A search for stripes reads every line at once where the frame before needed them

## Context and Problem Statement

The pass over bounds first searches half of the lines of a frame for stripes. Where a bound on what
the other lines can add stays under the area limit, the frame is settled. Otherwise the search reads
the other lines too, and often draws a map of all stripes after that. The half was then work on top.

Counted on ten passages of a feature film (15,174 frames, all six rule sets), half of the lines was
too little in one of five searches, and those took almost half of the processor time of all. What a
frame needs is known only after its half was searched. Nothing in the frame itself tells it sooner:
the number of candidate lines finds only 37% of these frames, as
[the list of rejected attempts](../performance.md) records. How can a search know at its start?

## Decision Drivers

* The report must not depend on the guess, on the number of threads or on their timing.
* A wrong guess may cost little.
* No more memory.

## Considered Options

* Follow what the frame before needed
* Follow the number of candidate lines in the frame
* Always half of the lines first

## Decision Outcome

Chosen option: "Follow what the frame before needed", because frames of one shot need the same. In
the ten passages half of the lines left 4,948 searches open for every rule set they served, and 4,754
of these followed another one. In 344 more searches it settled only one of two rule sets. A search
counts them as too little as well, because the other rule set still needs every line.

* A search that began with half of the lines records whether that was too little, with the number of
  its frame. Only the newest frame counts. Frames end out of order, and an older one says nothing
  new.
* After a frame where the half was too little, a search reads every line at once.
* A search that reads every line doesn't show whether half of them would do. So after such a frame,
  every 16th search starts with the half all the same. Searches are counted, not frames, because a
  repeated picture gets no search. In animation where every picture is shown twice, a rule by the
  number of the frame could meet only repeated pictures.
* A frame can be searched twice, for two groups of rule sets. The second search follows the first
  one of the same frame, not the frame before. Where the first needed the map, the second draws it
  without the bound that comes before it.
* The guess changes only the order of the work. Each of the three ways may end with a proof that the
  area stays under the limit, with the map itself, or without a result. Without one, the detailed
  pass decides. This holds for any sequence of guesses, so nothing has to wait for the frame before.
* The warning about a pattern that was not counted doesn't depend on the guess either. A bound from
  half of the lines doesn't count the pixels that the tile tests drop. Where a frame beside it needs
  that count, it is made up later.
* Only the scans of SDR video say whether half of the lines was too little. For other video, the
  first search of a frame starts with half of the lines wherever it may, as before.

### Consequences

* Good, because the lines of a frame that needs them all are read once, side by side.
* Bad, because after a wrong guess every line of a frame is read where half of them would do.
* Bad, because the scan for two rule sets at once now starts with half of the lines only where the
  search before it on the same frame was content with half. So it takes the last steps that
  [ADR 0497](0497-the-release-check-sees-the-shared-pattern-scan-run.md) counts less often. On
  `tears-of-steel-credits-crawl.mov` it never does, where it did on 172 frames before. That check
  uses `big-buck-bunny-fade-to-black-1080p30.mp4` instead: on four threads 175 scans read part of
  the lines first, 160 knew of unchanged lines and 64 left some out, the same as before this
  decision. It does so from 4.5 GB of stated memory on, but not with 3.5 GB. The generated clip of
  the check has stripes that Ofcom's display shows with too little contrast, and so still takes
  all four steps.
* Bad, because which lines are read now depends on when frames end, so the counts of the shared scan
  differ a little from run to run. The report doesn't.

### Confirmation

`random_patterns_are_the_same_however_each_scan_reads_them` in
`crates/seizurecheck-core/src/analysis.rs` draws the way of each search at random and compares the
result with that of an analysis without the pass over bounds. The pictures hold random patches of
stripes, among them ones that only NHK/JBA sees, and some stay where they are when another one
changes. `stripes_that_stay_count_when_others_come` beside it does the same with stripes that add up
to more than a limit only with later ones beside them.
`a_search_reads_every_line_at_once_after_one_that_needed_them`,
`now_and_then_a_search_tries_whether_part_of_the_lines_is_enough_again` and
`what_a_search_needed_follows_from_what_it_found` in
`crates/seizurecheck-core/src/analysis/pattern_async.rs` check the guess,
`a_job_reads_as_the_searches_before_it_needed` beside them checks that a search follows it, and
`a_scan_says_whether_part_of_the_lines_was_too_little` in
`crates/seizurecheck-core/src/pattern/detector/bounds.rs` checks what it rests on.

## Pros and Cons of the Options

### Follow what the frame before needed

The newest frame that was searched by half decides for the frames after it.

* Good, because it costs two numbers shared by the threads and no look at the picture.
* Bad, because it is wrong at a cut, and late when a pattern leaves: until one search in 16
  tries the half again.

### Follow the number of candidate lines in the frame

The search counts the lines that could hold a pattern in the half and decides then.

* Good, because it needs nothing from other frames.
* Bad, because busy frames have many such lines whether they hold patterns or not. It would save at
  most 0.9% of the search.

### Always half of the lines first

Every search starts with half of the lines.

* Good, because the cost of a frame depends on that frame alone.
* Bad, because where the half is too little, it was read for nothing.

## More Information

Instructions of the whole command with all six rule sets on four threads, counted with Valgrind on a
hosted Linux runner, in thousand millions. Without the change is
[state 5](../performance.md#states-of-the-code-between-070-and-100), with it the same code
and an earlier form of this change. The JSON reports of both are the same:

| Clip | Without | With | |
| --- | ---: | ---: | ---: |
| `tears-of-steel-bridge-daylight.mov` | 65.5 | 58.2 | -11.2% |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 149.1 | 139.7 | -6.3% |
| `tears-of-steel-street-pan.mov` | 73.5 | 71.9 | -2.2% |
| `sintel-credits-slow-fade.mkv` | 44.9 | 44.9 | 0.0% |

In the last clip half of the lines is always enough. On the feature film the counts promise less,
about 2% of the processor time, because other parts of the analysis take more of it there.

Look at this again when a search for one frame costs so little that a wrong guess matters, or when
the half of the lines gets a bound that settles most frames.

---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pixels that turned together share one red history

## Context and Problem Statement

The count of gradual red changes
([ADR 0280](0280-count-synchronized-single-channel-red-excursions.md),
[ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md)) asks which
pixels have the same newest transitions: the same frames of crossing and the same frames of origin.
Each count kept the seven newest pairs of every pixel, 56 bytes per pixel, and eleven pairs, 88
bytes, under NHK/JBA. An analysis under all six rule sets holds several such counts.
[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) asks for less memory per pixel,
and [issue 374](https://github.com/martinfrancois/seizurecheck/issues/374) needs a second list of
transitions for some pixels, which would double the lists.

The count measures an area only where many pixels have the same list. How can those pixels hold it
once, with the same count, area and marks in every frame?

## Decision Drivers

* Every report stays the same byte for byte, on any number of threads.
* The memory has a bound that no content exceeds, noise included.
* An entry of a table that is dropped or used again must never change what a pixel's number means.
* The analysis gets no slower.
* A second count can point into the same table.

## Considered Options

* A number per pixel into a table of shared lists, kept only as far as a later count can use them
* The same table with every list in full
* A hash of the list per pixel
* Frame numbers of 16 bits in each pixel's own list

## Decision Outcome

Chosen option: "A number per pixel into a table of shared lists, kept only as far as a later count
can use them", because it takes 4 bytes per pixel for a list of any length, and the table stays small
on every content.

`crates/seizurecheck-core/src/analysis/red_histories.rs` holds the table. An entry is one transition,
the number of the entry with the transitions before it, and how many transitions the list has from
there on. At each frame the pixels with a transition are sorted into groups with the same list and
the same new origin, each group is measured once, and each group gets one new entry.

The rest of this section shows why no result changes. A **cohort of n** is all pixels with the same
n newest transitions, where the oldest of the n started inside the counting window. A cohort counts
when it is over the area limit. A pixel's next transition starts where the one before crossed or
later, so the origins of a list are in the order of its dates.

**Dropping old entries.** The entries of a date go once the date has left the window, and their
numbers are not given out again. A pixel that still holds such a number has its newest transition
outside the window. Its next transition starts a new list, whatever the old one held, because the
count continues a list only from a date inside the window. A list that is still in use can end in
dropped entries. A transition that crossed before the window also started before it, so no cohort
that counts reaches that far.

**Numbering again.** Once the oldest entry's number passes 2^31, the entries are numbered from 1.
Every number in the pixels and in the table goes down by the same amount, held at 0. The numbers of
dropped entries are at most that amount, so they become 0, which means no transition. The others stay
different and keep their order.

**Shortening a list.** A list keeps its n newest transitions, where n is the largest number for which
its pixels were in a cohort of n over the limit at the date of its newest transition. Take a cohort
that counts at a later frame and reaches back over this date to m transitions from it on. Its pixels
have had those m transitions in common since this date, so at this date they were all in one cohort of
m. That cohort had at least as many pixels in every window, and its oldest transition started inside
today's window, because the window only moves forward. So it was over the limit and m is at most n.
The transitions left out decide no later cohort. A pixel with a shortened list can't enter a cohort
that it was not in before: the places left out are empty and match no transition.

**Runs that merge.** Under ISO 9241-391 a transition refreshes the one two before it when that one is
close enough, and then only the newest earlier transition stays. This looks at the two newest dates
of a list. So a list under such a rule always keeps its newest transition, and the second when its
date is not before the oldest frame a transition of this date can merge into. That frame never moves
back either, so a second date before it can't merge later. The second count of
[ADR 0456](0456-iso-counts-short-bursts-and-merges-fast-flashes.md), without the merge, starts from a
copy of the table and the numbers.

**The size of the table.** Without a merge, a new entry needs a cohort over the limit. The cohorts of
one length have no pixel in common, so at one date there are at most as many entries as the frame can
hold areas of the limit's size, for each of the seven or eleven lengths. At 1920 by 1080, with the
341 by 256 pixels of WCAG's window, that is 95 for each length. A merge adds the lists of one and two
transitions, which differ only by dates and origins inside the window.

### Consequences

* Good, because a count holds 4 bytes per pixel in place of 56 or 88, and a table of a few entries
  per frame where the picture flashes as a whole.
* Good, because the count no longer needs to know which of its lists are out of date: an old number
  says so by itself.
* Good, because a second plane of numbers can point into the same table, as
  [issue 374](https://github.com/martinfrancois/seizurecheck/issues/374) needs. `Histories::make_room`
  takes all planes that do.
* Bad, because the count is right only while the window and the merge interval never move back. Both
  follow the presentation times, which only go up.
* Bad, because the groups of a frame need a list of the stretches of their pixels while the frame is
  counted, 24 bytes for each stretch. Where every pixel differs from its neighbour, that is 24 bytes
  per pixel with a transition. The lists it replaces took 72.

### Confirmation

`shared_histories_count_like_a_list_for_each_pixel` and
`shared_histories_count_like_lists_under_both_iso_readings` in
`crates/seizurecheck-core/src/analysis/red_cohorts.rs` compare the count, the area and the merge mark
at every frame with a count that keeps a full list for each pixel, on random transitions, for each
kind of rule set and each way the analysis hands the transitions over. One of the tables starts
three numbers before 2^31. `shared_histories_gathered_on_four_threads_count_like_lists` does so on
frames large enough that their parts are recorded side by side. `pixels_that_turn_together_hold_one_history` and
`histories_too_rare_for_a_cohort_take_no_entry` hold the sizes. The pinned digests are unchanged.

## Pros and Cons of the Options

### A number per pixel into a table of shared lists, kept only as far as a later count can use them

The option chosen, described above.

* Good, because noise, where nearly every pixel has a list of its own, leaves no entry without a
  merge.
* Bad, because the shortening needs the argument above.

### The same table with every list in full

Every list that any pixel has gets its entries.

* Good, because there is nothing to argue about later cohorts.
* Bad, because on noise the table takes an entry of 16 bytes for each transition of each pixel, more
  than the lists it replaces.

### A hash of the list per pixel

Each pixel holds a hash of its transitions, and equal hashes count as equal lists.

* Good, because there is no table.
* Bad, because two lists with one hash would count as one cohort, so a verdict would rest on chance.
* Bad, because the origin of the oldest transition can't be read from a hash.

### Frame numbers of 16 bits in each pixel's own list

Each pixel keeps its list, with frame numbers counted from a base that moves.

* Good, because pixels stay independent of each other.
* Bad, because it halves the memory where the table takes 14 times less.
* Bad, because every pixel's list needs a pass each time the base moves.

## More Information

Peak memory of the release build in one pass under all six rule sets, on 24 December 2026 with
`--threads 4 --memory 3800MB --no-html --json`, at 1920 by 1080, one run each on a machine shared
with other work. The table was taken on version 0.6.0, before its last fix, which changes the search for
patterns only. "Before" is the program without this change, "after" also holds the changes of issues
[824](https://github.com/martinfrancois/seizurecheck/issues/824) and
[825](https://github.com/martinfrancois/seizurecheck/issues/825), which leave the analysis at this size
and without a stated screen as it is. The clips are those of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md), and 3 seconds
in which the whole picture turns red and black at every frame. The reports before and after are the
same byte for byte.

| Clip | Before | After |
| --- | ---: | ---: |
| red and black, 30 per second | 2,198 MiB | 1,980 MiB |
| flashing video, 24 per second | 1,987 MiB | 1,580 MiB |
| stripes, 10-bit, 60 per second | 3,187 MiB | 2,770 MiB |
| meadow, 60 per second | 2,215 MiB | 2,216 MiB |
| fast cuts, 30 per second | 1,924 MiB | 1,926 MiB |

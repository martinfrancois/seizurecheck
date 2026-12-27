---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pictures on the disk do not count as memory

## Context and Problem Statement

The parallel analysis keeps the pictures for the HTML report while it reads the video, so that nothing
is decoded twice for them. [ADR 0393](0393-keep-thumbnails-for-the-html-report.md) lets them take the
memory that is left after reserving space for the analysis, at most 4 GiB, and drops the oldest beyond
that. A dropped picture is decoded again after the analysis.

Since [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
the pictures wait on the disk, but the limit stayed. With all six rule sets at 1080p on 24 threads, the
analysis reserves 16.8 GB and 0.7 GB for longer queues. On a computer with 20 to 21 GB free, 2.5 to 3.5 GB
are left for the pictures. Those of a two-hour film took at most 3.9 GB, by what the check wrote to the
disk. Some of its pictures were decoded again, which took 2.5 s, probably because the oldest had been
dropped. With less free memory it is more. What limits the pictures on the disk?

## Decision Drivers

* No part of a video is decoded twice while its pictures have room.
* The memory stays within `--memory` and what the system can give, also when the disk fills up
  ([ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md)).
* A disk that fills up costs no still frame that the report had before.

## Considered Options

* No limit while they wait on the disk
* A higher limit
* The limit as it is

## Decision Outcome

Chosen option: "No limit while they wait on the disk", because the room on the disk limits them there
already: a write that fails is noticed and handled.

* Pictures count against the memory set aside for them only while they take memory: because no folder
  took a file, because the disk filled up, or because the file lies in a file system in memory. Linux says
  so for `tmpfs` and `ramfs`. The command asks through `rustix`, which `tempfile` brings in already, as the
  standard library has no call for it.
* When the disk fills up during the analysis, the oldest pictures are dropped until the others fit in
  that memory, and only then the others move there. The dropped ones are decoded again after the
  analysis, as before.
* Once the video is read, pictures that have left a full disk can get a file again: when one finds no room
  in memory, or when eight or more are read again. Most of those that filled the disk may be gone, and
  leaving it freed the room of the others.
* When an HTML report or a picture finds no room and the memory has none for the pictures, they move
  together in the file, over the gaps that dropped ones left, and the write is tried again. A picture that
  can't be written to its new place stays in memory, even over the limit. A new picture that still finds no
  room waits in memory if that has room for it alone. A JSON report that finds no room still takes the
  pictures off the disk altogether.
* When less memory is left beside the analysis than one decoded picture takes, 12.4 MB at 1080p, no first or
  last frame of a flash failure is kept while the video is read. A frame that waits to be scaled takes memory
  wherever its picture goes.

### Consequences

* Good, because the pictures of a long video are decoded once, also with little memory to spare.
* Bad, because more pictures wait on the disk, also those that no failure needs in the end. The file only
  shrinks when a report or a picture finds no room. A disk that is nearly full fills up earlier, and other programs
  notice it.
* Bad, because systems other than Linux aren't asked where the file lies. They have no folder for temporary
  files in memory by default.

### Confirmation

`pictures_on_the_disk_are_all_kept_whatever_memory_is_set_aside`,
`a_disk_that_fills_up_costs_only_the_oldest_pictures` and
`pictures_in_memory_keep_to_the_memory_set_aside` in `crates/seizurecheck-cli/src/stills.rs`, and in
`crates/seizurecheck-cli/src/waiting.rs`:

* `pictures_dropped_on_a_full_disk_make_room_in_memory_before_the_others_move`
* `pictures_that_left_a_full_disk_get_a_file_again_after_the_analysis`
* `a_report_gets_the_room_of_dropped_pictures_when_the_memory_has_none`
* `pictures_that_come_after_the_analysis_use_all_the_room_there_is`
* `a_picture_that_cannot_be_moved_is_kept`
* `a_picture_without_room_on_the_disk_waits_in_memory_beside_the_file`
* `a_file_in_a_memory_file_system_counts_as_memory`

`pictures_without_room_in_memory_are_given_up_only_when_no_place_takes_the_report` in
`crates/seizurecheck-cli/src/command.rs` writes a report that has room only once the file is shorter.

## Pros and Cons of the Options

### No limit while they wait on the disk

The store asks where the pictures are before it drops one.

* Good, because it needs no number that a longer video or a larger picture can outgrow.
* Bad, because a video with failures throughout can fill a disk. Its report, a third larger than the
  pictures in it, would do the same.

### A higher limit

The same limit with 8 GiB in place of 4.

* Good, because one number changes.
* Bad, because the memory to spare still limits it, though the pictures take none.

### The limit as it is

Pictures on the disk count against the memory that is left, at most 4 GiB.

* Good, because the file of the pictures stays below 4 GiB.
* Bad, because a long film can decode a part a second time.

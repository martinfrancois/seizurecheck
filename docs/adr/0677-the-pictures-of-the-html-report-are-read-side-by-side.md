---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pictures of the HTML report are read side by side

## Context and Problem Statement

The still frames of the HTML report wait in one temporary file. Up to four helpers read and encode them
ahead of the writer ([ADR 0672](0672-the-pictures-of-the-html-report-are-encoded-ahead-of-the-writer.md)).
They took turns to read, because the store lent its file to one thread at a time. In a check of a two-hour film
with all six rule sets on 24 threads the report has 6.0 GB. Writing it still took about 7 s, with about one
processor busy at the end ([the measurement](../performance.md#writing-the-pictures-of-the-html-report)). How
do the helpers get their pictures sooner?

## Decision Drivers

* The report has the same bytes.
* The memory of the check does not grow with the report.
* The pictures can still leave a full disk when a report could not be written, before it is written again
  ([ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md)).

## Considered Options

* Every read names its place in the file, and reads share the store
* A file handle for each helper
* Read the file into the page cache before the report is written
* One read at a time, as it was

## Decision Outcome

Chosen option: "Every read names its place in the file, and reads share the store", because on Unix the
helpers then no longer wait for each other's reads. Writing a report of 5.8 GB took 4.4 to 9.5 s instead of
11.8 to 22.9 s in [a test of the writing alone](../performance.md#writing-the-pictures-of-the-html-report)
that read the pictures from the disk. For a whole check of a film it is not measured. Its pictures are probably
mostly still in memory at the end, so it probably gains less.

* The store of the pictures is behind a lock that many readers or one writer hold. A read of a picture holds it
  as a reader. Whatever adds, moves or drops pictures holds it alone, so no picture moves during a read.
* Up to eight threads help instead of four, now that they can read at the same time. At most two encoded
  pictures wait for each, and `--threads` still limits them. In the same test eight were faster than four
  in each of the four rounds, 3.3 to 7.9 s.
* On Windows a read that names its place also moves the place where the file is written next. Every write to
  the file therefore seeks first, as it did before.

### Consequences

* Good, because on Unix the system gets up to nine reads at once, from the eight helpers and the writer.
* Bad, because up to 16 pictures as text and 8 as PNG files are in memory while the report is written, up to
  about 47 MB for 16:9 video full of noise instead of 24 MB, and more for upright video. As before,
  `--memory` does not count it. With four threads three help, and it is less than before.
* Neutral, because Windows runs the reads of one handle one after the other, so reading at the same time gains
  nothing there. Eight helpers were timed on Linux only.
* Neutral, because a picture that is added waits for the reads that are under way. While the report is written
  none is added.

### Confirmation

In `crates/seizurecheck-cli/src/waiting.rs` the test `two_pictures_are_read_from_the_file_side_by_side` has two
reads that wait for each other, and `a_picture_written_after_a_read_lands_behind_the_others` writes to a real
file after a read, which on Windows moves the place of the next write. The other tests there read the pictures back after they moved, after they left the disk and
after the room of a dropped picture was used again.

## Pros and Cons of the Options

### Every read names its place in the file, and reads share the store

Unix has a call for it, and Windows another one.

* Good, because one handle is enough.
* Bad, because the two systems need code of their own.

### A file handle for each helper

Each helper opens the file and seeks in it on its own.

* Good, because the reads of several handles can run at once on Windows too.
* Bad, because each system needs its own way to open the file again, and a copied handle shares its place with
  the first one.

### Read the file into the page cache before the report is written

The system is asked near the end of the analysis to read the whole file.

* Good, because the pictures would then be read beside other work.
* Bad, because the system drops them again when memory is short, and a film has gigabytes of them.

### One read at a time, as it was

The lock lends the file to one thread.

* Bad, because the helpers wait for each other and for the disk.

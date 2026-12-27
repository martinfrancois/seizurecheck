---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pictures of the HTML report are encoded ahead of the writer

Narrowed by [ADR 0677](0677-the-pictures-of-the-html-report-are-read-side-by-side.md): the store
lets several threads read at once, so on Unix the helpers no longer read one after the other. Up to
eight threads help now, and at most two encoded pictures wait for each.

## Context and Problem Statement

The still frames of the HTML report wait in a temporary file until the report is written
([ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)).
One thread then read each picture, turned it into base64 text and wrote it. For a two-hour film with
all six rule sets the report has 6.0 GB, and at the end of the check only about half a processor was busy
for 7 s ([the measurement](../performance.md#writing-the-pictures-of-the-html-report)). How does the
report get its pictures sooner?

## Decision Drivers

* The report has the same bytes with any number of threads.
* The pictures stay out of the memory, as ADR 0642 wants it.
* A report that doesn't fit on the disk can be written again
  ([ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md)).

## Considered Options

* Helpers read and encode the pictures shortly before the writer needs them
* A helper only reads the file ahead
* Several threads write to places in the report worked out before
* One thread, as it was

## Decision Outcome

Chosen option: "Helpers read and encode the pictures shortly before the writer needs them", because it
takes both the waiting and the encoding off the thread that writes.

* Up to four threads help, and never more than `--threads` leaves beside the one that writes. With
  `--threads 1` nothing changes.
* The helpers take the pictures in the order of the report. At most 8 encoded pictures wait. Then
  the helpers wait for the writer.
* The writer never waits for a picture nobody has begun with. It reads and encodes that one itself,
  so the report is complete even when no helper could be started.
* When a helper can't read a picture, the writer tries it again and reports the error as before.

### Consequences

* Good, because a report of 2.7 GB whose pictures had to come from the disk was written in 2.7 to 3.4 s
  instead of 4.9 to 6.8 s, three times each in turn on a computer with little other work
  ([the measurement](../performance.md#writing-the-pictures-of-the-html-report)). Room for 16 pictures
  instead of 8 was no faster. On a hosted runner with a slow disk it saves only about 5%. The whole
  check of a film was not measured with it.
* Bad, because up to 8 pictures as text and 4 as PNG files are in memory while the report is
  written. A picture of 960 by 540 pixels full of noise is a PNG file of up to 1.6 MB, so that is about
  24 MB for 16:9 video, and it can be more for upright video. Usually the most memory was held long before. After a
  full disk, when the pictures wait in memory, it comes on top of them and `--memory` does not count it.
* Neutral, because the pictures are still read one after the other: the store lends its file to one
  thread at a time.

### Confirmation

The tests in `crates/seizurecheck-report/src/html/ahead.rs` compare the report with and without
helpers, let a picture fail, fill the disk several times and write again, and hold the writer back
at every picture while they count the pictures read.

## Pros and Cons of the Options

### Helpers read and encode the pictures shortly before the writer needs them

Each picture of the page has a place for its text, which a helper fills and the writer empties.

* Good, because the order of the report decides what is read next.
* Bad, because the threads have to agree about each picture.

### A helper only reads the file ahead

A thread reads the temporary file from start to end, so that the system has it in memory.

* Good, because it is a few lines.
* Bad, because the file is in the order of the film and the report in the order of the rule sets. On
  a computer with little free memory the system drops pictures again before they are used.
* Bad, because the encoding stays on the thread that writes.

### Several threads write to places in the report worked out before

The length of every part is known before, so each thread could write its part to its own place.

* Good, because the writing itself would be shared out too.
* Bad, because the report also goes to writers that have no places, such as a pipe.
* Bad, because it was slower in a script of 2026-12-27 that only reads, encodes and writes: 6.9 and 7.4 s
  for 3 GB of pictures, against 4.9 and 5.4 s when helpers only read the file ahead. The computer had
  24 threads and other work, and the pictures had to come from the disk.

### One thread, as it was

The thread that writes also reads and encodes.

* Good, because nothing is added.
* Bad, because a long film waits for its disk at the very end.

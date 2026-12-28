---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The analysis starts beside the first fingerprint

Narrowed by [ADR 0675](0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md): with 4 threads
or more the marked pixels can still be counted while the HTML report is written. The last fingerprint
then starts when that count is over.

## Context and Problem Statement

A check reads the whole file for its SHA3-256 fingerprint, then reads it for the analysis, and
takes the fingerprint again at the end
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)). The
two fingerprints prove that the verdict belongs to the bytes that the report names. SHA3-256 of a
whole file takes one thread, however many the computer has. So the first one delays the check of a
film of 4.6 GB by about 7 seconds, and the last one can hold up the end by as much
([issue 1009](https://github.com/martinfrancois/seizurecheck/issues/1009)). Can the wait get
shorter without another fingerprint in the report and without giving up that proof?

Starting the fingerprint and the analysis side by side isn't enough. A part of the file could
change after the analysis read it and before the first fingerprint does. Both fingerprints would
then agree on bytes that nobody analysed.

## Decision Drivers

* A file that changes during the check is noticed in every case in which it is noticed today.
* The report keeps its fields and their values.
* A check that runs alone waits no longer than today, whatever the length of the file and the
  number of threads, also with the file on a hard disk or a network drive.
* Little more memory, whatever the length of the file.

## Considered Options

* Hash the blocks of the file first, on several threads, and take the fingerprint beside the
  analysis
* Let every read of the analysis go through a record of what the first fingerprint has read
* Compare size and modification time instead of the first fingerprint
* Take another fingerprint that several threads can work on, or a faster one

## Decision Outcome

Chosen option: "Hash the blocks of the file first, on several threads, and take the fingerprint
beside the analysis", because it removes most of the wait with the same proof, and no reader of the
video has to change.

* **First,** one thread reads the file from start to end, and up to 8 others take the SHA3-256
  digest of each block of 1 MiB. Only then does the analysis start.
* **Beside the analysis,** one thread reads the file again and takes the fingerprint of the report,
  and a second takes the digest of each block once more. They must be the ones from before the
  analysis, so the fingerprint is that of the same bytes. The report waits for it.
* **Last,** after the last read of the video, the blocks are hashed as at the start and compared.
  Every read of the analysis lies between two digests of the same block that agree, as today.
* **A difference** at any of these points gives exit code 3 and the message of today.
* **One reader in the order of the file.** Several threads that each read their own part would make
  a hard disk seek and a network drive slower.
* **The order of today stays** in three cases, where the whole fingerprint is taken before the
  analysis and again at the end: with one or two threads, which gain nothing, for a file up to 16
  MiB, whose fingerprint takes a few hundredths of a second, and for a file larger than half of the
  memory available at the start of the run. The file is read once more than today. While it fits
  into the memory that the system keeps files in, that costs no second trip to the disk. Half is
  for the file, and the other half for the analysis.

### Consequences

* Good, because a check of the first ten seconds of a film of 4.6 GB takes 8.5 s instead of
  14.6 on 24 threads. On 4 threads, timed with `strace`, it takes 9.6 s instead of 15.0. Nearly all of
  that time is the fingerprint.
* Good, because nothing that opens or reads the video changes, so no reader can be forgotten.
* Bad, because the processor hashes the file four times instead of twice, about 3 to 3.5
  core-seconds more for each GB. Where checks run side by side and keep every processor busy, or an
  analysis keeps all of its three threads busy, the check can take longer than today. `--threads 1`
  or `--threads 2` keeps the order of today.
* Bad, because several checks at once each count the same free memory. Their files can push each
  other out of it, and the disk then reads them once more. The same holds for a drive that the
  system keeps nothing of. In these cases and in those of the point above, a file can wait longer
  than today.
* Bad, because a file larger than half of the free memory waits as long as today. An hour of ProRes
  of 55 GB would need 110 GB of free memory.
* Neutral for the memory: one digest of 32 bytes for each MiB of the file, 0.14 MB for a film of
  4.6 GB, and three blocks of 1 MiB beside the analysis. At the start and at the end, when no
  analysis runs, there are two blocks more than threads that hash, of which there are no more than
  8. The 160 MB that every estimate counts for the program cover this
  ([ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md)).
* Neutral, because a change that is undone before the next look still goes unnoticed, as today.

### Confirmation

The tests in `crates/seizurecheck-cli/src/fingerprint.rs` change the first, a middle and the last
block and the length of a file, before the fingerprint reads it and before the last look. A test in
`crates/seizurecheck-cli/tests/library.rs` changes a file during the analysis. Each expects exit
code 3. `docs/performance.md` has the times.

## Pros and Cons of the Options

### Hash the blocks of the file first, on several threads, and take the fingerprint beside the analysis

The way described above.

* Good, because it is about 200 lines in one module.
* Bad, because a short wait stays, because one thread reads for all others.

### Let every read of the analysis go through a record of what the first fingerprint has read

The analysis starts at once. Where the fingerprint hasn't been yet, the reader notes the digest of
the block it hands out, and the fingerprint compares it when it gets there.

* Good, because nothing waits, whatever the size of the file, and the file is read twice as today.
* Bad, because FFmpeg and the dozen places that look at a container themselves need a reader of the
  program's own. One that is forgotten would leave a gap in the proof without a word.
* Bad, because the reader and the fingerprint have to wait for each other in some cases, on every
  platform.

### Compare size and modification time instead of the first fingerprint

The program compares what the file system says before and after, and takes one fingerprint beside
the analysis.

* Good, because it saves a whole reading.
* Bad, because a write that keeps the time, or one on a file system with coarse times, isn't
  noticed. Today it is.

### Take another fingerprint that several threads can work on, or a faster one

ParallelHash256 hashes blocks on several threads. SHA-256 takes a third to a sixth of the time on
processors with instructions for it.

* Good, because the program gets simpler or stays as it is.
* Good, because `sha256sum`, `shasum` on macOS and `Get-FileHash` on Windows can check SHA-256, but
  not SHA3-256.
* Bad, because the value in the report changes, and
  [ADR 0027](0027-command-defaults-exit-codes-and-report.md) chose SHA3-256.
  martinfrancois decided on 2026-12-27 to keep SHA3-256, before version 1.0.0 fixes the field.
  [Reading the output](../reading-the-output.md) names a command that checks it.
* Bad, because no common tool can check a value of ParallelHash256.

## More Information

This record narrows ADR 0107.
[ADR 0421](0421-read-the-memory-allowance-before-hashing-the-video.md) reads the memory available
before the first hash, and this decision uses the same figure.
[ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md) has the exit
codes.

Look at this again when masters larger than half of the memory have to start faster. Then the
record of what the fingerprint has read is the way.

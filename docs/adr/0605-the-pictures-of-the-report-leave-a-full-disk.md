---
status: accepted
date: 2026-12-25
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pictures of the report leave a full disk

Narrowed by [ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md): for a ProRes
file that decodes on several threads, pictures that wait in memory leave room for those the decoder
threads hold.

Narrowed by [ADR 0674](0674-pictures-on-the-disk-do-not-count-as-memory.md): when the disk fills up during
the analysis, the oldest pictures are dropped until the others fit in memory, and are decoded again later.
After the analysis they can go back to the disk, and the file gets shorter when a report or a picture
finds no room and others were dropped before.

Narrowed by [ADR 0675](0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md): pictures
move into memory only when the count of the marked pixels is over, because it holds memory too.

## Context and Problem Statement

[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
keeps the pictures of the HTML report in a temporary file until the report is written, which took
4.1 GB of memory off a check of a two-hour film. The file lies in the folder of the report, so the
disk needs room for the pictures and the reports at the same time. When it has less, the file takes
the room the reports need, and the run ends with exit code 3
([issue 998](https://github.com/martinfrancois/seizurecheck/issues/998)).

The same clip, whose HTML report takes 42.4 MB and whose JSON report takes 0.4 MB, on disks of
limited size. In the runs with `--json` alone, no temporary folder took a file:

| Disk | Command | 0.6.0 | With ADR 0642 alone |
| ---: | --- | --- | --- |
| 57 MB | `--html` and `--json` | the verdict, both reports | exit code 3, no report |
| 57 MB | `--json` | the verdict, both reports | the verdict, the JSON report |
| 17 MB | `--json` | the verdict, the JSON report | exit code 3, no report |

In the last row a report nobody asked for costs the verdict, against
[ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md). What happens to the pictures
when the disk has no room for them and the reports?

## Decision Drivers

* A report nobody asked for never costs the verdict or a report that was asked for.
* A disk on which 0.6.0 wrote both reports gets both.
* Other programs write to the same disk during a check, and some file systems report their free room
  wrongly.
* The program keeps to `--memory` and to the memory the system can give it.
* On a disk with room, the memory and the time stay as ADR 0642 made them.

## Considered Options

* Pictures go into memory when a write fails
* Ask the disk for its free room before each picture
* Keep the pictures in a folder on another disk

## Decision Outcome

Chosen option: "Pictures go into memory when a write fails", because the failed write is the one sign
that is always right, and because it gives the disk all its room back before the reports are written
again.

* When a write to the file of the pictures or to a report fails, the pictures are read back into
  memory and the file is closed, which frees its room. The report is then written once more. The
  pictures don't go back to that disk in the same analysis.
* During the analysis the pictures may take the memory the analysis set aside for them, as in 0.6.0.
  Afterwards they may take what the system still has, and no more than the allowance of the process
  leaves: `--memory`, and what the system gave before the file was read. The free memory of a
  control group is not asked for a second time, because it counts the cached pages of the video
  ([ADR 0421](0421-read-the-memory-allowance-before-hashing-the-video.md)).
* When they need more than that, they stay on the disk while the HTML report nobody asked for tries
  the temporary folder. Only when no place takes the report are they given up. They are also given up
  when a picture finds room neither on the disk of the file nor in memory, or can't be read back. The HTML report then has no still
  frames, and a warning on standard error says so. The verdict, the marked pixels and the flash maps
  stay.
* When the JSON report could not be written, it is written again once the HTML report is complete
  and the pictures have left the disk. If it still has no room, the HTML report nobody asked for is
  removed, and is written again after the JSON report.
* A report in a folder that takes no file at all, because it doesn't exist or can't be written to,
  does not count as a full disk.
* The room of a picture that is no longer wanted takes the next picture, so pictures that are read
  again take little more room. The file never shrinks.
* The pictures of the fields of an interlaced video wait in the same file. They went to a second
  file, outside the folder of the report.

### Consequences

* Good, because a run on a nearly full disk gives the verdict and the reports that 0.6.0 gave,
  as long as the memory has room for the pictures.
* Good, because no library or system call for the free room is needed on three systems.
* Bad, because the disk is full for a moment before the pictures leave it, and another program that
  writes at that moment can fail.
* Bad, because a run that needs the way back takes the memory for its pictures after all, up to 4.1 GB
  for that film.
* Bad, because other processes in the same control group can take memory after the allowance was read,
  as ADR 0421 already accepts for the analysis.
* Bad, because a report without still frames keeps the sentences that point at them. The warning goes
  to standard error, and a person who gets only the report does not see it.

### Confirmation

`a_full_disk_costs_neither_the_verdict_nor_a_report_that_fits` in
`crates/seizurecheck-cli/tests/full_disk.rs` runs the program on a small file system in the three
cases of the table and compares the reports with those of a disk with room. `ci/run` provides the
file system. The tests in `crates/seizurecheck-cli/src/waiting.rs` do the same for the pictures alone
on every platform, with a file that fails after a number of bytes, and cover too little memory and a
file that can't be read back.

`pictures_without_room_in_memory_are_given_up_only_when_no_place_takes_the_report` in
`crates/seizurecheck-cli/src/command.rs` covers the reports on the small file system when the memory
has no room.

## Pros and Cons of the Options

### Pictures go into memory when a write fails

The file is used until something can't be written. Then the pictures are read back, the file goes,
and the write is tried again.

* Good, because it needs no guess about how large the reports will be.
* Good, because it also works when another program takes the last room.
* Bad, because it writes some gigabytes for nothing on a disk that was too small from the start.

### Ask the disk for its free room before each picture

The run compares the free room with what the reports will need, about four thirds of the pictures so
far, and keeps a picture in memory when that would no longer fit.

* Good, because the disk is never full because of the pictures.
* Bad, because the reports grow with every failure, so pictures written early can still be in the way
  later, and a way back is needed anyway.
* Bad, because the answer can be wrong or old when the reports are written.
* Bad, because it needs a dependency or unsafe code for each system.

### Keep the pictures in a folder on another disk

The file goes to `/var/tmp` or the temporary folder and not beside the report.

* Good, because the room of the report stays free where these are two disks.
* Bad, because most machines have one disk, or a temporary folder that is memory.

## More Information

* The runs of the table used 80 seconds of 640 by 360 pixels with noise and a flash of 1.2 s every
  4 s, `--rule-set ofcom --threads 4 --memory 3GB`, in a container whose output folder was a `tmpfs`
  of 55,896 or 16,564 KiB.
* Look at this again when a run shall also spare other programs a full disk, or when the report can
  say itself that it has no still frames.

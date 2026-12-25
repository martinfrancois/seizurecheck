---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Read the memory allowance before hashing the video

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
too little memory ends the run with code 3.

## Context and Problem Statement

[Issue 541](https://github.com/martinfrancois/seizurecheck/issues/541) asks whether reading
a large input leaves too little room for the analysis. Linux charges cached file pages to
the reader's control group. On Linux with cgroup v2, sysinfo 0.40.4 subtracts
`memory.current` from the group limit. That includes pages the kernel can reclaim.

In a [256 MiB container on Ubuntu 24.04](https://github.com/martinfrancois/seizurecheck/actions/runs/50537246590),
the CLI passed `av1-420-8.mp4`. Appending a 192 MiB MP4 `free` box left the 64 by 32 pictures
unchanged. Reading this copy put 201,330,688 bytes in `inactive_file`. The command refused it
with 0.0 GB available. Inside the same container, `--memory-mb 256` let it pass. The group
recorded no out-of-memory event. When should the command measure the allowance?

## Decision Drivers

* The command needs the digest of the whole input before decoding starts.
* A group with too little room for the pictures must still get a refusal.
* A retry must use the same allowance as the first attempt.

## Considered Options

* Read the allowance before hashing
* Add cached pages to the group's free memory

## Decision Outcome

Chosen option: "Read the allowance before hashing", because it excludes the effect of this
read while keeping the limits sysinfo checks on the process and its parent groups.

### Consequences

* Good, because padding the file no longer reduces the allowance during the hash.
* Bad, because other processes can claim memory between this reading and the analysis.

### Confirmation

Run the CLI on the decoder fixture above and a cold copy with the padding. With one thread
and HTML off, both must pass under 256 MiB. Repeat under 128 MiB, below the fixed 160 MB
in the estimate. Expect exit 2 with the available memory in the message.

The [repeat run](https://github.com/martinfrancois/seizurecheck/actions/runs/50537859340)
passed both files under 256 MiB with 201,330,688 bytes still in `inactive_file` after the
padded file. At 128 MiB the command reported 0.1 GB available and exited 2. Neither
group recorded an out-of-memory kill.

## Pros and Cons of the Options

### Read the allowance before hashing

Take one reading after checking the report paths. Pass it to each attempt.

* Good, because a retry needs no new system query.
* Bad, because pages already cached in the group still count against the allowance.

### Add cached pages to the group's free memory

Read Linux memory statistics after hashing and estimate how much the kernel can reclaim.

* Good, because the reading is closer to the time the analysis starts.
* Bad, because the group that limits the process can be an ancestor. Adding the current
  group's file usage to the smallest free figure misses the other groups' limits and
  assumes all those pages are reclaimable.

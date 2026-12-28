---
status: accepted
date: 2026-12-27
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Blocks from 128 KiB on get a mapping of their own under glibc

## Context and Problem Statement

Under Valgrind a seizurecheck built from source against glibc aborted in a few of several hundred
runs of the same check: `memory allocation of 150688 bytes failed`, exit code 134, with about 14 GB
free ([issue 1181](https://github.com/martinfrancois/seizurecheck/issues/1181)).

[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
raised `M_MMAP_THRESHOLD` to 1 MiB, and
[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
lowered it to 256 KiB. glibc takes blocks below the threshold from its arenas. When an arena can't
extend the free piece at its end, it gets new memory for the block and frees the old piece. If that
piece has 64 KiB or more, freeing it trims the arena to its spare memory (`M_TOP_PAD`, 128 KiB)
before the block is taken out. A block larger than that no longer fits, and glibc refuses it though
no system call failed.

- **The arena of a thread** gets there when its heap of 64 MiB is full. glibc then asks the main
  arena, so the program notices nothing.
- **The main arena** gets there when it couldn't grow in place once before. Valgrind brings this
  about by limiting that growth to 8 MB. Other code that moves the end of the program's heap, or a
  mapping that lies in its way, does the same. When both arenas refuse, Rust aborts the program.

glibc has confirmed the bug ([BZ #34882](https://sourceware.org/bugzilla/show_bug.cgi?id=34882)). The
report names version 2.35, and the trials below show it in 2.41 and 2.43. Which settings never let it
happen?

## Decision Drivers

* An ordinary request for memory never ends a check while there is memory.
* The peak memory and the processor time don't rise.
* As few settings of the allocator as will do.

## Considered Options

* A threshold of 128 KiB
* As much spare memory as the threshold
* No settings at all
* A trim threshold of twice the threshold for mappings

## Decision Outcome

Chosen option: "A threshold of 128 KiB", because it closes the gap with one setting, and time and peak
memory showed no difference to 256 KiB beyond the spread of the runs.

`configure_allocator` in `crates/seizurecheck-cli/src/memory.rs` names `M_MMAP_THRESHOLD` with glibc's own
default of 128 KiB and sets nothing else. For a block of 128 KiB or more, which no arena has free already,
glibc makes a mapping of its own. A smaller one always fits into the spare memory that a trim leaves.
`M_TRIM_THRESHOLD` is no longer set: naming one of the thresholds already stops glibc from raising both,
and 128 KiB is the default of that one too.

### Consequences

* Good, because an arena gets new memory only for blocks that fit into what a trim leaves.
* Good, because one setting is left of two.
* Neutral, because blocks from 128 to 256 KiB now cost a system call each to get and to give back.
  That was not measurable.
* Bad, because glibc still gets new memory for an arena when it can't make a mapping: when the system
  refuses one, and from 65,536 such mappings on. Linux often allows a process about as many mappings in
  all. With at least 128 KiB each they hold 8 GiB. With glibc and the limits of
  [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md) no whole
  film has been measured, so nothing shows that a check of one stays below. An intermediate build with musl
  peaked at 4.34 GiB on a film of two hours in HD ([Performance](../performance.md)).

### Confirmation

`cargo test -p seizurecheck-cli --test allocator` fills the heap of a thread, moves the end of the
program's own heap and asks for a block. It does so with the largest block below the threshold, with
one that never fits into what a trim leaves, and with the block of the aborted check. It fails when the
threshold is above 135,184 bytes and when an arena keeps less spare memory than the largest block needs.

## Pros and Cons of the Options

### A threshold of 128 KiB

`mallopt(M_MMAP_THRESHOLD, 128 KiB)` is the only setting. glibc never raises the threshold itself then.

* Good, because it is one setting, with the value glibc and its own spare memory start from.
* Good, because freed blocks from 128 KiB on go back to the system at once.
* Bad, because more blocks need system calls.

### As much spare memory as the threshold

`M_TOP_PAD` gets the value of the threshold, 256 KiB, so that a trim always leaves enough for a block.

* Good, because blocks up to 256 KiB still come from the arenas without a system call.
* Bad, because it needs two settings that must stay equal.
* Bad, because every arena may keep twice the spare memory.

### No settings at all

glibc raises both thresholds itself when a block with a mapping of its own is freed, up to 32 MiB and
64 MiB.

* Good, because there is nothing to maintain.
* Bad, because the arenas then keep the large buffers of every thread. When ADR 0642 named the thresholds,
  and freed some flash buffers earlier in the same step, a whole film went from 11.76 to 8.27 GiB.
* Bad, because the main arena can still refuse one size of block. After a mapping of just over 128 KiB is
  freed, the new memory for such a block just reaches the trim threshold. Another arena then gives the
  block. That is read from the source and didn't show in a trial.

### A trim threshold of twice the threshold for mappings

`M_TRIM_THRESHOLD` is 512 KiB with a threshold of 256 KiB, the way round that the report to glibc
names.

* Good, because the main arena no longer trims the new memory, so no block is refused in the end.
* Bad, because the arena of a thread still refuses a block when about 132 KiB or more are left at the end
  of its old heap. glibc then gives the new heap back at once, and the request goes to the main arena.
* Bad, because the main arena may keep up to 512 KiB, and two values must fit together.

## More Information

**The refusal.** A small program with the steps of the test, on glibc 2.41 and 2.43 for x86-64, with
the same results:

| `M_MMAP_THRESHOLD` | `M_TOP_PAD` | 131,048 bytes | 135,176 bytes | 150,688 bytes |
| ---: | ---: | --- | --- | --- |
| 1 MiB | 128 KiB | given | refused | refused |
| 256 KiB | 128 KiB | given | refused | refused |
| 1 MiB | 1 MiB | given | given | given |
| 256 KiB | 256 KiB | given | given | given |
| 128 KiB | 128 KiB | given | given | given |
| 128 KiB | 64 KiB | refused | given | given |

In an aborted run of seizurecheck itself a second request for the same block straight after the first was
given, and the main arena held two freed pieces of 134 and 135 KB.

**Time and peak memory.** One build of [state 6](../performance.md#states-of-the-code-between-070-and-100) with
each of the settings in turn, seven rounds on a hosted machine for each clip, all six rule sets, 4 threads. The
fast cuts are 1920x1080, the other two 1280x534. Medians, processor time and peak resident memory; the reports
were the same byte for byte:

| Clip | 256 KiB | 256 KiB, `M_TOP_PAD` 256 KiB | 128 KiB |
| --- | ---: | ---: | ---: |
| `tears-of-steel-street-pan.mov` | 14.0 s, 738 MiB | 14.1 s, 736 MiB | 14.2 s, 733 MiB |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 27.7 s, 1761 MiB | 27.7 s, 1763 MiB | 27.7 s, 1759 MiB |
| `tears-of-steel-bridge-daylight.mov` | 9.6 s, 714 MiB | 9.6 s, 712 MiB | 9.6 s, 713 MiB |

The memory savings went on after state 6. So 256 and 128 KiB ran again on state 8, eight rounds in
the same way. Street-pan took 12.6 s and 742 MiB with 256 KiB, and 12.6 s and 738 MiB with 128 KiB. The
fast cuts took 28.4 s and 1833 MiB, and 28.4 s and 1817 MiB. Bridge-daylight took 9.7 s and 744 MiB, and
9.7 s and 741 MiB. The page faults differed by less than 1%.

On 24 threads the build of state 6 ran twice with each setting on three one-minute passages of a feature film in
HD, in turn, on 16 reserved processors of an Intel Core Ultra 9 285. The six runs together took 1,435
core-seconds with 256 KiB and 1,430 with 128 KiB, with a highest peak of 3.00 and 2.98 GiB and 3 to 6%
more page faults with 128 KiB. The two runs of one setting differed by up to 13%, so this shows only that
there is no large difference.

Look at this again when the glibc versions in use carry the fix, or when a check comes near 65,536
blocks of 128 KiB and more at a time.

---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent; martinfrancois decided on the peak memory of the full film and on using 3.7.3 before seven days"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The musl programs allocate with mimalloc

## Context and Problem Statement

The Linux programs of a release are built for musl, so that one file runs on any distribution
([ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)). musl's
own allocator has one lock for all threads. It asks the system for every block of 128 KiB or more
and returns it at once. On an idle machine with 24 threads, two minutes of a 1080p film under all
six rule sets took the musl program 29.0 s and the same code built for glibc 26.3 s.
[ADR 0660](0660-a-dropped-frame-gives-its-planes-back-to-the-decoders-of-its-file.md) uses the
largest buffers again and brings the musl program to 28.3 s. How does it get the rest?

## Decision Drivers

* Time on many threads, above all for a full film.
* The peak memory stays within the estimates of
  [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md).
* One Linux file per architecture that runs on any distribution, built the same way twice.
* `seizurecheck-core` stays free of `unsafe` code, and only the program names an allocator, so that the tests
  of the library run with the one of their platform.

## Considered Options

* mimalloc in the musl programs only
* musl's allocator, as before
* mimalloc in the programs of every platform
* A Linux program for glibc

## Decision Outcome

Chosen option: "mimalloc in the musl programs only", because it brings the musl program within 2%
of the glibc one, and no other platform showed the problem.

`crates/seizurecheck-cli/src/allocator.rs` names it as the global allocator where the target is
musl. Five things differ from mimalloc's own way. The program sets the first two itself and not with
mimalloc's variables, so that a user gets the measured peak without setting anything, and a variable that
sets them for another program can't raise the memory above the estimate that seizurecheck gives before a
check:

* Freed memory may wait before it goes back to the system. mimalloc holds memory in large areas. 100 ms after
  the first block of an area was freed, all that waits in that area may go back. That is 25 ms times mimalloc's
  factor of 4, and not the 4 s of its defaults. mimalloc looks at the time only now and then, while a thread
  allocates. mimalloc 3.7 gives a block of 32 MiB or more back without a delay. The program raises that size
  to 4 GiB, which no block has, so all of them wait.
* While a video is analysed, that holds only for a first pass that a replay of the patterns follows. In
  every other pass the program lowers that size to 0, so what becomes free in an area goes back at once. Small
  blocks share a page of mimalloc, which becomes free with its last block. Before the first analysis,
  while the file is opened, and after the last one, while the reports are written, freed memory waits. If an
  analysis ends at a picture larger than the first, the search for the largest picture keeps the setting of
  that analysis.
  [Below](#freed-memory-waits-only-in-a-first-pass-that-a-replay-follows) is why.
* At each change of phase the program asks mimalloc to give back what it doesn't use, where the
  glibc program calls `malloc_trim`. The delay alone doesn't do that: it is only looked at when a
  thread allocates. After the main pass of ten minutes of 1080p film under all six rule sets the
  program held 4.7 GiB without the request and 2.7 GiB with it, 2.1 GiB with musl's allocator. The
  replay that follows needs that room.
* Huge pages are off, by the feature `no_thp`. With them the program spent three times as much time
  in the system as with musl's allocator, 35.2 s in place of 11.9 s.
* When a thread frees a block of up to 80 KiB that another thread allocated, mimalloc can use the block again
  at once, by `MI_FREE_BATCH=0` for the C compiler in `.cargo/config.toml`. By itself 3.7.3 first collects
  such blocks, up to 256 KiB in each thread. No version before it did. This is about mimalloc's own lists,
  not about memory that goes back to the system, and the planes of a picture are larger. But the threads of
  seizurecheck pass many small blocks on too, so they would run that new code all the time, while the time
  and the memory below were measured without it.

FFmpeg stays on musl's allocator. Its archive is built elsewhere and calls `malloc` of the C
library, which mimalloc leaves alone here.

### Freed memory waits only in a first pass that a replay follows

A delay saves page faults, because a block that is needed again soon is still there. It raises the peak,
because what waits counts on top of what is in use. So the program lets freed memory wait only in one part
of a check:

* **The first pass of a check that replays the patterns afterwards.** It takes most of the time and frees
  the same large buffers for every group of frames. On 27 December 2026 three passages of the 1080p
  *Dominion*, all six rule sets on 24 threads, took 3.9% less time with a delay for every block than with
  none, in five rounds with 3.7.2. With mimalloc's own 32 MiB they took 2.2% less, and with a limit of
  4 MiB 1.6% less. Here every block waits, also in
  [the small parallel pass](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md). With
  3.7.2 that one took at most 91.4% of the least memory it ran with then (NHK/JBA alone, 4K, 24 threads), against
  86.0% with musl's allocator.
* **The replay** holds the most memory of a long check, while many of its buffers come and go. Here nothing
  waits, after the full and after the small parallel pass. The film below is why.
* **An analysis in one pass** runs with little more memory than [its
  estimate](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md). With a delay for every
  block its peak was 103.7% of the estimate for Trace alone and 96.8% for Ofcom alone (1080p at 60 frames per
  second, one run each). With none it was at most 92.4% in all these measurements, which were made with 3.7.2
  ([the gate](#the-gate) has those of 3.7.3). Here nothing waits either, from the start to the end. The analysis
  of the fields and the one for another display are such passes, also after a first pass that let memory wait.

**A check that starts again** first gives back all that waits. It gives up its first analysis and starts another
one if the picture gets smaller or larger partway, if the first pass can't settle the patterns, or if an error
came up on several decoder threads. [Performance](../performance.md#the-allocator-of-the-linux-programs) has
what that saves. When one pass follows, the program held at most 140 MiB at its start on three 1080p clips, and
1.4 GiB or more without this. When another parallel pass follows, the peak of the whole check was 3.1% higher
without this (NHK/JBA alone on a damaged 1080p file, 24 threads, with the least memory for the small parallel
pass). The limit for making the change was 2%, fixed before the measurement. When a picture of twice the width
and height came partway, it was 0.9 and 1.1% higher. No run took more memory than it was given. The
closest took 95.1% of it with this and 95.9% without (NHK/JBA alone, a larger picture partway), and so
[the small parallel pass starts later](#the-small-parallel-pass-starts-later) now.

**The replay on the full film.** On 27 and 28 December 2026 the 1080p *Dominion* ran under all six rule sets
on 24 threads with both reports, each time with the same code of version 1.0.0 in development and with 3.7.2.
The reports were the same.

| Freed memory in the replay | Time of the whole check | Against musl's allocator | Peak memory | Against musl's allocator | Other work, processors |
| --- | ---: | ---: | ---: | ---: | ---: |
| musl's allocator | 17:09.64 | | 4,800,152 KiB | | 0.48 |
| Waits, first run | 15:52.90 | -7.5% | 5,298,108 KiB | +10.4% | 0.17 |
| Waits, second run | 15:55.97 | -7.2% | 5,273,092 KiB | +9.9% | 0.27 |
| Goes back at once, first run | 16:26.77 | -4.2% | 4,980,700 KiB | +3.8% | 0.91 |
| Goes back at once, second run | 16:11.26 | -5.7% | 4,965,480 KiB | +3.4% | 0.60 |

[The gate](#the-gate) asks for at least 3% less time and lets up to 5% more memory pass. Giving back at once keeps
both limits in both runs, although more other work ran beside them than beside the run with musl's allocator.
Waiting saves more time, but its peak is above 5% in both runs and above 10%, where a version is out, in
one of them. So freed memory goes back at once in the replay. That costs time: how much can't be read from this
table, because the other work differed. The choice had to keep the film under 16 minutes on a quiet machine.

It does. On 28 December 2026 the film took 15:53.19 under all six rule sets with this setting, with a peak
of 4,128,196 KiB and 0.15 processors of other work. That program had no
switch for trials. It was the code planned for version 1.0.0 on that day, with mimalloc 3.7.2 and earlier
forms of
[pull request 1201](https://github.com/martinfrancois/seizurecheck/pull/1201) and
[pull request 1202](https://github.com/martinfrancois/seizurecheck/pull/1202). The run before
it, with the same program and 0.40 processors of other work, took 16:01.35. Both gave the same reports as
before. The program also has later changes than those in the table, so its time can't be compared with it.

On 29 December 2026 the film ran again with 3.7.3, on a later state of the code, and twice with musl's allocator
on the same code. All runs wrote both reports, on 24 threads with `--memory 32GB`. The limits of
[the gate](#the-gate) apply to this comparison.

| Rule sets and allocator | Time of the whole check | Processor time, user and system | Peak memory | Other work, processors |
| --- | ---: | ---: | ---: | ---: |
| All six, mimalloc 3.7.3 | 15:48.50 | 17,641 and 494 s | 4,086,088 KiB | 0.55 |
| All six, musl's allocator, first run | 18:48.90 | 18,243 and 1,732 s | 3,858,924 KiB | 1.27 |
| All six, musl's allocator, second run | 17:51.98 | 17,917 and 1,659 s | 4,069,296 KiB | 0.30 |
| Ofcom alone, mimalloc 3.7.3 | 11:41.34 | 11,218 and 246 s | 2,172,864 KiB | 1.93 |

The three runs under all six rule sets gave the same reports byte for byte. Runs in which other work took more
than three processors for a minute were stopped and don't count.

* **Time:** mimalloc took about 11.5% less than the second run with musl's allocator and 16.0% less than the
  first. The 11.5% are the figure to quote, because the other work beside those two runs was closer. mimalloc
  had more of it, so it isn't favoured. That is far above the 3% that the gate asks for, and the film took less
  than 16 minutes. The two runs with musl's allocator are 5.3% apart, so the saving is known only roughly. With
  3.7.2 and older code it was 4.2 and 5.7%. Why it is larger here wasn't looked into.
* **Peak memory:** mimalloc took 5.9% more than the first run with musl's allocator and 0.4% more than the second.
  The two runs with musl's allocator are 5.5% apart, with the same program and the same options. So one run of
  each can't tell a difference of 5%, and whether the peak rises by more than that is open.

The gate lets up to 5% more memory pass, and between 5 and 10% the maintainer decides. It was fixed before the
second run that one comparison between 5 and 10% is enough to ask. martinfrancois saw all three runs and decided
on 29 December 2026 that 1.0.0 uses mimalloc with this peak.

The same doubt applies to the peaks in the first table, because musl's allocator ran only once there. That
memory goes back at once in the replay doesn't rest on them alone: the replay of a passage holds about 400 MiB
less that way, as the next table shows.

The film also still runs with 8 GB, which the gate asks too. On 29 December 2026 it ran under all six rule sets with
both reports and 3.7.3, on 8 threads and 8 processors, in a control group with the 7.4 GiB that a machine with 8 GB
has free and 2 GiB of swap. The program found that memory by itself. It took 35:08 with a peak of 2,656,728 KiB,
never reached the limit, and gave the same reports as with `--memory 32GB`. Up to 627 MiB of the group lay in swap
at a time. A control group isn't a whole machine: the file cache of the system isn't counted, and no
other services run in it. Other work ran beside it, so the time says nothing about the allocator.

With 3.7.2, Ofcom alone took 11:12.50 on 28 December with 0.14 processors of other work. Whether 3.7.3 or the
later code has a part in the difference to 11:41.34 can't be told from these two runs, because the later one had
far more other work beside it.

An earlier comparison, on older code, isn't used. There the run with musl's allocator had 0.18 processors of
other work beside it and the two with mimalloc 0.54 and 0.65, so mimalloc's saving came out too small (3.5% with
waiting and 2.7% without). That is why the film was compared again. The load differed in the second
comparison too, so the table names it for each run.

**Two middle ways in the replay change nothing.** On 28 December 2026 a one-minute passage of the 1080p *Dominion*
ran twice with each of four settings of the replay, all six rule sets on 24 threads, with 3.7.2. The
reports were the same.

| In the replay | Page faults in the replay | Memory in the replay, mean | Time of the whole check |
| --- | ---: | ---: | ---: |
| Every block waits 100 ms | 1.14 and 1.33 million | 2,462 and 2,421 MiB | 33.6 and 33.3 s |
| Every block waits 25 ms | 1.18 and 1.32 million | 2,417 and 2,435 MiB | 33.7 and 33.4 s |
| Blocks from 4 MiB go back at once | 3.59 and 3.55 million | 2,051 and 2,024 MiB | 34.2 and 34.5 s |
| Every block goes back at once | 3.63 and 3.62 million | 2,028 and 2,002 MiB | 34.3 and 34.2 s |

The shorter wait does the same as the longer one, and the limit of 4 MiB the same as giving back every block. So
there are only two settings to choose from: freed memory waits in the replay, or it goes back at once.

mimalloc reads the size anew for every freed block, and other threads may allocate and free while it
changes. The delay itself stays as it is. A delay of 0 would do the same for new blocks, but in 3.7.2
mimalloc then never gave back what was waiting already, not even when asked to. 3.7.3 does. After the
change the program asks mimalloc to give back what is unused. That covers all of its areas, but not the pages
that other threads keep for their next blocks. Only one thread at a time gives areas back, so if another one is at
it just then, mimalloc skips them.

**Only the command asks for this.** The library that checks a file knows which pass runs, and the
command knows its allocator. So the command passes a function in `CheckOptions::give_back_at_once`, which
is hidden from the documentation like its other options for the command alone. The check calls it at the
start of its first pass, after that pass and when it ends, also when it ends early. The tests that check files
through the library pass none, and the check then changes no setting of mimalloc. On glibc every check sets that
allocator's threshold for blocks with a mapping of their own
([ADR 0701](0701-blocks-from-128-kib-get-a-mapping-of-their-own.md)), which this doesn't touch. A feature of the
crate couldn't tell the program from the tests: Cargo turns a feature on for every user of the crate in a build,
as soon as one asks for it.

### The small parallel pass starts later

[ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) chose the memory from
which this pass runs by the rule of
[ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md): 160 MB, and for each
pixel the highest peak of all runs without those 160 MB, 10% higher and rounded up to 5 bytes. The peaks were those
of other allocators. With mimalloc as the program now sets it, the highest was 1,513 MB (NHK/JBA alone at 1080p on 24
threads, a picture that gets larger partway). That is 95.1% of the 1,591 MB from which the pass started, so less than
the 10% were left. By the rule the pass now starts 175 bytes per pixel above the estimate for video with two close
frames, not 145:

| Picture and rule sets | Start before | Start now |
| --- | ---: | ---: |
| 1920 by 1080, NHK/JBA alone | 1.59 GB | 1.65 GB |
| 1920 by 1080, Ofcom alone | 1.52 GB | 1.58 GB |
| 1280 by 720, all six | 1.90 GB | 1.93 GB |
| 1920 by 1080, all six | 4.08 GB | 4.14 GB |
| 3840 by 2160, all six | 15.84 GB | 16.09 GB |

A check with memory between the two takes the single pass now, which can take several times as long. The estimates,
the refusal and the warnings stay as they are. The start is the same on every system, so that a check
takes the same way with the same memory.

The gate below, the film and its passages ran before this change and stay valid. The start decides only which pass a
check takes, and with it on how many threads a ProRes file decodes. It doesn't change what a pass computes. Of the
gate's clips, the film and its passages, only runs in the small parallel pass had an amount of memory between the two
starts, such as 4.1 GB. Both programs had the old start there, so the comparison of the allocators holds. With 4.1 GB
the final program takes one pass. The peaks of the small parallel pass were measured with memory from its old start
on, and their percentages refer to that start. The same peaks are further below the new one.

On 29 December 2026 the program with the new start ran on 24 threads with the least memory for the pass, on
the clip whose picture gets larger partway. The highest peak was 91.0% of that memory for NHK/JBA alone and 90.1% for
Ofcom alone. Under all six rule sets it was 81.8%, and 90.3% with two pairs of close frames in the clip. With 1 MB
less each took one pass for the larger picture and gave the same report. The programs with the old and the new start
also gave the same reports in 132 comparisons on eleven other clips, all with memory between the two starts.
[Performance](../performance.md#the-allocator-of-the-linux-programs) has the figures.

### Consequences

* Good, because the full film under all six rule sets took about 11.5% less time on 24 threads with 3.7.3, and 4.2
  and 5.7% less with 3.7.2 on older code.
* Bad, because the peak memory rises. It rose by 2 to 10% on three 1080p clips, least in one pass and most in a
  parallel pass. One passage of ten rose by 17%. On 17 short clips from 352 by 240 to 1920 by 1080, under all six
  rule sets, it rose by 5.9 to 24.8% with 24 threads, 13.2% on average, and by 1.7 to 13.0% with 4 threads, 7.2% on
  average. These are medians of three runs each, and the program with musl's allocator was a slightly older state of
  the code. On the full film the peak was 0.4 and 5.9% above two runs with musl's allocator, which were 5.5% apart
  themselves.
* Bad, because a check whose memory lies between the old and the new start of the small parallel pass takes the
  slower single pass now, on every system. It gives the same results.
* Bad, because the build of the Linux programs needs a C compiler that finds musl's headers.
  `ci/Containerfile` has Debian's `musl-dev` and `musl-clang`, a wrapper around clang.
* Bad, because the program now holds C code that has to be followed. Memory errors in an allocator
  can change a verdict without a sign. So this record starts at 3.7.3, see
  [below](#why-not-the-older-crates-with-mimalloc-332). That release was
  [used before it was seven days old](#373-is-used-before-it-is-seven-days-old). `cargo deny` would report an
  advisory for the crates. Renovate proposes a new version, which goes through [the gate](#the-gate) again.
* Neutral, because the archive names mimalloc's licence, MIT, in `THIRD-PARTY.txt`, and the program
  grows by about 100 KB.

### Confirmation

`tests/library.rs` sees on every platform that memory may wait only in the first pass of the full and of
the small parallel pass, and never in one pass, on one thread or over a time range. It also sees that
nothing stays set after a panic, and that the report is the same without the function. `release.yml` runs
`tests/release_allocator.rs` for musl, with the program's own `allocator.rs`. It reads mimalloc's settings at
the start of every pass and expects the same. It also leaves 64 MiB waiting when a check starts again, in one
pass and in another parallel pass, and sees that they are gone when the second analysis starts. The program's
own unit tests run for musl too, and one sees that the command passes the function.

`ci/check.sh` runs clippy on the program for the musl target, which compiles mimalloc with the
compiler of the image. So a header that goes missing, or a fault in the code that only this program
has, fails before a release. The smoke test of a release compares the report of the musl program
with the pinned digest. It also runs that program with a `MIMALLOC_PURGE_DELAY` that asks mimalloc
to keep all freed memory, and fails if mimalloc's own statistics then say that none went back. So the
finished program is seen to set the delay, without a second build.

## Pros and Cons of the Options

### mimalloc in the musl programs only

The crates `mimalloc` and `libmimalloc-sys`, as dependencies for `target_env = "musl"`.

* Good, because each thread allocates from memory of its own, without a lock.
* Good, because the other platforms get no new code.
* Bad, because the Linux programs allocate in another way than the glibc builds that the tests run.

### musl's allocator, as before

The programs keep the allocator that Rust's musl target links.

* Good, because it needs nothing.
* Bad, because the program spends twice as much time in the system.

### mimalloc in the programs of every platform

The same two crates as dependencies on every target.

* Good, because all programs would allocate alike.
* Bad, because glibc took 26.3 s and mimalloc 26.7 s, so Linux builds from source would gain
  nothing. macOS and Windows were not measured.

[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
refused this for the peak memory of the glibc program.

### A Linux program for glibc

A Linux archive built for glibc, in place of the musl one or beside it.

* Good, because it is as fast without a new crate.
* Bad, because it runs only where glibc is as new as on the machine that built it, and ADR 0136
  decided against two Linux files that do the same.

## Why not the older crates with mimalloc 3.3.2

Until 23 December 2026 the crates on crates.io held 3.3.2 of 29 April. The figures were first
measured with it. Two reports against that version come close to what seizurecheck does. Neither was
seen in seizurecheck.

[microsoft/mimalloc#1306](https://github.com/microsoft/mimalloc/issues/1306) is a crash on macOS on
Arm when one thread frees what others allocated. seizurecheck does that with every picture, and one
of its two Linux programs is for Arm. When a thread frees a block of a page that another thread gave
up because it was full, mimalloc makes the page available again. In 3.3.2 an empty pointer in the
page stood for the main heap, and the code then read the main heap without an order between the
threads. That matters on Arm and not on x86-64, and it fits the report, where the heap was empty.

mimalloc changed both before 3.4.4, the version its author names as the fix. The main heap is read
with acquire order since
[5b70b580](https://github.com/microsoft/mimalloc/commit/5b70b580e59fd5ee26222586d71a21731eb7e961),
and since
[10530c62](https://github.com/microsoft/mimalloc/commit/10530c62e99b060275cf4b83c087d1d2f657979e)
every page names its heap from the start, which is still so in 3.7.3. The reporter has not confirmed
the fix.

[microsoft/mimalloc#1430](https://github.com/microsoft/mimalloc/issues/1430) is a Rust program with
the same two crates as its global allocator. Under WSL 2 on x86-64 it crashed or gave wrong results
in 10 of 290 runs, and in none of 230 with the system's allocator. It mostly ran on one thread, so
this isn't the case above. The author asked for a test with a newer version, got no answer and
closed the report without a cause. No commit up to 3.7.3 names it. WSL 2 runs the same musl program
as any other Linux on x86-64, so its users would meet the fault if it is still there. Only runs can
tell, and the gate has some under WSL 2.

Their feature `no_thp` also no longer turned huge pages off where the system gives them to every
program
([purpleprotocol/mimalloc_rust#178](https://github.com/purpleprotocol/mimalloc_rust/pull/178)). The
crates with 3.7.3 come from mimalloc's own repository.

## 3.7.3 is used before it is seven days old

A release of anything waits seven days before seizurecheck uses it
([ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md)). The crates with 3.7.3
were published on 23 December 2026 at 00:21 UTC. On 29 December, a day before the wait was over,
martinfrancois exempted them: `mimalloc` 3.7.3 and `libmimalloc-sys` 3.7.3, this one release and no other
crate. The rule itself stays as it is, also for the next version of mimalloc. The lock file was written with
Cargo's own exception for one command, which
[ADR 0458](0458-cargo-enforces-the-seven-day-wait.md) describes, and only these two crates changed in it.

The wait is there because most bad releases are found and pulled within that time. So what it would have shown
was looked up on 29 December, before the first build:

* The C code, the Rust code and the build script in both crates are the same byte for byte as in Microsoft's
  repository under the tag `v3.7.3`. The build script compiles that C code and downloads nothing.
* Neither crate was withdrawn, and the databases of advisories had none for 3.7.3.
* No report since the release is about a crash or wrong memory in a build like this one. One is about building
  on macOS and one about the `secure` build. A third says that blocks of 24 to 80 KiB are slower since 3.7.0
  ([microsoft/mimalloc#1562](https://github.com/microsoft/mimalloc/issues/1562)), so 3.7.2, with which the
  film was measured, has that too.
* Another account published these versions than the ones before, that of mimalloc's author, who had announced the
  handover on 11 December in [microsoft/mimalloc#1526](https://github.com/microsoft/mimalloc/issues/1526).
* The tag isn't signed, so that it is Microsoft's rests on the repository alone.

## The gate

A wrong verdict from a memory error weighs more than the time saved. So mimalloc goes in only after
these runs on GitHub's machines. The other side of each comparison is a build of the same code with
musl's allocator.

* 1,200 checks on Linux x86-64 and 1,200 on Linux Arm, each under all six rule sets. The exit code,
  the summary, the messages, the JSON report and the HTML report are compared byte for byte. A fault
  as frequent as that of
  [microsoft/mimalloc#1430](https://github.com/microsoft/mimalloc/issues/1430) would show about 40
  times in 1,200 runs. None in 1,200 means, at 95%, that fewer than 1 run in 400 fails.
* 400 of the same checks under WSL 2.
* 64 checks on each architecture with mimalloc's `debug` build and 64 with its `secure` build, which
  look for writes past a block, double frees and damaged lists. First each of these builds must
  report an overflow and a double free that were put into it.

The checks take eight clips in a drawn order: lightning, flashing squares, a red flash, scrolling
credits and film cuts from the published lists, and drawn red and white stripes in 10 bit, once as
HDR. They run on 1, 4, 16 and all threads, with all the machine's memory and with just enough, three
at a time. One run that differs, crashes or brings a message from mimalloc keeps that version out.

A version counts only if it has the change for
[microsoft/mimalloc#1306](https://github.com/microsoft/mimalloc/issues/1306) and passes the gate. These
questions then decide, in this order:

1. **Time.** If the version saves less than 3% of the time of the full film compared with musl's
   allocator, mimalloc stays out, because a smaller gain isn't worth the risk.
2. **Memory.** This counts the most memory that the full film takes under all six rule sets on 24
   threads, with both reports, against the same code with musl's allocator. Up to 5% more passes.
   Above 10% the version is out, and so it is if the film no longer runs with 8 GB. Between the two
   the maintainer decides, because time then stands against memory. A single passage may rise more.
3. **The fastest wins.** Of two versions that are equally fast, the one with the lower peak wins.
   Large pages (`MI_ENABLE_LARGE_PAGES`) stay off unless they save at least 3% more time than the
   same version without them, because they raise the peak.

No peak may be above the program's own estimate, in the film, in a passage of it or in a public
clip. Where a peak reaches 95% of the estimate of ADR 0576, the estimate becomes the measured peak
and 10%, in the change that brings mimalloc in. The estimate for all six rule sets on even frame
times rises only if a peak goes above it. The least memory that the program states for 1080p and
for 4K stays as it is. The peak of a clip is the highest of at least three runs, because it depends
on how the threads happen to run.

On 26 December 2026 the gate ran with 3.3.2, to try the gate itself, and with 3.6.1, built from
mimalloc's own tag. With each version all 2,800 runs gave the same as musl's allocator, and so did
the 256 runs of the `debug` and `secure` builds. Both faults that were put in were reported each
time. WSL 2 ran on Linux 6.18.58.1, the kernel series of
[microsoft/mimalloc#1430](https://github.com/microsoft/mimalloc/issues/1430).

3.6.1 is out all the same. Only crates of other providers contain it, and one of them needs CMake
for the build. That leaves the official crate with 3.7.3. With 3.6.1 the peak of 1080p clips in
10 bit rose by 5.1 to 5.4% on 24 threads. These clips ran with the least memory the program accepts,
so in one pass, which says nothing about a film that has enough memory.

With enough memory the program takes the frames in batches, and its peak then depends on other
buffers. It does so only under all six rule sets, with 8-bit code values and with the detailed
pattern search running beside the first pass. It does not for the 625-line primaries of BT.601
(tagged bt470bg, or untagged at exactly 576 lines), for BT.2020 and for P3. *Dominion* takes the
batched pass, and so do its passages.

Twelve passages of 20 to 23 seconds from the 1080p *Dominion* were timed on 27 December 2026, all
six rule sets on 24 threads, two runs of each on an idle machine, built from 0.7.0 with ADR 0660.
Together they took 97.2 s with musl's allocator, 87.1 s with 3.6.1, 87.0 s with 3.7.2 and 86.8 s
with 3.7.2 and large pages. So large pages gain too little to turn on. The peak of a passage with
3.7.2 was between 1.7% lower and 7.4% higher, 4.8% higher in the median, and the highest of all
runs rose from 5.17 to 5.53 GB, by 7.0%. The reports were the same.

The full film ran on 27 December 2026 with 3.3.2 and with musl's allocator, once each, on the same
later code, with 24 threads and both reports. Under all six rule sets the time fell from 19:35 to
17:16, by 11.9%, and the peak rose from 7.80 to 8.85 GB, by 13.5%. With Ofcom alone the time fell
from 14:31 to 14:14 and the peak rose by 6.9%. The reports were the same. So 3.3.2 would fail the
second question too.

If 3.7.3 fails the gate, takes too much memory or saves too little time, the release keeps
musl's allocator.

On 29 December 2026 the gate ran with 3.7.3. The program of the gate and of the comparison of the film with musl's
allocator (SHA-256 `90ac93c6…`) differs from the final one (`fd496b42…`) in three places:

* It gave back what waits only before an analysis in one pass. The final one does so before every analysis, so also
  once before the first parallel pass of each check, when little waits, and before another parallel pass when a check
  starts again. The film with 8 GB ran with this change (`de22a79e…`).
* The final one [starts the small parallel pass later](#the-small-parallel-pass-starts-later).
* The final one has the repair of [issue 1214](https://github.com/martinfrancois/seizurecheck/issues/1214): the
  detailed reading of a pattern from memory stops at the last frame for which it is decided whether it needs one.
  The repair came after all comparisons of the allocators in this record, and none of them ran again with it.

With `--memory 32GB` and all six rule sets, the program with the first two changes (`6fbd79f2…`) took 15:30.88 for the
film with 0.15 processors of other work, and its peak was 4,025,700 KiB. The final program took 15:44.61 with 0.42
processors of other work, and its peak was 4,133,432 KiB, 2.7% higher. In another run beside more work it was
4,129,644 KiB. The peak of `90ac93c6…` was 4,086,088 KiB. Against the two runs with musl's allocator, which had the
code of `90ac93c6…`, the final program's peak is 7.1 and 1.6% higher. That is still below the 10% above which a
version is out. We can't tell from these runs what the differences come from. The reports were the same each time.
Musl's allocator didn't run again beside them, so the comparison above stays that of `90ac93c6…`. The peaks of the
clips behind the estimates weren't measured again with any of the three changes.

* All 2,800 runs gave the same as musl's allocator, and so did the 256 runs of the `debug` and `secure`
  builds. Both faults that were put in were reported each time. WSL 2 ran on Linux 6.18.58.1 again.
* No peak reached 95% of the program's estimate. On the clips behind the estimates the highest was 92.2% of it
  (NHK/JBA alone, 4K, 24 threads), against 91.5% with musl's allocator, so no estimate rises.
  Each peak is the highest of at least three runs with mimalloc and of one or two with musl's allocator. The
  runs of a clip with mimalloc differed by at most 0.9%.
* On the clips behind the estimates, the small parallel pass took at most 88.6% of the least memory it ran with then
  (all six rule sets, 1080p, 24 threads), against 83.6% with musl's allocator on the same clip. Later clips came
  closer, with NHK/JBA alone and with Ofcom alone on 24 threads. The highest were with NHK/JBA: a 1080p clip that
  doesn't start again took up to 92.0%, against 83.8% with musl's allocator. A check whose picture gets larger
  partway took up to 95.1% in a trial build, and up to 94.3% with the program that ran the film with 8 GB, against
  85.7% with musl's allocator.
* On three 1080p clips the peak rose by 5.1 to 8.9% in the full parallel pass, by 8.4 to 9.8% in the small one
  and by 2.4 to 2.7% in one pass.
* On ten passages of one minute in 1080p, all six rule sets on 24 threads with 32 GB, the peak rose by 1.7 to
  16.9%, by 5.7% on average. The highest was 3,332 MiB with musl's allocator and 3,661 MiB with 3.7.3. Each ran
  once, and the program with musl's allocator was a slightly older state of the code. The reports were the same.

All of these are passages and clips, not the full film that the second question is about.

The program with the first of the three changes then went through the parts that it touches: 400 of the checks on each
architecture, 64 on each with the `debug` build and 64 with the `secure` build, and the tests of the allocator's
settings, also with each of seven faults put in. All runs gave the same as musl's allocator, both memory errors
were reported by each build, and each of the seven faults made a test fail.

The first two questions are answered with [the full film](#freed-memory-waits-only-in-a-first-pass-that-a-replay-follows).

## More Information

The figures of the clips are in [Performance](../performance.md#the-allocator-of-the-linux-programs). Reconsider
when musl's allocator changes, or when an error in mimalloc has no fix.

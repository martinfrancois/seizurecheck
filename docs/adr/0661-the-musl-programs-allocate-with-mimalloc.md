---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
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
* `seizurecheck-core` stays free of `unsafe` code, and a program that uses the library picks its
  own allocator.

## Considered Options

* mimalloc in the musl programs only
* musl's allocator, as before
* mimalloc in the programs of every platform
* A Linux program for glibc

## Decision Outcome

Chosen option: "mimalloc in the musl programs only", because it brings the musl program within 2%
of the glibc one, and no other platform showed the problem.

`crates/seizurecheck-cli/src/allocator.rs` names it as the global allocator where the target is
musl. Three things differ from mimalloc's own way:

* Freed memory goes back to the system after 100 ms, not after 1 s. With 1 s the peak under Ofcom
  was 11% higher than with musl's allocator, with 100 ms 3%, in one run each. The program sets this
  at its start. mimalloc 3.7.3 multiplies its option by four for the large areas it asks the system
  for, so the program sets 25.
* At each change of phase the program asks mimalloc to give back all it doesn't use, where the
  glibc program calls `malloc_trim`. The delay alone doesn't do that: it is only looked at when a
  thread allocates. After the main pass of ten minutes of 1080p film under all six rule sets the
  program held 4.7 GiB without the request and 2.7 GiB with it, 2.1 GiB with musl's allocator. The
  replay that follows needs that room.
* Huge pages are off, by the feature `no_thp`. With them the program spent three times as much time
  in the system as with musl's allocator, 35.2 s in place of 11.9 s.

FFmpeg stays on musl's allocator. Its archive is built elsewhere and calls `malloc` of the C
library, which mimalloc leaves alone here.

### Consequences

* Good, because the program is about 6% faster than with ADR 0660 alone, on 24 threads.
* Bad, because the peak memory rises by about 5%. @PEAKS@
* Bad, because the build of the Linux programs needs a C compiler that finds musl's headers.
  `ci/Containerfile` has Debian's `musl-dev` and `musl-clang`, a wrapper around clang.
* Bad, because the program now holds C code that has to be followed. Memory errors in an allocator
  can change a verdict without a sign. So this record starts at 3.7.3, see
  [below](#why-not-the-older-crates-with-mimalloc-332). `cargo deny` reports an advisory for the
  crates. Renovate proposes a new version, and whoever merges it reads what changed in the
  functions Rust calls.
* Neutral, because the archive names mimalloc's licence, MIT, in `THIRD-PARTY.txt`, and the program
  grows by about 100 KB.

### Confirmation

`ci/check.sh` runs clippy on the program for the musl target, which compiles mimalloc with the
compiler of the image. So a header that goes missing, or a fault in the code that only this program
has, fails before a release. The smoke test of a release compares the report of the musl program
with the pinned digest.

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
measured with it, and all reports were the same as with musl's allocator. Two reports against that
version fit what seizurecheck does:

* [microsoft/mimalloc#1430](https://github.com/microsoft/mimalloc/issues/1430): a Rust program with
  the same two crates as its global allocator crashed or gave wrong results in 10 of 290 runs under
  WSL 2 on x86-64, and in none with the system's allocator. It was closed without a cause.
* [microsoft/mimalloc#1306](https://github.com/microsoft/mimalloc/issues/1306): a crash on macOS on
  Arm when one thread frees what others allocated, which seizurecheck does with every picture.
  mimalloc's author believes that 3.4.4 fixed it. seizurecheck uses mimalloc on Linux only, but one
  of its two Linux programs is for Arm.

Neither was seen in seizurecheck, and neither was shown to happen here. Their feature `no_thp` also
no longer turned huge pages off where the system gives them to every program
([purpleprotocol/mimalloc_rust#178](https://github.com/purpleprotocol/mimalloc_rust/pull/178)). The
crates with 3.7.3 come from mimalloc's own repository.

## More Information

The figures are in [Performance](../performance.md#the-allocator-of-the-linux-programs). Reconsider
when musl's allocator changes, or when an error in mimalloc has no fix.

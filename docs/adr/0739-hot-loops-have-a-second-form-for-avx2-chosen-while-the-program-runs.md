---
status: accepted
date: 2027-01-01
decision-makers: ["implementing coding agents, under martinfrancois's instruction of 2027-01-01 to halve the time and the memory of a whole film"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Hot loops have a second form for AVX2, chosen while the program runs

## Context and Problem Statement

[ADR 0681](0681-explicit-vector-instructions-come-from-the-crate-wide.md) allows only the instructions that every
x86-64 processor has, SSE2 and older, because `wide` chooses its instructions when the program is built. Version
1.0.2 needs about 18,000 processor seconds for a film of two hours with all six rule sets, about 150 clock cycles for each pixel
of each frame. Most of it goes into loops of the same shape: SSE2 instructions find the pixels that may matter in a
block of 64, and a loop then handles these pixels one by one. The grain of a film makes most pixels such candidates in
no regular order, so the second part runs often and its branches are guessed wrong.

With SSE2 alone the second part can hardly be written for several pixels at once. It has no blend, no minimum of 32-bit
integers, no byte shuffle and no count of bits. Every x86-64 processor for desktops and servers that Intel
has sold since 2013 and AMD since 2015, except some cheap Intel ones, has AVX2, which has all of these.

Building the whole program for AVX2 was tried three times and gained
[nothing that could be measured](../performance.md#compiler-target-codegen-and-simd-dispatch), because the
loops are shaped for SSE2. They have to be written anew. How does the core use instructions that only some processors
have?

## Decision Drivers

* Every report stays the same byte for byte, on every processor.
* The program still runs on every x86-64 processor, and there is one archive for each system
  ([ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)).
* `seizurecheck-core` keeps `#![forbid(unsafe_code)]`.
* A dependency is an established one: maintained, 100 or more GitHub stars and a release in the last 12 months.

## Considered Options

* The crate `fearless_simd`
* The crate `pulp`
* The crate `multiversion`
* A second archive built for AVX2
* A small crate of our own with the unsafe calls
* SSE2 only, as before

## Decision Outcome

Chosen option: "The crate `fearless_simd`", because it is the only one that asks the processor while the program runs
and gives the instructions by their own names, without unsafe code in this repository.

This record replaces one rule of ADR 0681, that only instructions of every x86-64 processor are used. `wide` stays for
SSE2. The rules that follow:

- A hot loop may have a second form in `fearless_simd::kernel!`. The function takes a value of the type `Avx2`, and
  only `simd::avx2()` returns one, after it asked the processor. So the second form can't run where its instructions are missing.
- The first form stays. It runs on processors without AVX2 and on ARM64, and it is the reference for the tests.
- Each second form has a test that compares both on random values and on the ends of the range.
- A second form is written only where a measurement of the whole program shows the gain.
- A verdict still depends on no float arithmetic ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
  The level of `fearless_simd` that has AVX2 also has fused multiply-add. No second form uses it.

### Consequences

* Good, because a block of pixels can be handled without a branch for each pixel.
* Good, because the program gains one crate, which has no dependency of its own.
* Bad, because each such loop exists twice, and a change has to be made in both.
* Bad, because processors without AVX2 and ARM64 gain nothing.
* Bad, because the unsafe code is in a dependency, where this repository's checks do not see it.

### Confirmation

`grep -n "forbid(unsafe_code)" crates/seizurecheck-core/src/lib.rs` finds the line. `grep -rn "fn avx2"
crates/seizurecheck-core/src` finds the one place that asks the processor. Each second form has a test that compares it with
the first.

## Pros and Cons of the Options

### The crate `fearless_simd`

`fearless_simd` 1.4.0 of 2026-12-21, from the Linebender project, asks the processor once and hands out a value
as proof. Its macro `kernel!` puts a function behind that proof. Inside, the functions of `core::arch` that only
compute are safe to call. Loads and stores go through its own vector types.

* Good, because it has 766 stars on GitHub and no dependency.
* Good, because the instructions have the names that Intel's documentation uses.
* Good, because its vector types also have a form for ARM64, if somebody wants to measure that later.

### The crate `pulp`

`pulp` 0.22.3 also asks the processor while the program runs. It is made for the arithmetic of matrices.

* Good, because it has 385 stars on GitHub.
* Bad, because a loop is written against the vector types of `pulp`. Its instructions by name are methods of a value,
  so code for them can't be taken over from other sources.

### The crate `multiversion`

`multiversion` 0.9.2 compiles a plain function several times, for several processors, and picks one while the program runs.

* Good, because the loop exists only once in the code.
* Bad, because the compiler chooses the instructions. Building everything for AVX2 showed that it finds
  little in these loops.

### A second archive built for AVX2

Each system would get two archives, one for every processor and one for processors with AVX2.

* Good, because the code needs no choice while it runs.
* Bad, because users would have to know which processor they have.
* Bad, because the loops would still have to be written anew to gain anything.

### A small crate of our own with the unsafe calls

A crate in this workspace would ask the processor and hold the loops, with `unsafe` allowed for each call.

* Good, because no dependency is needed.
* Bad, because this repository would have to prove unsafe code sound that an established crate already offers.

### SSE2 only, as before

The rule of ADR 0681 would stay, and each loop would keep its one form for x86-64.

* Good, because each loop exists once.
* Bad, because the many attempts in [the log](../performance.md#unsuccessful-and-rejected-optimizations) show
  that these loops have little left to gain with SSE2.

## More Information

ADR 0681 said to look again when stable Rust accepts a call into a function marked `#[target_feature]` without `unsafe`.
In Rust 1.100.1 such a call is safe only from a function with the same features. When `std::simd` is stable, it can
take the place of the vector types, but it does not ask the processor.

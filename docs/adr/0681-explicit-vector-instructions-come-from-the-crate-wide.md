---
status: accepted
date: 2026-12-27
decision-makers: ["implementing coding agents, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Explicit vector instructions come from the crate wide

Narrowed by [ADR 0739](0739-hot-loops-have-a-second-form-for-avx2-chosen-while-the-program-runs.md): a hot
loop may have a second form with the instructions of AVX2, which `fearless_simd` chooses while the program
runs.

## Context and Problem Statement

Most of the analysis is written as plain loops that the compiler turns into SSE2 instructions, which
every x86-64 processor has. For some loops it does not find the short form. The luminance of a pixel
under two photometric models is the sum of three table entries of 16 bytes each. The present loop takes
about half as long again as one that names its instructions, and four other ways of writing it without
naming them were not faster.

`seizurecheck-core` forbids unsafe code, and [ADR 0023](0023-rust-for-the-core.md) notes that stable
Rust needs a crate for vector instructions. How does the core name the instructions it needs?

## Decision Drivers

* Every report stays the same byte for byte, on every processor.
* `seizurecheck-core` keeps `#![forbid(unsafe_code)]`.
* A dependency is an established one: maintained, 100 or more GitHub stars and a release in the last 12
  months.
* The gain of the instructions must not get lost in the way they are called.

## Considered Options

* The crate `wide`
* The crate `safe_arch`
* The functions of `core::arch` in the core itself
* A small crate of our own with the unsafe calls
* Plain loops only

## Decision Outcome

Chosen option: "The crate `wide`", because it is the only one of the four ways to name instructions
that keeps the core free of unsafe code, meets the rule for dependencies and adds no unsafe code of our
own, and it costs about 4% of the speed of the fastest one.

The rules that follow:

- `wide` and `bytemuck`, whose `cast` changes between the vector types, are dependencies of the core on
  x86-64 only. Other processors run the plain loop. `wide` has code for ARM64 too, but nobody has
  measured it here.
- Only instructions that every x86-64 processor has are used. `wide` chooses its instructions when the
  program is built, so it does not pick newer ones on the machine of the user.
- An inner loop is written this way only where a measurement of the whole program shows the gain. The
  first one is the luminance of two models at once, whose
  [figures](../performance.md#the-luminance-of-two-models-with-named-instructions) are on the performance page.
- A verdict still depends on no float arithmetic
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)). SSE2 has a minimum and a
  maximum of floats, but none of 32-bit integers. An integer may go through them where its bits, with a
  constant added, are those of a normal positive float. Such floats have the order of their bits, so the
  result is one of the inputs, bit for bit. Nothing is added, multiplied or rounded as a float.
- The plain loop stays in the code and is compiled for the tests on x86-64 as well. A test compares both
  bit for bit on random values and on the ends of the range of values.

### Consequences

* Good, because an instruction can be named where the compiler does not find it, without unsafe code in
  this repository.
* Good, because each of the two crates has no required dependency but `bytemuck`, so the program gains
  two crates.
* Bad, because each such loop exists twice, and a change has to be made in both.
* Bad, because the unsafe code is in a dependency, where this repository's checks do not see it.

### Confirmation

`grep -n "forbid(unsafe_code)" crates/seizurecheck-core/src/lib.rs` finds the line. Each function that uses
`wide` has a test that compares it with the plain loop.

## Pros and Cons of the Options

### The crate `wide`

`wide` 1.8.0 of 2026-12-13 has types such as `u64x2` and `i16x8`, whose safe functions become one or a few
instructions. Its licence is Zlib, Apache-2.0 or MIT.

* Good, because it has 573 stars on GitHub and a release two weeks old.
* Good, because the detection of turning points ran as fast with it as with the instructions called
  directly.
* Bad, because its names are not those of the instructions, so the result has to be read in the
  disassembly.
* Bad, because the luminance loop took 2 to 10% longer than with `safe_arch` in seven runs, with a median of
  4%.

### The crate `safe_arch`

`safe_arch` 1.2.0 of 2026-08-14 offers each instruction of `core::arch` as a safe function.

* Good, because it was the fastest safe way, and its names are close to those of the instructions.
* Bad, because it has 65 stars on GitHub, below the 100 that an established dependency needs.
* Bad, because it has no code for ARM64.

### The functions of `core::arch` in the core itself

In Rust 1.100.1 the functions for arithmetic are safe inside a function that is marked with
`#[target_feature(enable = "sse2")]`.

* Good, because it needs no dependency.
* Bad, because the call into the marked function needs `unsafe`, although every x86-64 processor has SSE2.
  The compiler refuses it, and says that the feature being on for the build does not change that.
* Bad, because loads that take a pointer stay unsafe, and a load built from two integers became three
  instructions.

### A small crate of our own with the unsafe calls

A crate in this workspace would hold the loops, with `unsafe` allowed for each call.

* Good, because the instructions could be called directly.
* Bad, because the repository would have to prove unsafe code sound that an established crate already
  offers as safe functions.

### Plain loops only

The compiler alone chooses the instructions, as before.

* Good, because each loop exists once and reads like its formula.
* Bad, because four ways of writing the luminance loop took 1.45 to 2.2 ns per pixel, against 1.38 to 1.49
  for the present one and 0.78 to 0.81 for one that names its instructions.

## More Information

The times are those of the loops alone, each in a small program of its own, on 2026-12-27 with Rust
1.100.1, on one performance core of a processor with two kinds of cores. The luminance loop ran on made-up
rows of 3,840 pixels, the turning points on the brightness of real video. Every result was equal to that of
the present code. In seven later runs the luminance loop with `wide` and with exact 32-bit ranges took 66 to
72% of the time of the present one, and `safe_arch` 64 to 67%. The two are measured against each other in
the same run, because the clock of the processor changes between runs.

Look at this again when stable Rust gets `std::simd`, or when it accepts a call into a function marked
`#[target_feature]` without `unsafe` where the build already has the feature.

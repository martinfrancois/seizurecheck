---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Rust for the core

## Context and Problem Statement

seizurecheck's core job is arithmetic on billions of pixels that must give the same verdict on every
machine, shipped as one file people can download and run
([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)). Agents write most of the code. A later
browser front end should reuse the analysis. A language research run compared six options.
martinfrancois knows Java and Kotlin well and does not write Rust today. Which language does the
core use?

## Decision Drivers

* Speed without hand-tuned tricks.
* The same numbers on Intel and ARM.
* Mistakes in memory and threading caught before tests run.
* One self-contained program per platform, with dependencies Renovate can update.
* A route to WebAssembly for a later browser front end.

## Considered Options

* Rust
* Java or Kotlin
* C++

## Decision Outcome

Chosen option: "Rust", because it is as fast as C++, its compiler rejects memory and threading
mistakes, which matters when agents write most of the code, it never contracts a multiply and an add
into one instruction, so Intel and ARM give the same numbers, and it builds one self-contained
program per platform and compiles to WebAssembly.

Origin: interview decision by martinfrancois, Q12, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:46:42 UTC):

> 1

This was the agent's recommendation. The agent added that "if reviewing unfamiliar code weighs more
for you than download size and the browser route, Java is a sound second choice".

### Consequences

* Good, because whole classes of agent mistakes fail to compile.
* Good, because the analysis crate can be built for WebAssembly later.
* Bad, because martinfrancois reviews code in a language that is new to him.
* Bad, because stable Rust needs a crate for vector instructions (`std::simd` is nightly only), and
  floating-point functions from the standard library can differ between platforms; the rules for
  deterministic arithmetic are in `docs/agents/rust-style.md`.

### Confirmation

The workspace is Rust, with the toolchain pinned in `rust-toolchain.toml` ([ADR
0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md)). Result
fingerprints on the reference set must match on Linux, macOS and Windows ([ADR 0019](0019-go-public-bar.md)).

## Pros and Cons of the Options

### Rust

All analysis code in Rust, built as one self-contained program per platform.

* Good, because of the reasons above, and because Renovate updates its dependencies.
* Bad, because martinfrancois does not write it today.

### Java or Kotlin

martinfrancois knows them. Java has strict floating-point semantics since JDK 17. The FFmpeg
binding, bytedeco, is mature, with 8,352 stars.

* Good, because martinfrancois could review the code fluently.
* Bad, because each download carries a Java runtime.
* Bad, because the vector API is still incubating in JDK 27, and there is no good route to the
  browser.

### C++

What IRIS uses.

* Good, because it is fast and IRIS code could be compared directly.
* Bad, because the compiler does not catch memory errors, it fuses multiply and add by default so
  identical results need extra flags, and Renovate cannot update vcpkg.

## More Information

The research also dropped Go (calling FFmpeg's C code makes three-platform builds hard), Python (its
FFmpeg package bundles GPL parts, and NumPy is likely too slow at 4K) and Zig (not yet 1.0). Details
and determinism guidance: [language and decoding stack](../research/language-and-decoding-stack.md).
Interview trace: [design interview](../design-interview-2026-11-13.md), Q12.

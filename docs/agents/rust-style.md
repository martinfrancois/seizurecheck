# Rust style and determinism

How Rust is written here. The compiler, `rustfmt` and Clippy enforce most style, so this page
holds what they can't.

## Same verdict on every platform

A video must get the same verdict on x86-64 and ARM64 and on Linux, macOS and Windows. Arithmetic
that can change a verdict follows these rules:

- Keep decoded sample values as integers for as long as possible.
- Build transfer functions as lookup tables from fixed tables of constants.
- Use fixed-point arithmetic for colour matrices where it is exact enough, and say in a comment
  how exact that is.
- Where a floating-point function is needed, such as a power, a logarithm or a root other than
  the square root, call the `libm` crate. The functions of `std`, such as `f64::powf`, use the
  platform's own maths library and can differ in the last bit between platforms.
- Never use fused multiply-add: no `mul_add`, and no compiler flag that contracts `a * b + c`.
  Rust does not contract on its own.
- Never let a result depend on iteration order that varies by platform or run: use `BTreeMap` or
  a sorted `Vec` in place of `HashMap` where order reaches a result, and combine the results of
  parallel work in a fixed order.
- Avoid FFmpeg's `swscale` for converting pixel formats and sizes. Where it can't be avoided, set
  its bit-exact flags.

The proof has two parts. The lookup tables are the only values of the analysis built with
floating-point functions, and a test pins the SHA3-256 digest of each one, nearly all of them in
`crates/seizurecheck-core/tests/photometry_tables.rs`, so a platform that builds a different table
fails its tests. The second part is
`crates/seizurecheck-core/tests/flash/result_digest.rs`. It pins, per rule set, the SHA3-256 digest
of every verdict, failure, warning, window and interpretation on the Trace Center's test videos,
so a platform that computes any of them differently fails its tests. The digest sits next to the
rule set's analysis version: a change that could alter a verdict raises that version and pins the
new digest in the same change, as
[ADR 0032](../adr/0032-tool-version-and-analysis-version-per-standard.md) asks. A change that only
adds an interpretation that results list, or a kind of warning, and can alter no verdict, pins the
new digest and keeps the version. Its pull request shows that every old digest still holds with
that addition left out of the digested text.
[ADR 0158](../adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) gives
the reason.

A new lookup table gets its digest in that test file in the same change. A table that only the
crate itself can read gets it in a unit test, as `the_steps_have_their_pinned_digest` in
`crates/seizurecheck-core/src/flash/code_share.rs` does. Compute the digest outside the code base,
from the table's formula in decimal arithmetic of at least 50 digits, so that the pinned value
does not come from the code it checks.

A module whose arithmetic decides a verdict opts into Clippy's float lint at its top with
`#![deny(clippy::float_arithmetic)]` and allows it only at the sites that follow the rules above,
each with a reason. The lint is off for the workspace as a whole, because reports and statistics
may use floats freely.

## No Rust interface for other programs

The crates are internal parts of the command. Design, document and promise nothing for Rust code outside this
repository. What another program needs becomes an option, an exit code or a field of the JSON report
([ADR 0679](../adr/0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md)).

## One point of change

- A threshold lives in one named constant, and its doc comment cites the standard, the edition and
  the clause it comes from. No number that carries meaning appears in two places.
- Two places that must change together are a sign that one of them should be derived from the
  other. Do that before adding a third.
- When goals conflict, maintainability comes first, then readability, then performance.

## Long functions

Split a function that decides a result into named steps when a reader can hold each step alone
against the rule it implements. Values that travel together through the steps become a type. Do
not split to reach a number: a parser that reads the fields of a header in the order the standard
prints them stays whole, and so does a loop whose steps all read the same values of one pixel.

The number that shows where to look is the cognitive complexity of `rust-code-analysis-cli`, with
closures counted into the function that holds them. A function outside tests above 25 is split,
or a decision record says why it stays.
[ADR 0310](../adr/0310-long-functions-are-split-where-each-part-can-be-checked-alone.md) has the
command, the functions that stay and why Clippy's `cognitive_complexity` lint is off.

## Safety

- `seizurecheck-core` forbids `unsafe` with `#![forbid(unsafe_code)]`, and it never depends on FFmpeg
  or on a crate that links it. Decoding stays behind an interface in a crate of its own.
- The rest of the workspace denies `unsafe`. A crate that must call foreign code allows it at the
  one site that needs it, with a comment that says why the call is sound.

## Vector instructions

Write a plain loop first and let the compiler find the instructions. Where it does not, and a
measurement of the whole program shows the gain, name them with the crate `wide`
([ADR 0681](../adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)):

- Compile that way for x86-64 only and use nothing beyond SSE2 with `wide`. Keep the plain loop for
  other processors and for the tests.
- Compare both ways bit for bit in a test, on random values and on the ends of the range.
- Read the disassembly. A load or a store through an array has to become one instruction.

A hot loop may have one more form for processors with AVX2, in `fearless_simd::kernel!`. `simd::avx2()` asks
the processor and returns the value such a function needs
([ADR 0739](../adr/0739-hot-loops-have-a-second-form-for-avx2-chosen-while-the-program-runs.md)):

- Write it without a branch or a loop for each pixel: compute all pixels of a block, and blend. Compiling the SSE2
  form for AVX2 brings nothing.
- Keep the first form, for other processors and as the reference of the test.
- Call `simd::avx2()` once for each band, not for each block.
- Use no fused multiply-add.

## Lints and warnings

`ci/check.sh` builds with `-D warnings`, so a compiler or Clippy warning fails the check. The
workspace turns on `clippy::pedantic`. When a lint is wrong for one site, allow it there with
`#[expect(clippy::the_lint, reason = "...")]`, at the smallest scope that works. Never allow a
lint for a whole crate to silence one finding.

## Performance

The tool runs on the processor only. Write plain, fast code and skip tricks that make it hard to
follow. Keep a performance change only when a measurement shows the gain, and put the measurement
in the pull request: what was run, on what input, the numbers before and after. A change that
makes a verdict differ between platforms is never worth its speed.

[Performance engineering](performance-engineering.md) and [Performance](../performance.md) cover the
benchmarking methodology, `film_speed`, `analysis_speed` and `pattern_speed`, and
`cargo xtask benchmark --against-baseline`
([ADR 0127](../adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md),
[ADR 0405](../adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md)).

## Comments

A comment explains a lasting reason: why the code is this way, what breaks if the line goes, which
clause a number comes from. It never tells the history of a change; that belongs in the commit
message. Public items have doc comments, and `missing_docs` reports the ones that lack them.

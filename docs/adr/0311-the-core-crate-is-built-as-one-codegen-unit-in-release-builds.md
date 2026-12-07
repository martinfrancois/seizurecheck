---
status: accepted
date: 2026-11-30
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The core crate is built as one codegen unit in release builds

## Context and Problem Statement

Cargo's release profile splits a crate into 16 codegen units. The compiler inlines and lays out
code within a unit, and which unit a function lands in depends on everything else in the crate.
[ADR 0184](0184-the-decode-crate-is-built-as-one-codegen-unit-in-release-builds.md) met this in
`seizurecheck-decode` and set one unit for that crate. The other crates kept 16.

`seizurecheck-core` now shows the same effect. Splitting `analysis.rs` into modules
([issue 324](https://github.com/martinfrancois/seizurecheck/issues/324)) moves every item whole and
rewrites none. Yet the command built from that change took 2.37% more instructions to analyse
generated red flashes, and 0.75% fewer on a 3840 by 2160 clip. The `analysis_speed` example took
1.25% more on PQ flashing red frames, and profiles of that run in the two builds show why. Before
the move, the compiler inlined `Photometer::chromaticity` of `photometry.rs` into
`flash::red::detect`, which calls it for each pixel whose saturated red differs between two
frames. After the move it did not, and the two functions together took 10.9 billion instructions
more in a run of 665 billion. Neither function was moved. The new modules changed how the crate
falls into units.

What keeps the layout of the crate from deciding what the compiler inlines in the analysis?

## Decision Drivers

* A change that adds no work to the analysis adds no instructions to it.
* Instruction counts measured before and after a change compare the change, not where the
  compiler put the code. Several open issues measure the analysis this way.
* The setting is one line that a maintainer can read and that needs no upkeep.
* Every report stays the same byte for byte.

## Considered Options

* Build `seizurecheck-core` as one codegen unit in release builds
* Mark `Photometer::chromaticity` for inlining
* Keep the default of 16 units

## Decision Outcome

Chosen option: "Build `seizurecheck-core` as one codegen unit in release builds", because with one
unit the module split changes no count by more than two runs of one build differ, and because
the project already decided the same way for the decode crate.

`Cargo.toml` sets `codegen-units = 1` under `[profile.release.package.seizurecheck-core]`. The dev
profile, which the tests build with, is unchanged, and so are the other crates.

Instructions in user mode of four release builds, on nine inputs. "Modules split" is the same
source with `analysis.rs` moved into modules:

| Input | 16 units | 16 units, modules split | One unit | One unit, modules split |
| --- | --- | --- | --- | --- |
| command, red flashes 1920 by 1080, 4 threads | 2,352,880,525,121 | +2.37% | +0.62% | -186,351,159 against one unit |
| command, still stripes 1920 by 1080, 4 threads | 1,680,568,372,496 | -0.12% | -4.36% | -54,203,233 |
| command, a 3840 by 2160 clip with a time range of its first 2 s, 4 threads | 4,111,623,294,543 | -0.75% | -2.24% | +79,542,825 |
| `analysis_speed`, sRGB flashing, 1 thread | 435,832,053,520 | -0.11% | -2.55% | -4,159 |
| `analysis_speed`, PQ flashing red, 1 thread | 664,658,053,687 | +1.25% | +0.09% | -2,897 |
| `analysis_speed`, SDR pan, 1 thread | 676,987,495,034 | -0.40% | -5.07% | -7,180 |
| `analysis_speed`, sRGB noise, 1 thread | 818,255,892,189 | -0.20% | +0.36% | -9,081 |
| `pattern_speed`, stripes with a period of 20 pixels, 1 thread | 108,341,733,712 | -0.00% | -3.96% | -1,846 |
| `pattern_speed`, binary noise, 1 thread | 110,157,648,657 | +0.00% | -0.63% | -2,845 |

The percentages are against the first column. The last column is in instructions against the
column before it: on one thread the split moves a run of 10^11 to 10^12 instructions by fewer
than 10,000, and on four threads by 0.008% or less. Both are within what two runs of one build
differ by, which is up to 62,226 instructions on one thread and up to 0.017% on four.

### Consequences

* Good, because the module split, which moved single inputs by -0.75% to +2.37% with 16 units,
  moves none by more than 0.008% with one. A count before and after such a change then shows the
  change. One move was measured. Other moves should behave the same because the compiler now sees
  the whole crate when it inlines, but nobody has measured that.
* Good, because six of the nine inputs take 0.6% to 5.1% fewer instructions with one unit.
* Bad, because three inputs take more: red flashes through the command 0.62%, sRGB noise 0.36%
  and PQ flashing red 0.09%.
* Bad, because the compiler generates the crate's code in one piece, without the parallel work
  that 16 units allow. `cargo build --release -p seizurecheck-cli` from an empty release directory
  took 36.9 s and 36.2 s with one unit against 32.7 s and 32.2 s with 16. After a change to the
  core, which compiles the core, the decode crate and the command again, it took 22.5 s and
  22.0 s against 14.4 s and 15.0 s.
* Neutral, because the reports are the same: on the three inputs the command ran on, all four
  builds wrote the same JSON report byte for byte.
* Neutral, because the bytes of a release program change with the setting, as with any change to
  the code. Two builds of one commit still give the same bytes: `cargo xtask dist --target
  x86_64-unknown-linux-musl` ran twice, each time from an empty release directory of that target,
  and wrote the same archive with the same program. `cargo build --release -v` for that target
  shows `-C codegen-units=1` for the core, so the setting reaches the release archive.

### Confirmation

`Cargo.toml` holds the setting, with a comment that names this record.
[Performance](../performance.md) says how to count the instructions of a run. Count them for the
same input before and after a change that only moves code. They should differ by no more than two
runs of one build do.

## Pros and Cons of the Options

### Build `seizurecheck-core` as one codegen unit in release builds

The crate's release profile gets `codegen-units = 1`, so the compiler sees the whole crate when it
inlines and lays out the analysis.

* Good, because it was measured: the module split that moved single inputs by -0.75% to +2.37%
  with 16 units moves none by more than 0.008% with one.
* Good, because it covers every function of the crate without naming one.
* Good, because it is what ADR 0184 chose for the decode crate.
* Bad, because three of nine inputs take 0.09% to 0.62% more instructions than with 16 units.
* Bad, because the crate's release build takes longer.

### Mark `Photometer::chromaticity` for inlining

`#[inline]` on the one function the profiles named asks the compiler to consider it for inlining
in every unit that calls it.

* Good, because it was measured too: the module split with the attribute and 16 units takes
  0.19% to 0.67% fewer instructions than before the split on eight inputs, and 98,289
  instructions more on the ninth.
* Good, because the build keeps its 16 units.
* Bad, because it repairs the one call this move happened to break. The next change to the
  crate's modules can break another, and someone has to profile again to find it. ADR 0184
  turned this option down for the decode crate for the same reason.

### Keep the default of 16 units

Nothing changes, and a count that moves is explained each time.

* Good, because it needs nothing.
* Bad, because the module split would add 2.37% to the instructions of an analysis of red
  flashes for no work done, and every later count on the crate would carry the same doubt.

## More Information

Measured on 2026-11-30 with `perf stat -e cpu_atom/instructions/u` on programs built in the CI
container image with Rust 1.99.1, each run pinned to four processors of an Intel Core Ultra 9 285
that other work shared. The source is a local build whose library source of `seizurecheck-core` is
that of 155acd37 on `main`, and "modules split" adds the module split of issue 324 to it. The
first column is the lower of two runs, and the other three are one run each. The command analysed
under all six rule sets, and `analysis_speed` ran 60 frames under all six, `pattern_speed` 30
frames. The profiles sampled one event per 1,000,003 instructions of the PQ flashing red run. The
last two columns were measured once more on 155acd37 with this setting, without and with the
module split: the two builds were at most 2,880 instructions apart on one thread and 0.001% on
four. The builds that were timed ran with four jobs on four processors, each kind twice in turn.
The load average was between 20 and 28 on 24 processors when it was read during the runs and the
builds. As [Performance](../performance.md) says, the load changes the time of a run and not its
instruction count, so the build times are the least exact figures here.

Look at this again if the release profile gets link-time optimisation, which may make the setting
unnecessary, as ADR 0184 says for the decode crate.

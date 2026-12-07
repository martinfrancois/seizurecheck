---
status: accepted
date: 2026-11-29
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pin the report digest of each whole footage file and compare it on every platform

Narrowed by [ADR 0324](0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md):
every run of `cargo xtask real-footage` checks every file whole, so a record and the manual run
of `ci.yml` do without the `--whole-file` option.

## Context and Problem Statement

The fourth release gate asks for identical whole-reference-set verdicts and matching results on
Linux, macOS and Windows ([ADR 0256](0256-evidence-backed-reference-acceptance.md),
[issue 23 about the three-platform run](https://github.com/martinfrancois/seizurecheck/issues/23)).
A run of `ci.yml` started by hand runs `ci/check.sh platform` on each platform: Clippy, the
workspace tests, which pin the results on the Trace Center's videos and the decoded frames of the
decoder fixtures, and the smoke test, which pins the digest of one report on a generated video
([ADR 0138](0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md)).
None of it reads real footage. `cargo xtask real-footage` reads the 29 openly licensed files of
`docs/reference-set/real-footage.toml`, but only where `SEIZURECHECK_FOOTAGE` names a directory, and
it pins only the verdict and analysis version of each rule set
([ADR 0130](0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)). A
platform that moved a failure's time, area or measured value without changing its verdict would
pass that check. What does a hosted run compare on real footage, against which pinned values,
and at what cost in hosted minutes?

## Decision Drivers

* Any difference in a verdict, a time, an area or a measured value fails, not only a changed
  verdict.
* Each platform is compared with values written in the repository, so one platform's run means
  something even when another platform's job does not start.
* The same digest as the smoke test, so that one mechanism compares whole reports.
* Hosted runners only get files that anyone may download. The maintainer's recordings of broadcasts
  stay on the maintainer's machine.
* While the repository is private, macOS minutes count ten times and Windows minutes twice
  against a small monthly allowance, so a cheaper part of the comparison must exist.
* Pull requests and pushes to `main` spend no extra minutes.

## Considered Options

* Report digests of the whole files, pinned in the results file and checked by a manual run
* Each platform uploads its reports and a last job compares the platforms with each other
* Report digests of every whole file and every time range
* Verdicts and analysis versions only, as before

## Decision Outcome

Chosen option: "Report digests of the whole files, pinned in the results file and checked by a
manual run", because it fails on any changed value, compares each platform on its own with the
Linux x86-64 record, reuses the smoke test's digest and the footage task, and its record costs one
`--record --whole-file` run, which the release procedure already asks for before a release.

`docs/reference-set/real-footage-results.toml` gets a table `report_digests`: for each whole file
that got verdicts, the SHA3-256 digest of its JSON report without `tool_version`, as
`xtask/src/smoke.rs` computes it. `cargo xtask real-footage --record` writes it for each whole
file it checks, and every other run reports a digest that differs or is missing as a change. A
run started by hand chooses the footage with the input `footage` of `ci.yml`: `none` (the
default), `harmless` for the 24 harmless clips, or `all` for every file whole. Each platform's
job then runs `cargo xtask real-footage --whole-file`, which downloads each file by its digest.
`cargo xtask real-footage --program PATH` checks a program built before, such as one unpacked
from a release archive, in place of building one.

### Consequences

* Good, because a hosted run fails on any field of the report that differs from the Linux
  record, and the failure names the file, the pinned digest and the new one.
* Good, because `SEIZURECHECK_FOOTAGE=... ci/run` now compares the reports of the harmless clips as
  well as their verdicts, so a change that moves a measured value of real footage on Linux shows
  up in the local check.
* Good, because `--program` lets a maintainer check the program of a release archive, or a
  program of another architecture under an emulator, against the same pins.
* Bad, because a change of the report's words or fields changes every digest. Whoever makes such
  a change records the whole files again with `cargo xtask real-footage --record --whole-file`.
  A manual hosted run whose Linux job fails in the same way as the other two shows stale pins,
  not a platform difference.
* Bad, because the time ranges keep pins of their verdicts only. Their reports repeat parts of
  the whole files, and recording them takes hours: the 26 ranges took between 26 s and 1,933 s
  each in the footage refresh of 20 November 2026.
* Bad, because the `all` run takes over an hour of hosted time per platform; see More
  Information. `harmless` is the cheaper part, without the five files that flash. Nine of its
  24 clips fail at least one rule set, so it still compares the times and areas of failures.
* Neutral, because the broadcasts are skipped on hosted runners. The test of the broadcasts
  prints a notice for each one it skips, so the job log shows it.

### Confirmation

`cargo test --locked -p xtask footage` checks the digests, their record and their comparison, and
`a_manual_ci_run_can_check_the_real_footage_whole_on_every_platform` checks the workflow's input
and steps. `SEIZURECHECK_FOOTAGE=/path/to/footage ci/run cargo xtask real-footage --offline
--whole-file` on Linux x86-64 must end with every file checked and no change. A hosted run:
`gh workflow run ci.yml --ref <branch> -f footage=all`.

## Pros and Cons of the Options

### Report digests of the whole files, pinned in the results file and checked by a manual run

The footage task records one digest per whole file beside its verdicts and compares it in every
run, and the manual run of `ci.yml` runs the task on each platform.

* Good, because each platform is compared with the repository, one job at a time.
* Good, because it adds one table and one comparison to an existing task.
* Bad, because the pins go stale with every change of the report, and only a run with the
  footage notices.

### Each platform uploads its reports and a last job compares the platforms with each other

Each job keeps its reports as an artifact, and a job after the three compares them.

* Good, because it needs no pins, so a change of the report never makes them stale.
* Bad, because a platform job that does not start, as when the Actions budget stops it, leaves
  nothing to compare the others with.
* Bad, because three platforms that agree with each other and differ from the local Linux
  record would pass.

### Report digests of every whole file and every time range

The same table, with a digest for each of the 26 time ranges too.

* Good, because every run of the footage task compares whole reports.
* Bad, because recording the ranges takes hours, and every change of the report needs that
  record again.
* Bad, because a range's report covers frames the whole file's report already covers.

### Verdicts and analysis versions only, as before

The results file stays as it is, and a hosted run compares verdicts.

* Good, because nothing changes.
* Bad, because a platform that moves a failure's time or area passes.

## More Information

The digests were recorded on Linux x86-64 with
`SEIZURECHECK_FOOTAGE=<directory> ci/run cargo xtask real-footage --offline --record --whole-file` on
`main` at `7e181e9b217fbef64f20fb50e67873ba0ce0992c` plus this change. All 29 files were checked,
none skipped, and every verdict and analysis version equalled the pinned one. The run took
2,753 s on 6 processors of a shared 24-processor machine whose load average stayed near 23. The
two files larger than 1080p ran alone first, for 422 s on all 6 processors. The others ran four
side by side; Tears of Steel took the longest, 2,132 s.

From that run, the analysis of all 29 files needs about 16,500 processor-seconds of that machine,
and the 24 harmless clips about 4,300. GitHub's standard runners for private repositories have 2
processors on Linux and Windows and 3 on `macos-15`. Assuming a runner's processor is as fast as
one of that machine, the `all` footage adds about 2 h 20 min on Linux and Windows and 1 h 30 min
on macOS, and `harmless` about 36 min and 24 min, plus the release build of the program. While
the repository is private that is roughly 1,700 billed minutes for one `all` run on the three
platforms and 600 for `harmless`, most of it on macOS. These are estimates from one shared
machine; the first hosted run replaces them with measured times in `docs/agents/local-ci.md`.

The same comparison ran on Linux ARM64, the one release target without a hosted job, as far as
emulation allows. The `aarch64-unknown-linux-musl` program was cross-built from the same commit
with `cargo xtask dist` in the CI image plus lld and qemu-user, and checked with
`cargo xtask real-footage --offline --whole-file --program <wrapper>`, where the wrapper starts
the program under `qemu-aarch64`. Nine whole files were checked: eight harmless clips, two of
which fail at least one rule set, and `Lightningblackout1.webm`, which flashes. Every verdict,
analysis version and report digest equalled the pins recorded on x86-64. User-mode emulation
runs the program's own instructions, but it is not an ARM64 machine.

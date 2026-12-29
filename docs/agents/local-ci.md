# Local CI and platforms

How the checks run, on a maintainer's machine and on GitHub, and what is and is not verified on
macOS and Windows.

## One script, one image

`ci/check.sh` is the list of checks. `ci/run` builds the image described by `ci/Containerfile` and
runs that script in it. The Linux job of `.github/workflows/ci.yml` calls `ci/run` too, so a local
run and the hosted Linux job execute the same commands with the same tools.

```sh
ci/run                                  # every check, as CI runs them
ci/run ci/check.sh all 2                # part 2 of the checks, as one hosted job runs it
ci/run cargo xtask fetch-ffmpeg         # once per checkout, before a single command that builds
ci/run cargo test -p seizurecheck-cli       # one command with the pinned tools
ci/run openspec status --change <name>  # OpenSpec without a local install
```

Focused container commands default to `RUSTFLAGS="-D warnings"`, so Cargo can reuse a CI build
with the same inputs. To give a focused command other flags, use
`ci/run env RUSTFLAGS='<flags>' cargo ...`. The full check sets its own warning flags, and
plain Cargo on the host uses its normal configuration.
[ADR 0241](../adr/0241-focused-container-checks-use-the-ci-warning-flags.md)

`ci/run` alone fetches the FFmpeg libraries as one of its checks. A single command such as
`ci/run cargo build` does not, and in a new checkout it fails in the build script of the
`ffmpeg-sys-next` crate with a missing header, `libavutil/avutil.h`. `ci/in-container.sh`, which
runs every command `ci/run` is given, offers fetch advice after a failed command when
`FFMPEG_DIR` is nonempty and its `include/libavutil/avutil.h` file is absent. The advice applies
only if the command failed because an FFmpeg header is missing; the absent file alone does not
establish the cause. The wrapper preserves the command's output and exit code. It prints no
advice when `ci/run` alone fails, since that fetches the libraries in its own step.

`SEIZURECHECK_BROADCASTS=/path/to/directory ci/run` also mounts the maintainer's recordings of real
broadcasts read-only for [the broadcast test](../reference-set/README.md). For a release,
run just that test locally as described in [Cut a release](../releasing.md#cut-a-release).

`SEIZURECHECK_FOOTAGE=/path/to/directory ci/run` mounts the directory that keeps the real footage
and adds `cargo xtask real-footage --offline --require-all check`. It compares the verdicts and report
digests of the 25 harmless clips, the ten published clips and four flashing files with the pinned ones. A missing manifest
or selected clip fails the check. If free memory covers the test budget (at least 3,000 MB)
plus 10,400 MB, the footage check runs alongside the tests and prints its output after the smoke
test. A failure in an earlier step stops it. Otherwise it runs after the smoke test.
[ADR 0316](../adr/0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md)

On a fresh checkout, fetch FFmpeg before filling the footage directory. See
[Real footage](../reference-set/real-footage.md#running-it) for the downloads and run times.

```sh
ci/run cargo xtask fetch-ffmpeg
SEIZURECHECK_FOOTAGE=/path/to/directory ci/run cargo xtask real-footage check
```

`ci/run` needs `podman` or `docker` and nothing else. It keeps Cargo's downloads, the build output
and the FFmpeg libraries in named volumes, so the checkout stays clean, a second run is fast, and
the FFmpeg libraries are downloaded once per checkout. Set `SEIZURECHECK_CONTAINER_ENGINE` to choose
between the two engines, and `CARGO_BUILD_JOBS` to limit parallel compiler jobs on a shared
machine. `SEIZURECHECK_TEST_MEMORY_MB` sets the memory the flash and pattern tests of the core
analyse within. Unset, a single test command uses 1.8 GB, and the complete check takes a limit
from the processors and the free memory of the machine and prints it;
[Testing](testing.md#tests-give-the-same-result-everywhere) says what the limit does.

On a shared machine, check available RAM and CPU load before starting a build and
watch both while it runs. Include other checkouts, containers and build directories
on memory-backed filesystems. Each run can budget for the same free memory. Leave
room for other work and run heavy checks one at a time if their peaks could overlap.
If memory pressure rises, stop the affected job and retry when there is room.
A process killed by the system or a clip refused for lack of memory still needs a rerun.

The complete check refuses to run if any `SEIZURECHECK_WRITE_*` variable is set, even to an
empty value. Recording during the check would overwrite the files the tests compare against.
Set `SEIZURECHECK_WRITE_SCHEMA`, `SEIZURECHECK_WRITE_EXAMPLE_JSON` or
`SEIZURECHECK_WRITE_EXAMPLE_HTML` only for the
[test command that records the file](testing.md#pinned-outputs-of-the-report-crate).
`ci/run` passes these variables into the container. A test of `xtask` fails when a test program
under `crates/*/tests` names a `SEIZURECHECK_` variable that `ci/run` does not pass.

The downloads go to `seizurecheck-ci-cargo`, which all checkouts share. The build output goes to a
volume per checkout, `seizurecheck-ci-target-<checksum of the checkout's path>`, because two checkouts
or worktrees that shared one could reuse each other's compiled code. For sequential tasks, reuse
a clean checkout to retain its build cache. Use separate worktrees for concurrent edits. After
you remove a checkout, remove its volume: `podman volume ls --filter name=seizurecheck-ci-target`
lists them.

A command that writes into the checkout, such as `ci/run cargo fmt`, creates files as the
container's root user. Rootless podman and rootless docker map that to your own user. Under
rootful docker the files belong to root.

The checks, in the order `ci/check.sh` runs them:

| Check | Command |
| --- | --- |
| Formatting | `cargo fmt --all --check` |
| Decision record shape, and the index of records against each record's status and notes | `cargo xtask check-adr` |
| No text calls a person "the owner" | `cargo xtask check-wording` |
| Specs and changes | `openspec validate --all --strict --no-interactive` |
| Licences, advisories, bans, sources | `cargo deny --locked check` |
| Third-party licence list is current | `cargo about generate` writes `release/THIRD-PARTY.txt` again and compares it with the committed file |
| Workflow lint | `actionlint` |
| Shell script lint | `shellcheck` on the scripts in `ci/` and their tests, the decoder fixture generator, the Trace vendoring script, the release installer, the three scripts of the README's demo and the scripts of the fuzzer on GitHub |
| CI scripts: issue handling, test parts, platform checks, run reuse, changes of Markdown alone, releases that change only the version and the check environment | `bats ci/tests`, with stand-ins for Cargo, the container engine and `gh` |
| FFmpeg libraries in place | `cargo xtask fetch-ffmpeg`, which downloads once and then does nothing |
| Lints | `cargo clippy --locked --workspace --all-targets`, warnings are errors |
| Lints of the musl program, whose allocator the image's C compiler builds | `cargo clippy --locked --package seizurecheck-cli --all-targets --target <machine>-unknown-linux-musl` |
| Real footage, only where `SEIZURECHECK_FOOTAGE` is set, beside the tests and the smoke test where `cargo xtask footage-beside` prints `beside` | `cargo xtask real-footage --offline --require-all check` |
| Tests | `cargo test --locked --workspace`, under the memory limit `cargo xtask test-memory` prints when `SEIZURECHECK_TEST_MEMORY_MB` is unset |
| The program's report | `cargo xtask smoke-test`: the program's JSON report on a generated video has the digest pinned in `xtask/src/smoke.rs` |
| Real footage, only where `SEIZURECHECK_FOOTAGE` is set, where it did not run beside the tests | `cargo xtask real-footage --offline --require-all check` |
| The README's demo text, not in `ci/check.sh platform` | `docs/demo/record.sh check`: what the program prints for the demo's two sessions equals `docs/demo/pass.txt` and `docs/demo/fail.txt` |
| The fuzz target is formatted, its lockfile is current, and it builds | `cargo fmt --check`, `cargo fetch --locked` and `cargo fuzz build -s none` on `crates/seizurecheck-decode/fuzz`, not in `ci/check.sh platform`; see [Testing](testing.md#fuzzing-the-decoder) |

When a check fails, fix its cause. Never weaken a check, skip it or mark its finding as accepted
to get a pass, unless the maintainer decides so and a decision record says why.

### The parts

The hosted jobs run these checks in parts, side by side
([ADR 0373](../adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md)).
`ci/check.sh all <part>` and `ci/check.sh platform <part>` run one part, and `ci/check.sh parts`
prints their names: 0 to 3, then `remainder`, the same on every platform. The lists
`flash_groups` and `pattern_groups` hold filters for the two longest core test programs. Each
numbered part runs its filters and skips the filters of earlier parts. The `remainder` runs the
unit tests of the core alone, because their test program takes longer to compile than any other
([ADR 0411](../adr/0411-the-unit-tests-of-the-core-run-in-a-part-of-their-own-on-every-platform.md)).
Every other core test and each test left over in the two programs run in part 0, with the other
workspace crates without filters, except on Linux, whose part 0 also runs the checks that read
text and builds the fuzz target: there part 1 runs them. On Windows, part 1 runs the complete
`seizurecheck-testgen` package instead of part 0. When a part takes longer than the others, move a filter to a
different part or add a part to the matrix in `ci.yml`. A missing part fails the required
checks. Linux
parts that only run core tests build the `core-checks` container stage. Its standalone Rust
entry point calls the same memory estimator as `cargo xtask test-memory`.

## Reusing a Rust build

For repeated edits, stay in one checkout. Cargo's [development and test profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#incremental)
already compile workspace crates incrementally. Run the same focused command after each edit.
For example, when changing the report, run only its HTML tests.

```sh
ci/run cargo test --locked -p seizurecheck-report --test html
```

For several trusted checkouts on one machine, [sccache](https://github.com/mozilla/sccache)
can reuse a compiler result even when the second checkout has an empty build volume.
It takes disk space and the first build still has to populate the cache. It cannot
reuse every compiler call. Keep the ordinary command above for edits in one checkout.

In each checkout, copy a verified [sccache release](https://github.com/mozilla/sccache/releases)
to `target/sccache` and make it executable. Choose the Linux binary for the container's
architecture, even on macOS. The example uses a separate build directory inside each
checkout's volume. Only the compiler cache goes in the shared Cargo volume.

```sh
ci/run flock -n -E 75 /var/cache/seizurecheck/cargo/sccache.lock env \
  RUSTC_WRAPPER=/work/target/sccache CARGO_INCREMENTAL=0 \
  SCCACHE_DIR=/var/cache/seizurecheck/cargo/sccache SCCACHE_CACHE_SIZE=600M \
  CARGO_TARGET_DIR=/var/cache/seizurecheck/target/cached \
  cargo test --locked -p seizurecheck-report --test html
```

Replace the last line with the Cargo command you need. Run it in one checkout at a time.
The [local cache supports one server](https://github.com/mozilla/sccache/blob/main/docs/Local.md).
Exit 75 from `flock` means another command holds the lock. Wait for it to finish or use
the ordinary command. The example turns off [incremental compilation](https://github.com/mozilla/sccache/blob/main/docs/Rust.md)
for this command so sccache can reuse workspace crates. The 600 MiB limit covers only the
compiler cache. Each checkout still needs its own build output.

When a change needs the complete local check, run plain `ci/run`. It uses the usual build
directory and needs no sccache.

## Without a container

On an Intel Mac, use `ci/run`. [cargo-deny 0.22.3](https://github.com/EmbarkStudios/cargo-deny/releases/tag/0.22.3)
has no prebuilt binary for that host.

rustup installs the Rust version from `rust-toolchain.toml`; make it the default with
`rustup default`. Then `mise trust && mise install` in the repository root installs the tools
from `mise.toml`, and builds cargo-fuzz with that Rust. `npm ci --ignore-scripts --prefix ci/npm`
installs OpenSpec. Then `ci/check.sh` runs the same checks directly, in a shell where mise is
active, or with `ci/npm/node_modules/.bin` on `PATH`. This needs a C compiler for linking and libclang for the FFmpeg bindings, which
the image has and some machines lack, and `curl` and `tar` with xz support for
`cargo xtask fetch-ffmpeg`. See [Dependencies](dependencies.md#the-ffmpeg-libraries).
The container run is the reference: when a change needs the complete check locally before a
push, a pass without the container does not replace `ci/run`.

Review `mise.toml` in each new checkout or worktree before running mise. An interactive
command can record trust automatically. Shims and noninteractive runs still need a trusted
checkout.

## What changes the image

`ci/run` rebuilds the image whenever `ci/Containerfile`, `rust-toolchain.toml`, `mise.toml` or a file
of `ci/npm/` changed, and reuses the cached layers otherwise. The image installs Rust from
`rust-toolchain.toml`, OpenSpec from `ci/npm/` and the other tools from `mise.toml`; see
[Dependencies](dependencies.md) for where each version is set. `SEIZURECHECK_CONTAINER_TARGET` picks
a stage: `core-checks` for the parts that only test the core, `release` for the release archives,
`full` for everything else.

## Hosted CI and the three platforms

seizurecheck must give identical verdicts on Linux, macOS and Windows, on x86-64 and ARM64. The
workflow runs on `ubuntu-26.04` and `windows-2025` for x86-64 and on `xcode-27`, GitHub's name for
its runner with macOS 27, for ARM64.
The Linux and macOS jobs keep the keys `ubuntu-24.04` and `macos-15` in the matrix,
artifacts and check scripts because the merge ruleset requires those names.

The repository is public, so GitHub runs these jobs at no cost:

- All three platforms run on every pull request and on every push to `main` that no earlier run
  covers, with the exceptions in the next four items. Each platform runs five parts. The jobs are
  `Part <part> on <os>`. On Linux a
  part runs `ci/run ci/check.sh all <part> ubuntu-24.04`. On macOS and Windows it runs
  `ci/check.sh platform <part> <os>`, which fetches the FFmpeg libraries of the platform and runs Clippy
  in part 0 and the part's tests. The other checks read text that is the same everywhere and run
  in part 0 on Linux only. The job `Check on <os>` runs `ci/check-parts.sh` to check the
  latest attempt of each part, even when only the summary ran again. If GitHub fails to return
  the jobs or omits a part or its conclusion, the script waits ten seconds between reads, up
  to seven reads in all. A failed or cancelled part fails the check immediately. The check
  passes only when one complete response shows that every required part succeeded.
- When a pull request onto `main` or a push to it changes Markdown files alone, only the Linux
  parts run.
  `ci/docs-only.sh` decides it, and `Check on macos-15` and `Check on windows-2025` pass without a part
  (martinfrancois's request of 2026-12-23). Any other file, a name Windows may refuse, a fault in the
  lookup, a pull request onto another branch or a run by hand gets all three platforms. Don't
  cancel jobs by hand for this: a cancelled part fails its check.
  [ADR 0464](../adr/0464-a-change-of-markdown-alone-is-checked-on-linux-only.md)
- On a draft pull request only the Linux parts run (martinfrancois's request of 2026-12-23).
  `Check on macos-15` and `Check on windows-2025` fail and say so. Mark the pull request ready to
  run every platform. Open a pull request that will land through an integration pull request as a
  draft, and leave it one.
  [ADR 0470](../adr/0470-a-draft-pull-request-is-checked-on-linux-only.md)
- A release that changes only the version of seizurecheck's own packages and the changelog runs no
  part: not in the release pull request's own run, not when you start the workflow on the release
  branch and not on the push to `main` (martinfrancois's request of 2026-12-23).
  `ci/version-only.sh` compares every changed line and asks for a run that passed the commit of
  `main` below. Anything else runs every part, and so does a run with `footage` set to `harmless`
  or `all`.
  [ADR 0471](../adr/0471-a-release-that-changes-only-the-version-runs-no-part.md),
  [ADR 0641](../adr/0641-the-own-run-of-a-release-pull-request-skips-the-parts-too.md)
- A push to `main` first looks for a run of a pull request, or a run by hand, that passed all
  three platforms on the same tree. `ci/passed-run.sh` finds it through the artifact
  `passed-<os>-<tree>` that each passing `Check on <os>` job saves. When one exists, the push
  runs no part, and its three `Check on <os>` jobs check the parts of that run instead. A push
  that changes `Cargo.lock`, a `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, the
  FFmpeg pin, `xtask/src/ffmpeg.rs`, `xtask/src/main.rs` or `ci.yml` runs every part, so that
  `main` saves the dependency caches the pull requests restore.
  [ADR 0410](../adr/0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md)
- When a push to public `main` runs its parts, macOS starts after the Linux and Windows parts finish. Pull
  requests and manual runs request all three platforms immediately. The job names and required
  checks are the same on each event.
  [ADR 0383](../adr/0383-main-waits-for-linux-and-windows-before-requesting-macos-runners.md)
- `gh workflow run ci.yml --ref <branch>` starts all three by hand. Only a manual
  run with `-f footage=all` compares all the public footage, which
  [Cut a release](../releasing.md#cut-a-release) needs on the code to be released.
- A ruleset on `main` requires the three jobs, `Check on ubuntu-24.04`, `Check on macos-15` and
  `Check on windows-2025`, on a branch that is up to date with `main`. GitHub merges a pull
  request only once all three passed, so an agent that may merge it may arm its auto-merge instead
  ([ADR 0416](../adr/0416-an-agent-merges-only-when-martinfrancois-says-so.md)). Renaming a job or
  a matrix entry in `ci.yml` needs the same change in the ruleset, or every pull request waits for
  a check that never reports.
  [ADR 0295](../adr/0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)
  has the whole ruleset.
- The macOS job prints one linker warning: the file of the QTKit framework is ignored because it
  has no ARM64 part. `ffmpeg-sys-next` names that framework for every static macOS build, and
  nothing in seizurecheck uses it. The warning is expected until the crate stops naming it, which
  [its issue about QTKit](https://github.com/zmwangx/rust-ffmpeg-sys/issues/114) tracks. Read the
  logs of every part of all three platforms before merging: any other warning is a finding.
- The Linux image build prints two expected warnings when uncached layers run in `ci/Containerfile`:
  - `update-alternatives: warning` for skipped manual-page links (including `lzma.1.gz`) while
    installing `xz-utils`, because the slim base image excludes `/usr/share/man/*`.
  - `cargo-fuzz@*` `warning:` from `mise install` suggesting adding the versioned binary directory
    to `PATH`, because the image already includes the mise shims directory, which resolves the
    pinned version.
  To verify both tools in a checkout, run `ci/run xz --version` and `ci/run cargo fuzz --version`.
  Any other image-build warning is a finding.

The matrix still reads the repository's visibility. On a private repository the macOS and
Windows jobs would run only when started by hand, as they did before publication
([ADR 0004](../adr/0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md)).

A local run covers Linux x86-64 only, so treat anything that can differ by platform with extra
care: file paths, line endings, floating-point functions, iteration order.
[Rust style and determinism](rust-style.md) has the rules.

### How long the hosted checks take

The three required checks report once every part of every platform has ended. Runner queues count toward that wait.
These figures cover the five-part trials on 9 December 2026, without footage.

| Platform | One job ([#629](https://github.com/martinfrancois/seizurecheck/pull/629)) | Longest job in the five-part trials |
| --- | --- | --- |
| Linux | 114 | 33 to 40 |
| macOS | 123 | 32 |
| Windows | 124 | 33 to 47 |

- The same part on the same commit took up to 1.4 times as long in one run as in another,
  because the speed of hosted runners varies.
- Part 1, the `oscillation` tests and one share of the synthetic set, was the slowest part on
  Linux in the five-part trial. Its Trace group in part 4 is one computation of 18 to 24 minutes
  and cannot be split.
- A part spends 3 to 5 minutes before its tests run: the image or the toolchain, the FFmpeg
  libraries and the compile. On Windows the cache saves about 2 minutes of that, and a part
  whose cache has no entry yet took up to 11 minutes
  ([ADR 0374](../adr/0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md)).

The runs: [48303829173](https://github.com/martinfrancois/seizurecheck/actions/runs/48303829173),
[48317644674](https://github.com/martinfrancois/seizurecheck/actions/runs/48317644674),
[48327558738](https://github.com/martinfrancois/seizurecheck/actions/runs/48327558738) and
[48338300537](https://github.com/martinfrancois/seizurecheck/actions/runs/48338300537), the last
with five parts on Linux and Windows. In the [macOS trial](https://github.com/martinfrancois/seizurecheck/actions/runs/48405283471),
four jobs started together and part 4 waited 23 minutes for a runner. The required checks
reported after 46 minutes 49 seconds.

### Real footage on every platform

The release gate for identical platforms needs more than `ci/check.sh platform`: the same results
on the real footage. A run by hand chooses it with the input `footage`:

```sh
gh workflow run ci.yml --ref <branch> -f footage=all       # every file whole, for a release candidate
gh workflow run ci.yml --ref <branch> -f footage=harmless  # the 25 harmless clips only
```

After its other checks, part 0 of each platform runs `cargo xtask real-footage`, in the CI
container on Linux; the other parts do not wait for it.
It downloads each file by its digest and compares the verdicts, the analysis versions and the
report digests with `docs/reference-set/real-footage-results.toml`, which a Linux x86-64
run recorded. A job fails on any difference and names the file. When the Linux job fails in the
same way as the other two, the pins are stale: record them again as
[Real footage](../reference-set/real-footage.md#when-the-results-change) says. The maintainer's
recordings of broadcasts are never on a runner, and the broadcast test prints a notice for each
one it skips.
[ADR 0290](../adr/0290-pin-the-report-digest-of-each-whole-footage-file.md) has the reasons.

That comparison gives a file one thread on the runners. The two files above 1920x1080 get
every processor, but one has 60 frames a second and the other 10 bits. One pattern scan can answer for
ITU-R BT.1702-3 and NHK/JBA at once and leave out lines that have not changed, but the program uses
it only for all six rule sets on four threads or more, with memory to spare, and for 8-bit SDR
video, progressive, with colour and at most about 25 frames a second, or about 30 where the width is a
multiple of 64. So a second step on Linux and Windows runs

```sh
cargo xtask real-footage --offline --shared-pattern-scan
```

It checks the clips that `[shared_pattern_scan]` in `docs/reference-set/real-footage.toml` names,
one after the other on four threads, against the same pins, and fails when the scan did not run with
lines it knew to be unchanged. No real clip gets as far as comparing the lines of the two rule sets,
so a generated clip in `crates/seizurecheck-cli/tests/cli.rs` covers that step on every platform.
With 4.5 GB of memory stated, both clips reach the scan on four threads, the larger one in the small
parallel pass. With 3.5 GB the larger one doesn't. macOS leaves the step out, as its runner has 7 GB for
everything.
[ADR 0497](../adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md)

On the macOS runner, `ci/macos-footage.sh` adds `--memory 11GB` for
`big-buck-bunny-forest-2160p60.mp4` and `cosmos-laundromat-4k-10bit.mp4`. The other clips use
the program's default memory check. The footage task still runs each 4K clip alone and compares
the results against the same Linux pins.
[ADR 0380](../adr/0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md)
[ADR 0572](../adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md)
[ADR 0534](../adr/0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md)

On the hosted runners, `harmless` added 21.5 minutes to part 0 on Linux and 39 minutes on
Windows ([run 48303829173](https://github.com/martinfrancois/seizurecheck/actions/runs/48303829173),
9 December 2026). macOS and `all` have no hosted measurement in parts yet. Estimated from a local
run for runners with 2 processors on Linux and Windows and 3 on macOS, `all` adds about 2 h 20 min
on Linux and Windows and 1 h 30 min on macOS, and `harmless` about 24 minutes on macOS; the record
has the arithmetic. The hosted Linux and Windows runners have 4 processors now. Use `harmless` to try the workflow and `all` once
on the candidate. That `all` run is the identical-platforms gate: it runs on the public repository and
must be green before the first release
([ADR 0297](../adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).

## The release workflow

`.github/workflows/release.yml` builds the release archives on all five platforms. It runs when a
release is cut and as a dry run by hand, never on a pull request. Its Linux jobs call `ci/run`
like the CI job. [Releasing](../releasing.md) has the steps. The
[v0.1.0 publication run](https://github.com/martinfrancois/seizurecheck/actions/runs/48402421344)
built and smoke-tested all five archives.

## The decoder on macOS and Windows

On the 0.1.0 candidate, the decoder integration tests passed on Linux x86-64, macOS
ARM64 and Windows x86-64. Each runner reported 286 passed and one ignored, including a pass for
the test that compares each decoded fixture with its pinned digest. The macOS ARM64 linker
printed its known [QTKit warning](https://github.com/martinfrancois/seizurecheck/issues/19).
[Native platform logs](https://github.com/martinfrancois/seizurecheck/actions/runs/48330830985)

The [first-release checklist](../first-release-checklist.md#the-evidence) records the footage
comparison on those platforms and the separate macOS run for the two 4K files. macOS x86-64 and
Linux ARM64 have release smoke tests. The pull-request workflow runs the workspace tests on
Linux x86-64, macOS ARM64 and Windows x86-64.

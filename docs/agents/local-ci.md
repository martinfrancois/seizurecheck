# Local CI and platforms

How the checks run, on a maintainer's machine and on GitHub, and what is and is not verified on
macOS and Windows.

## One script, one image

`ci/check.sh` is the list of checks. `ci/run` builds the image described by `ci/Containerfile` and
runs that script in it. The Linux job of `.github/workflows/ci.yml` calls `ci/run` too, so a local
run and the hosted Linux job execute the same commands with the same tools.

```sh
ci/run                                  # every check, as CI runs them
ci/run cargo xtask fetch-ffmpeg         # once per checkout, before a single command that builds
ci/run cargo test -p seizurecheck-cli       # one command with the pinned tools
ci/run openspec status --change <name>  # OpenSpec without a local install
```

While the repository is private, one `ci/run` may check several approved pull requests on a
combined branch. [Default workflow](default-workflow.md#one-complete-check-for-several-pull-requests)
has the steps and says what such a pass proves.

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

`SEIZURECHECK_BROADCASTS=/path/to/directory ci/run` also mounts the owner's copies of real
broadcasts read-only, for the test that checks them; see
[the reference set](../reference-set/README.md).

`SEIZURECHECK_FOOTAGE=/path/to/directory ci/run` mounts the directory that keeps the real footage
and adds a check, `cargo xtask real-footage --offline harmless`, which runs the harmless clips
already in that directory through the command and compares the verdicts and report digests with
the pinned ones. Where the free memory holds the tests, their memory limit but at least
3,000 MB, and 8,600 MB more, it starts before the tests and runs beside them, its output follows
the smoke test, and a step that fails before its end stops it; elsewhere it runs after the smoke
test ([ADR 0316](../adr/0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md)).
[Real footage](../reference-set/real-footage.md#running-it) says how long it took. Fill the
directory once with
`SEIZURECHECK_FOOTAGE=/path/to/directory ci/run cargo xtask real-footage harmless`; see
[Real footage](../reference-set/real-footage.md).

`ci/run` needs `podman` or `docker` and nothing else. It keeps Cargo's downloads, the build output
and the FFmpeg libraries in named volumes, so the checkout stays clean, a second run is fast, and
the FFmpeg libraries are downloaded once per checkout. Set `SEIZURECHECK_CONTAINER_ENGINE` to choose
between the two engines, and `CARGO_BUILD_JOBS` to limit parallel compiler jobs on a shared
machine. `SEIZURECHECK_TEST_MEMORY_MB` sets the memory the flash and pattern tests of the core
analyse within. Unset, a single test command uses 1.8 GB, and the complete check takes a limit
from the processors and the free memory of the machine and prints it;
[Testing](testing.md#tests-give-the-same-result-everywhere) says what the limit does. `SEIZURECHECK_WRITE_SCHEMA`, `SEIZURECHECK_WRITE_EXAMPLE_JSON` and
`SEIZURECHECK_WRITE_EXAMPLE_HTML` make the report crate's tests write their pinned files again;
[Testing](testing.md#pinned-outputs-of-the-report-crate) says when. `ci/run` passes each of these
variables into the container, and a test of `xtask` fails when a test program under
`crates/*/tests` names a `SEIZURECHECK_` variable that `ci/run` does not pass.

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
| Specs and changes | `openspec validate --all --strict --no-interactive` |
| Licences, advisories, bans, sources | `cargo deny --locked check` |
| Third-party licence list is current | `cargo about generate` writes `release/THIRD-PARTY.txt` again and compares it with the committed file |
| Workflow lint | `actionlint` |
| Shell script lint | `shellcheck` on `ci/check.sh`, `ci/run`, `ci/in-container.sh`, `ci/issue.sh`, the script that generates the decoder fixtures and the Trace vendoring script |
| FFmpeg libraries in place | `cargo xtask fetch-ffmpeg`, which downloads once and then does nothing |
| Lints | `cargo clippy --locked --workspace --all-targets`, warnings are errors |
| Real footage, only where `SEIZURECHECK_FOOTAGE` is set, beside the tests and the smoke test where `cargo xtask footage-beside` prints `beside` | `cargo xtask real-footage --offline harmless` |
| Tests | `cargo test --locked --workspace`, under the memory limit `cargo xtask test-memory` prints when `SEIZURECHECK_TEST_MEMORY_MB` is unset |
| The program's report | `cargo xtask smoke-test`: the program's JSON report on a generated video has the digest pinned in `xtask/src/smoke.rs` |
| Real footage, only where `SEIZURECHECK_FOOTAGE` is set, where it did not run beside the tests | `cargo xtask real-footage --offline harmless` |
| The fuzz target is formatted, its lockfile is current, and it builds | `cargo fmt --check`, `cargo fetch --locked` and `cargo fuzz build -s none` on `crates/seizurecheck-decode/fuzz`, not in `ci/check.sh platform`; see [Testing](testing.md#fuzzing-the-decoder) |

When a check fails, fix its cause. Never weaken a check, skip it or mark its finding as accepted
to get a pass, unless the owner decides so and a decision record says why.

## Without a container

rustup installs the Rust version from `rust-toolchain.toml`; make it the default with
`rustup default`. Then `mise trust && mise install` in the repository root installs the tools
from `mise.toml`, and builds cargo-fuzz with that Rust. Then `ci/check.sh` runs the same checks
directly. This needs a C compiler for linking and libclang for the FFmpeg bindings, which
the image has and some machines lack, and `curl` and `tar` with xz support for
`cargo xtask fetch-ffmpeg`. See [Dependencies](dependencies.md#the-ffmpeg-libraries).
The container run is the reference: a pass without it does not replace `ci/run` before a pull
request.

mise asks for `mise trust` once per checkout, and again in every new Git worktree, before it reads
`mise.toml`.

## What changes the image

`ci/run` rebuilds the image whenever `ci/Containerfile`, `rust-toolchain.toml` or `mise.toml`
changed, and reuses the cached layers otherwise. The image installs Rust from `rust-toolchain.toml`
and the other tools from `mise.toml`; see [Dependencies](dependencies.md) for where each version is
set.

## Hosted CI and the three platforms

seizurecheck must give identical verdicts on Linux, macOS and Windows, on x86-64 and ARM64. The
workflow has a job for each platform from the first day. `ubuntu-24.04` and `windows-2025` are
x86-64, and `macos-15` is ARM64.

While the repository is private, hosted minutes are scarce. GitHub gives an account a monthly
allowance of minutes for its private repositories, and the owner's account often uses it up:

- GitHub schedules the Linux job on every pull request and every push to `main`.
- The macOS and Windows jobs start only by hand, when minutes are available:
  `gh workflow run ci.yml --ref <branch>`. They run `ci/check.sh platform`, which fetches the
  FFmpeg libraries of the platform and runs Clippy and the tests. The other checks read text that
  is the same everywhere and run in the Linux job only.
- The macOS job prints one linker warning: the file of the QTKit framework is ignored because it
  has no ARM64 part. `ffmpeg-sys-next` names that framework for every static macOS build, and
  nothing in seizurecheck uses it. The warning is expected until the crate stops naming it, which
  [its issue about QTKit](https://github.com/zmwangx/rust-ffmpeg-sys/issues/114) tracks. Any other
  warning in a job log is a finding.
- Never arm GitHub's auto-merge on a pull request here. Merge after the checks ran and passed.

Once the repository is public, all three jobs run on every pull request and every push to `main`
without any edit: the workflow reads the repository's visibility. The workflow can only make them
run. To make them mandatory, the owner sets a ruleset for `main` in the repository settings that
requires the three jobs, at the time the repository becomes public. The reasons are in
[ADR 0004](../adr/0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md).

Until then, treat anything that can differ by platform with extra care: file paths, line endings,
floating-point functions, iteration order. [Rust style and determinism](rust-style.md) has the
rules.

### Real footage on every platform

The release gate for identical platforms needs more than `ci/check.sh platform`: the same results
on the real footage. A run by hand chooses it with the input `footage`:

```sh
gh workflow run ci.yml --ref <branch> -f footage=all       # every file whole, for a release candidate
gh workflow run ci.yml --ref <branch> -f footage=harmless  # the 24 harmless clips only
```

After the other checks, each job runs `cargo xtask real-footage`, in the CI container on Linux.
It downloads each file by its digest and compares the verdicts, the analysis versions and the
report digests with `docs/reference-set/real-footage-results.toml`, which a Linux x86-64
run recorded. A job fails on any difference and names the file. When the Linux job fails in the
same way as the other two, the pins are stale: record them again as
[Real footage](../reference-set/real-footage.md#when-the-results-change) says. The owner's copies
of broadcasts are never on a runner, and the broadcast test prints a notice for each one it skips.
[ADR 0290](../adr/0290-pin-the-report-digest-of-each-whole-footage-file.md) has the reasons.

Neither input has run on a hosted runner yet. From a local run, `all` adds about 2 h 20 min to the
Linux and Windows jobs and 1 h 30 min to the macOS job, and `harmless` about 36 and 24 minutes;
the record has the arithmetic. With macOS minutes counted ten times, `all` costs roughly 1,700
billed minutes while the repository is private, so use `harmless` to try the workflow and `all`
once on the candidate.

### Hosted audit

At the end of a batch of merged pull requests, inspect their hosted runs and the jobs on
`main` with `gh run view <run-id>`. Use the steps and logs to identify the result.

- Fix code or workflow failures through the normal review and local checks. Verify the
  affected hosted job when a runner is available.
- Record billing or queue failures that stopped a job before its checks ran as provider
  failures. Record jobs still in the queue as pending.
- State which platform checks ran and their results in the pull request or batch record.
  The local container run covers Linux. Record macOS and Windows separately, including
  when their checks have yet to run.

## The release workflow

`.github/workflows/release.yml` builds the release archives on all five platforms. It runs when a
release is cut and as a dry run by hand, never on a pull request, so it costs no minutes
otherwise. Its Linux jobs call `ci/run` like the CI job. [Releasing](../releasing.md) has the
steps, and [issue 43](https://github.com/martinfrancois/seizurecheck/issues/43) lists what its first
hosted run must confirm.

## The decoder on macOS and Windows

`seizurecheck-decode` links native FFmpeg libraries, so it is the crate that can differ most between
platforms. What is verified for it:

- Linux x86-64: `ci/run` passes.
- macOS ARM64 and Windows x86-64: the three-platform workflow ran once on an early state of the
  crate, run 43526555126. Each job fetched the FFmpeg archive of its platform, linked it and
  passed every test of the crate, with the same pinned digests of the decoded frames as on Linux.
- Everything that changed after that run is unverified on macOS and Windows: the colour tags read
  as stored numbers, the choice of the video stream when FFmpeg ranks cover art above it, the
  reading of H.264 frame numbers in `crates/seizurecheck-decode/src/h264.rs`, packets without data,
  the directory handling of `cargo xtask fetch-ffmpeg` with its tests, and 28 fixtures with
  their digests. An Actions budget on the account stops every hosted job before its first
  step, so the run could not be repeated.
- The workflow, `.cargo/config.toml`, the pin file and the manifests are the ones of that run.
- macOS x86-64 and Linux ARM64 have a pinned archive and no job.

[Issue 23](https://github.com/martinfrancois/seizurecheck/issues/23) tracks the run that is missing:
`gh workflow run ci.yml --ref main -R martinfrancois/seizurecheck`, as soon as hosted jobs start
again or the repository is public. Whoever runs it replaces this list with the result.

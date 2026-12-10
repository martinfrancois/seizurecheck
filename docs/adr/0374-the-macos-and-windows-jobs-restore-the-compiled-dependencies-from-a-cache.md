---
status: accepted
date: 2026-12-09
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The macOS and Windows jobs restore the compiled dependencies from a cache

## Context and Problem Statement

Every hosted job starts on a fresh runner, and `ci.yml` had no cache step. Since the checks run
in parts on runners of their own
([ADR 0373](0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md)), each part downloads
the crates and compiles the workspace and its dependencies again. On the first runs in parts, a
Windows part took 5.3 to 6.7 minutes from its start to compiled test programs, a Linux part 3.3
to 4.1 minutes. The Linux job runs `ci/run`, which keeps Cargo's downloads and the build output
in two volumes of the container engine; a hosted cache saves directories, not volumes. What keeps
the compiled dependencies from one run to the next?

## Decision Drivers

* An established action comes before a cache step of our own
  ([Dependencies](../agents/dependencies.md#established-solutions-before-own-ones)).
* A cache must not change a result: whatever it restores, Cargo must rebuild what changed.
* The repository has 10 GB of cache space; a pull request's cache must not push out `main`'s.
* A cache stays only where it makes a part measurably faster.

## Considered Options

* Swatinem/rust-cache on macOS and Windows
* Swatinem/rust-cache on all three, with `ci/run` mounting runner directories on Linux
* actions/cache with keys of our own
* sccache with the GitHub Actions cache as its storage
* No cache

## Decision Outcome

Chosen option: "Swatinem/rust-cache on macOS and Windows", because it is the established cache
for Cargo, it keys on what decides a build, it drops the workspace's own crates before it saves,
so nothing of the change under test comes from the cache, and it saved about 2 minutes of each
Windows part. On Linux the same cache saved nothing measurable, so the Linux job builds in the
container's volumes as before.

Every macOS and Windows part restores the cache of its platform. Part 0 saves it when no cache had
the same key, because part 0 also runs Clippy; a pull request that leaves the dependencies alone
restores the exact key `main` saved and saves nothing. The key also holds digests of the FFmpeg
pin and of `xtask/src/ffmpeg.rs` and `xtask/src/main.rs`, which hold the code that fetches the
libraries, so that a change to that code fetches them again and is checked.

The FFmpeg libraries go in the same cache, in a directory outside the build directory: the cache
step empties every directory there of all but Cargo's own output before it saves, which left
`target/ffmpeg` without the stamp file `cargo xtask fetch-ffmpeg` checks. With the libraries in
place, the fetch finds them and the bindings are not built again. The two jobs set `FFMPEG_DIR`
for this, so no hosted job uses the directory `.cargo/config.toml` names for everyone else; the
xtask test `cargo_names_the_ffmpeg_directory_in_the_build_directory` checks that it still names
it.

### Consequences

* Good, because a Windows part compiles only the workspace's own crates: 9 instead of 139.
* Good, because `ci/run` and the Linux job stay as they were.
* Bad, because the first run of a pull request that changes `Cargo.lock`, the toolchain, the
  FFmpeg pin or one of the two xtask files compiles everything; its part 0 saves a cache for the
  pull request's later runs, and `main` saves its own after the merge.
* Neutral, because the caches are small against the 10 GB: 328 MiB for Windows and 212 MiB for macOS on the five-part trial branch.

### Confirmation

The step "Restore the compiled dependencies" of each macOS and Windows part names the key it
restored, and `gh cache list` lists the caches. The action is pinned by its commit in `ci.yml`, as
[Dependencies](../agents/dependencies.md) asks.

## Pros and Cons of the Options

### Swatinem/rust-cache on macOS and Windows

[Swatinem/rust-cache](https://github.com/Swatinem/rust-cache) (1,991 stars, release 2.9.3 on
20 October 2026) caches Cargo's home and the build directory, keyed on the toolchain, the lockfile
and the manifests.

* Good, because it is the established cache for Cargo on GitHub Actions.
* Good, because it removes the workspace's crates and stale files before it saves.
* Bad, because the Linux parts still compile the dependencies, about 20 seconds of each.

### Swatinem/rust-cache on all three, with `ci/run` mounting runner directories on Linux

`ci/run` mounts three runner directories where it mounts its volumes otherwise, one of them for
the FFmpeg libraries, the cache step saves them, and a last step gives them back to the runner's
user, because the container writes them as root. This was tried; see More Information.

* Good, because one cache setup serves all three platforms.
* Bad, because on Linux it saved no time: the dependencies compile in about 20 seconds there, and
  restoring the 401 MB cache took about as long.
* Bad, because `ci/run` would have three variables that only the hosted Linux job sets, and the
  Linux job would install the toolchain on the runner as well, for the cache step to read the
  workspace.

### actions/cache with keys of our own

The general cache action, with paths and keys written in `ci.yml`.

* Good, because it is GitHub's own action.
* Bad, because the keys and the cleaning before a save would be ours to get right, which is what
  rust-cache already does.

### sccache with the GitHub Actions cache as its storage

[sccache](https://github.com/mozilla/sccache) caches each compiler call.

* Good, because it can also serve a workspace crate that did not change.
* Bad, because every compiler call goes to the cache service, one request each.

### No cache

Every part downloads the crates and compiles everything, as the one job per platform did.

* Good, because nothing is kept between runs.
* Bad, because every Windows part pays the whole compile, about 2 minutes more than with the
  cache.

## More Information

Seconds from the start of a part to its compiled test programs, parts 1 to 4, in a run whose
cache step found no entry yet
([48303829173](https://github.com/martinfrancois/seizurecheck/actions/runs/48303829173)) and the
next run, which restored the entry that run saved
([48317644674](https://github.com/martinfrancois/seizurecheck/actions/runs/48317644674)). Both
ran on Linux and Windows with the cache step on both; macOS was left out of both, because the
release of 0.1.0 needed its runners.

| Platform | No entry yet | Entry restored | Mean saved |
| --- | --- | --- | --- |
| Windows | 320, 387, 384, 403 | 250, 314, 191, 257 | 121 s |
| Linux | 200, 197, 204, 248 | 182, 248, 184, 229 | 1 s |
| macOS | 235, 171, 230, 244 | Unmeasured | Unmeasured |

The macOS cold times come from [run 48405283471](https://github.com/martinfrancois/seizurecheck/actions/runs/48405283471).
Part 0 saved its cache after the four other parts had started.

On Linux the cache cut the crates compiled from 127 to 9, but the restore took 14 seconds and the
compile of the test programs, which the cache cannot serve, took 1 minute 14 seconds to
1 minute 47 seconds with it and 1 minute 28 seconds to 2 minutes 4 seconds without it.

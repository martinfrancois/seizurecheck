---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's instruction to decide alone what is easy to change"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Run the checks from one script in a pinned container image

Narrowed by
[ADR 0373](0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md), under which
`ci/check.sh` also takes the number of a part, and the hosted jobs run the parts on runners of
their own.

## Context and Problem Statement

While this repository is private, hosted CI often can't run: the account's monthly allowance of
hosted minutes for private repositories is regularly used up, and a job then fails without
running a step. The checks a maintainer runs locally are then the only verification a pull request
gets. Those checks need a Rust
toolchain, a C compiler for linking, cargo-deny, the OpenSpec command and two linters, each in a
known version. Development machines differ: the machine most of the first work happens on has no
C compiler and no way to install one system-wide. How do the checks run so that every machine and
the hosted Linux job execute the same thing?

## Decision Drivers

* A local pass must mean what a hosted pass will mean.
* A machine with only a container engine must be able to run everything.
* Each tool version is set in one place.
* A later build that links FFmpeg needs a C toolchain that is the same everywhere.
* Downloads that run as part of the build must be verified.

## Considered Options

* One script, run in a container image built from the repository
* One script, run directly on each machine with tools from mise and rustup
* The checks written out in the workflow file

## Decision Outcome

Chosen option: "One script, run in a container image built from the repository", because it is the
only option that gives a machine without a C compiler a complete run and gives every machine the
same compiler, linker and tools as the hosted Linux job.

### Consequences

* Good, because `ci/run` is the whole instruction: it needs `podman` or `docker` and nothing else.
* Good, because the hosted Linux job calls `ci/run` too, so the list of checks exists once, in
  `ci/check.sh`.
* Good, because the image installs Rust from `rust-toolchain.toml` and the other tools from
  `mise.toml`, so no version is written twice.
* Bad, because the first run on a machine builds the image, which comes to about 2 GB and takes
  a few minutes. Later runs reuse the cached layers.
* Bad, because the Debian packages in the image are not pinned one by one. They come from the
  pinned base image's package sources at build time, so two builds weeks apart can differ in a
  patch level of clang or git.
* Bad, because macOS and Windows can't run the Linux image. Their hosted jobs run the same script
  directly, see [ADR 0004](0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md).
* Neutral, because `rustup-init` is checked against SHA-256 values written in `ci/Containerfile`,
  which a rustup update must replace by hand. rustup publishes no signature to check instead.

### Confirmation

`ci/run` on a clean checkout ends with "All checks passed." `.github/workflows/ci.yml` calls
`ci/run` in its Linux job. Every tool version a build or a check uses is set in exactly one of
`rust-toolchain.toml`, `mise.toml`, `ci/Containerfile` and the workflow file.

## Pros and Cons of the Options

### One script, run in a container image built from the repository

`ci/check.sh` lists the checks, and `ci/Containerfile` describes an image on a Debian base pinned
by digest, with clang, rustup, the Rust version from `rust-toolchain.toml` and the tools from
`mise.toml`. `ci/run` builds the image, mounts the checkout, keeps Cargo's cache and build output
in named volumes, and runs the script.

* Good, because the toolchain is identical on every machine that runs it.
* Good, because the checkout stays clean: build output goes to a volume.
* Good, because `ci/run <command>` gives any single command the pinned tools.
* Bad, because it needs a container engine.

### One script, run directly on each machine with tools from mise and rustup

`ci/check.sh` runs on the host. rustup installs the Rust version and `mise install` the other
tools.

* Good, because there is no image to build and runs start faster.
* Bad, because linking needs a C compiler from the host, in whatever version the host has, and
  some machines have none.
* Bad, because the later FFmpeg build would see a different C toolchain on every machine.

This stays available as a convenience, and the macOS and Windows jobs use it. It does not replace
`ci/run` before a pull request.

### The checks written out in the workflow file

Each check is a step in `.github/workflows/ci.yml`, with setup actions for the tools.

* Good, because it is the common GitHub layout and each step shows up separately in the run.
* Bad, because the checks can then only run on GitHub, which for this repository means they
  often do not run at all.
* Bad, because a local script would be a second list that drifts from the first.

## More Information

Where the decision comes from: the implementing coding agent proposed a pinned toolchain, a
container image for Linux builds and local CI, and one script that runs exactly what CI runs.
martinfrancois did not rule on it. In the planning interview of 2026-11-13 (19:24 UTC) he told the
agents to work on their own and to decide and report later whatever is easy to change. This record
is that report.

mise is downloaded from its GitHub release and checked with minisign against the project's public
key, which is written in `ci/Containerfile`. mise in turn verifies the tools it installs through
its aqua backend. The alternative for mise, a container image from a registry, was dropped: the
image on Docker Hub stopped at a 2025 version, and the one on GitHub's registry carries no release
dates, which the seven-day wait in
[ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md) needs.

`ci/check.sh` takes one optional argument, `platform`, that limits it to Clippy and the tests. The
macOS and Windows jobs use it, because the other checks read text that is the same on every
platform.

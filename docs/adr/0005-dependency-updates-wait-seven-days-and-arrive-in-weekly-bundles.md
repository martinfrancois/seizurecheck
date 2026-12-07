---
status: superseded by [ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for pinning Rust 1.99.1 and leaving Cargo.lock maintenance off, under martinfrancois's instruction to decide alone what is easy to change"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Dependency updates wait seven days and arrive in weekly bundles while the repository is private

Superseded by [ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md),
which keeps the seven-day wait and opens one pull request per update.

Narrowed by
[ADR 0321](0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md),
which exempts a release of the own FFmpeg build from the wait when the pull request that pins it
tests the build.

## Context and Problem Statement

seizurecheck pins everything it builds with: crates, the Rust toolchain, Node and OpenSpec, cargo-deny
and the linters, the container base image, rustup, mise and the GitHub actions. Pins that nobody
updates turn into known vulnerabilities, and the project is meant to stay usable for years. A
release that is installed the hour it appears is the other risk: a compromised or broken release
is usually found and pulled within days. Hosted CI often can't run for this repository while it is
private, because the account's allowance of hosted minutes is regularly used up. How are updates
proposed, checked and merged?

## Decision Drivers

* Every pinned version must be tracked by something that proposes updates.
* A new release is not used before it is seven days old. A security fix is exempt.
* An update merges on evidence from checks that ran, never on the absence of a failure.
* A private repository should get few pull requests.
* The same policy as martinfrancois's other private repositories, so one set of habits applies.

## Considered Options

* Renovate with a seven-day wait and two weekly bundles
* Renovate with its default settings
* Dependabot
* Updates by hand

## Decision Outcome

Chosen option: "Renovate with a seven-day wait and two weekly bundles", because Renovate reads
every file this repository pins versions in, can hold a release back by its age, and its bundle
and schedule settings match martinfrancois's other private repositories.

### Consequences

* Good, because one configuration covers `Cargo.toml` and `Cargo.lock`, `rust-toolchain.toml`,
  `mise.toml`, the base image digest and the two version arguments in `ci/Containerfile`, and the
  action SHAs in the workflow. A local dry run on 2026-11-13 found 21 dependencies in 7 files.
* Good, because a release younger than seven days is held back. The same dry run saw Rust 1.100.0,
  Node 24.22.3 and mise 2026.11.8 and marked all three as pending.
* Good, because security fixes are proposed at once, in their own pull requests.
* Bad, because no update merges on its own when the hosted minutes are used up. A maintainer or
  agent then runs `ci/run` on each bundle and merges it.
* Bad, because the crates that only `Cargo.lock` names move only with a direct update or a
  security fix, since lock file maintenance is off. See More Information.
* Bad, because three updates need work by hand: a Rust update needs a look at the release notes,
  an OpenSpec update needs the skills regenerated and the forked schema compared, and a rustup
  update needs two checksums replaced. Each carries a note in its pull request.

### Confirmation

`renovate-config-validator --strict` accepts `renovate.json`. A local run,
`renovate --platform=local --dry-run=lookup`, lists the files and dependencies Renovate found.
`rust-toolchain.toml`, `mise.toml`, `ci/Containerfile` and the workflow hold exact versions or
digests, and the member `Cargo.toml` files hold exact `=` requirements.

## Pros and Cons of the Options

### Renovate with a seven-day wait and two weekly bundles

Renovate's recommended base, plus: `minimumReleaseAge` of seven days with a release date required,
exact pins and digests, a Friday schedule, one bundle named "Routine dependency updates" for minor,
patch and digest updates and one named "Reviewed dependency updates" for major updates and for the
dependencies a check can't judge, and security updates outside the schedule and the wait.

* Good, because it covers every pin in the repository, including the ones in the Containerfile
  and `mise.toml`.
* Good, because the wait and the security exemption are settings, with nothing to build.
* Bad, because the configuration is long and each exception needs a written reason.

### Renovate with its default settings

Renovate's recommended base alone: one pull request per update, as soon as a release appears.

* Good, because there is almost no configuration.
* Bad, because releases are proposed the day they appear.
* Bad, because a private repository gets a pull request per dependency.

### Dependabot

GitHub's built-in updater, with a `dependabot.yml`.

* Good, because it needs no app and reads Cargo and GitHub Actions files.
* Bad, because it does not read `mise.toml` or the version arguments in a Containerfile, so part
  of the pins would go untracked.
* Bad, because martinfrancois's other repositories use Renovate, and a second tool means a second
  set of habits.

### Updates by hand

Someone checks for new releases from time to time.

* Good, because nothing runs unattended.
* Bad, because it does not happen. The tool this project hopes to replace stopped being
  maintained years ago.

## More Information

Where the decision comes from: Renovate with the seven-day wait and the bundles is martinfrancois's
standing policy for his private repositories. It was not discussed in the planning interview of
2026-11-13, in which he only asked that the tool not decay with age. Two choices in this
repository are the implementing coding agent's, made under martinfrancois's instruction from that
interview to decide alone what is easy to change and to report it afterwards.

**Rust 1.99.1, not 1.100.0.** Rust 1.100.0 was released on 2026-11-12, one day before the
toolchain was pinned. The seven-day wait applies to the toolchain as to everything else, so
`rust-toolchain.toml` names 1.99.1, released on 2026-10-15, and Renovate proposes 1.100.0 once it
is old enough.

**No lock file maintenance yet.** Renovate's own documentation says that `minimumReleaseAge` does
not apply to lock file maintenance, because the package manager picks the versions. Cargo can
apply the wait itself from version 1.100 on, through `registry.global-min-publish-age`. With Rust
1.99.1 pinned, that setting has no effect, so turning lock file maintenance on now would pull in
releases of any age. `docs/agents/dependencies.md` has the steps to take when the toolchain
reaches 1.100, and the Renovate rule for Rust points to them.

Two exceptions to the seven-day wait exist. OpenSpec 2.0.0 was adopted two days after its release
by martinfrancois's decision, see [ADR 0002](0002-openspec-changes-with-a-decision-review-step.md).
Security fixes are always exempt.

When the repository is published, the same pull request switches `renovate.json` to martinfrancois's
pattern for public repositories: no schedule, no bundles, and stale branches rebased.

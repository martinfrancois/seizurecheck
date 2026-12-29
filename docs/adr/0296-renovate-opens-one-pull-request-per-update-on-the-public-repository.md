---
status: accepted
date: 2026-11-29
decision-makers: [martinfrancois, "implementing coding agent, for keeping Renovate's own merge after checks that ran and the rules for single dependencies"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Renovate opens one pull request per update on the public repository

Narrowed by
[ADR 0321](0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md),
which exempts a release of the own FFmpeg build from the wait when the pull request that pins it
tests the build.

Narrowed by [ADR 0348](0348-openspec-2-3-0-is-adopted-before-its-seven-day-wait.md), which adopts
OpenSpec 2.3.0 five days after its release, as a one-time exception martinfrancois allowed.

Narrowed by [ADR 0458](0458-cargo-enforces-the-seven-day-wait.md), which adds a separate
maintenance pull request for dependencies pinned only in the lockfiles. It also requires
review before a security update merges.

Narrowed by [ADR 0654](0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md),
which proposes the two images of the fuzzer together once a week.

## Context and Problem Statement

[ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md) set up
Renovate for the private repository: a seven-day wait for new releases, security fixes at once,
and the updates bundled into two pull requests every Friday, because hosted minutes were scarce
and a private repository should get few pull requests. It also said that the publication would
switch `renovate.json` to martinfrancois's pattern for public repositories. On the public repository
the standard runners cost nothing, and a bundle has a cost of its own: one update that fails a
check holds back every other update in it until someone splits it. Which Renovate setup does the
public repository use?

## Decision Drivers

* Every pinned version stays tracked, and a new release still waits seven days. A security fix
  is still exempt.
* An update merges on evidence from checks that ran and passed, never on the absence of a
  failure.
* One failing update must not hold back the others.
* martinfrancois's pattern for public repositories, so one set of habits applies to all of them.

## Considered Options

* One pull request per update, no schedule, the seven-day wait kept
* Keep the two weekly bundles of the private repository
* martinfrancois's public pattern unchanged, with GitHub's auto-merge and none of the rules for
  single dependencies

## Decision Outcome

Chosen option: "One pull request per update, no schedule, the seven-day wait kept", because it is
martinfrancois's public pattern, it keeps each update apart, and it keeps the rules that the
seven-day wait and this repository's own pins need.

What changes against ADR 0005:

* No schedule, and no "Routine dependency updates" or "Reviewed dependency updates" bundle. Each
  update gets its own pull request once it is seven days old.
* `:rebaseStalePrs`, so a pull request is rebased when `main` moves, as the required checks
  need a branch that is up to date
  ([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)).
* `separateMultipleMajor: true`, so each major version of a dependency gets a pull request of its
  own, not only the newest one.

What stays: the seven-day wait with a release date required, security fixes outside the wait in
their own pull requests, exact pins and digests, minor, patch and digest updates merged by
Renovate itself once the checks ran and passed (`automergeType: pr`, `platformAutomerge: false`,
`ignoreTests: false`), and the rules that keep a person on the Rust toolchain, OpenSpec, rustup,
cargo-about and the FFmpeg build, each with its note.

This supersedes ADR 0005, whose seven-day wait and security exemption it restates.

### Consequences

* Good, because a failing update blocks only itself.
* Good, because an update can arrive once it is seven days old, not on the next Friday.
* Bad, because there are more pull requests, each with three hosted jobs.
* Bad, because the configuration keeps one key that martinfrancois's other public repositories leave
  out: `platformAutomerge: false`. Renovate's own merge waits for checks that ran, with or
  without the ruleset of ADR 0295.

### Confirmation

`renovate.json` has no `schedule` and no `groupName` in its package rules, extends
`:rebaseStalePrs`, and sets `minimumReleaseAge` to 7 days with `vulnerabilityAlerts` exempt.
`renovate-config-validator --strict renovate.json` accepts it. `docs/agents/dependencies.md`
describes the same pull requests.

## Pros and Cons of the Options

### One pull request per update, no schedule, the seven-day wait kept

martinfrancois's public pattern plus the rules for single dependencies that this repository already
had, and Renovate's own merge after checks.

* Good, because each update is reviewed and merged on its own.
* Good, because the dependencies that need a person keep their notes.
* Bad, because `renovate.json` stays longer than martinfrancois's other public configurations.

### Keep the two weekly bundles of the private repository

The configuration of ADR 0005 unchanged after publication.

* Good, because there are few pull requests.
* Bad, because one failing update in a bundle holds back the others.
* Bad, because the bundles existed to save hosted minutes, which a public repository does not
  pay for.

### martinfrancois's public pattern unchanged, with GitHub's auto-merge and none of the rules for single dependencies

Copy the configuration of his other public repositories as it is.

* Good, because every repository of his would have the same file.
* Bad, because a Rust, rustup, OpenSpec, cargo-about or FFmpeg update would merge on its own,
  although each needs work by hand that no check does.
* Bad, because GitHub's auto-merge waits only for the checks a ruleset requires. Without the
  ruleset, it has no check to wait for.

## More Information

martinfrancois's public pattern was read from the `renovate.json` of his public repository
[martinfrancois/java-streams-skill](https://github.com/martinfrancois/java-streams-skill) on
2026-11-29: `config:recommended`, `helpers:pinGitHubActionDigests`, `:rebaseStalePrs`, exact pins
and digests, the seven-day wait with `timestamp-required`, `dependencyDashboardApproval: false`,
`separateMultipleMajor: true`, no schedule and no groups. The pending steps for Rust 1.100 and
lock file maintenance in ADR 0005's More Information still apply; `docs/agents/dependencies.md`
keeps them.

---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Cargo enforces the seven-day wait for registry dependencies

## Context and Problem Statement

[ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)
requires a seven-day wait for routine dependency updates and exempts security fixes.
A crate pinned only in a lockfile could move when a direct dependency changed. Renovate
checked the age of the direct dependency. How do we apply the same wait to the rest of
the resolution and keep those crates up to date?

## Decision Drivers

* Both the main workspace and the decoder fuzz target have a lockfile.
* A young security fix must remain available even if a routine update runs the next day.

## Considered Options

* Have Cargo enforce the wait and review lockfile maintenance separately
* Continue to update transitive dependencies only alongside a direct update or a security fix

## Decision Outcome

Chosen option: "Have Cargo enforce the wait and review lockfile maintenance separately",
because Cargo sees the complete set of candidate versions in each workspace.

Use Cargo's registry age limit in both workspaces. Enable Renovate's lockfile maintenance
with manual merge. This narrows ADR 0296 by allowing a separate pull request that updates
transitive dependencies together. Direct updates keep their individual pull requests.

Require review before a security pull request merges. Renovate still opens it immediately.
[Renovate applies the alert settings last](https://github.com/renovatebot/renovate/blob/45.44.5/lib/workers/repository/init/vulnerability.ts#L156-L173).
Setting `automerge` to false there prevents a minor or patch alert from merging before
someone checks what else moved. This applies to all security alerts, including those
outside Cargo.

Enable `toolSettings.minimumReleaseAgeExcludeSecurityUpdates` so that Renovate can pass
`--config 'resolver.incompatible-publish-age="allow"'` for a crate security alert.
[Renovate 45.44.5](https://github.com/renovatebot/renovate/blob/45.44.5/lib/modules/manager/cargo/minimum-release-age.ts#L37-L59)
checks this setting before it adds the flag. Clearing the age limit on the alert alone
leaves Cargo's limit in place.

### Consequences

* Good, because a manual update from the repository gets the same wait as a routine bot update.
* Bad, because the exception applies to the whole command. Check the dates of other crates
  in the diff and remove unrelated changes.
* Bad, because a later full update [can downgrade a young fix](https://github.com/rust-lang/cargo/issues/17642).
  Check both lockfiles before merging maintenance and defer it if it drops the fix.

### Confirmation

On 2026-12-20, Cargo 1.100.1 running `cargo update --dry-run --verbose` chose `cc` 1.14.0.
Without the limit it chose 1.15.0, then two days old. Setting
`CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` for the command also selected 1.15.0 and
reported its age. Repeat the dry runs when a newer crate is under seven days old.
On a security pull request, verify the selected version in the diff. A Renovate
administrator can disable the exception.

## Pros and Cons of the Options

### Have Cargo enforce the wait and review lockfile maintenance separately

Cargo filters the candidate versions during resolution. Renovate proposes changes even
when every direct pin stays put.

* Good, because transitive fixes can reach the project independently.
* Bad, because a reviewer must check the two lockfiles together.

### Continue to update transitive dependencies alongside other changes

A maintainer checks every new version's publication date when a direct change moves it.

* Good, because there is no separate maintenance pull request.
* Bad, because a transitive fix can wait indefinitely for a direct update.

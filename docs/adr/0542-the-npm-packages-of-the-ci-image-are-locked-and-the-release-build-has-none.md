---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent under the seven-day wait martinfrancois set]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The npm packages of the CI image are locked, and the release build has none

## Context and Problem Statement

`mise.toml` pinned OpenSpec to an exact version. OpenSpec needs about 60 other npm packages, most of
them named by a range, and mise chose their versions when the image was built. No file in the
repository named them, so an image built from scratch took releases of the same hour, and Renovate
could not hold them back for seven days
([ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)). The
release workflow built its Linux archives in that image. How does every npm package get a version
that only a pull request changes?
([issue 454](https://github.com/martinfrancois/seizurecheck/issues/454))

## Decision Drivers

* A new version of any package reaches the image only through a pull request.
* No script of a package runs while the image is built.
* Each version is written once, and Renovate can read the file that holds it.
* The release build runs no program it does not need.

## Considered Options

* A `package.json` and npm's lockfile in `ci/npm/`
* mise's own lockfile
* pnpm with its lockfile

## Decision Outcome

Chosen option: "A `package.json` and npm's lockfile in `ci/npm/`", because npm comes with the pinned
Node, Renovate holds every package in it back for seven days, and GitHub reads the file for its
security alerts.
`ci/npm/package.json` names OpenSpec, and `ci/npm/package-lock.json` holds the version and the digest
of every package. The line in `mise.toml` is gone.

The release workflow builds the stage `release` of `ci/Containerfile`. It holds Rust, clang,
libclang, git, pkg-config and xz-utils, and neither mise nor Node nor a tool that only the checks
use. The stage `full`, which `ci/run` uses for the checks, starts from it.

### Consequences

* Good, because Renovate, `npm audit` and GitHub's alerts see all the packages.
* Good, because every complete check builds on the layers of the release stage, so a change that
  breaks one of them shows before a release.
* Bad, because the lockfile showed at once that OpenSpec 2.4.1 brings `tar` 7.5.24, which has open
  advisories of high severity and no fixed 7.x release. An entry in `overrides` sets 8.1.9.
  `openspec` loads `tar` only through the package `skills`, which installs agent skills, and this
  repository doesn't use that
  ([ADR 0353](0353-the-generated-openspec-skills-are-removed.md)). The entry goes when OpenSpec
  requires a fixed version itself.
* Bad, because a machine without the container needs `npm ci` as a second command after
  `mise install`.

### Confirmation

`npm ci` fails when `package.json` and the lockfile disagree, and when a package doesn't match its
digest. In the built image, `openspec validate --all --strict` passes, and the stage `release`
builds and smoke-tests the archive for x86-64 Linux.

## Pros and Cons of the Options

### A `package.json` and npm's lockfile in `ci/npm/`

npm writes the version and digest of every package into the lockfile, and `npm ci --ignore-scripts`
installs exactly those and runs none of their scripts.

* Good, because GitHub's dependency graph reads `package-lock.json`, so an advisory for any of the
  packages raises an alert, and Renovate answers alerts with a pull request.
* Good, because Renovate passes the date seven days back to npm when it writes the lockfile.
* Bad, because it is a second place for tool versions beside `mise.toml`.

### mise's own lockfile

`mise lock` writes `mise.lock` for the tools of `mise.toml`, and the packages of each npm tool into
a file below `.mise/locks/`.

* Good, because `mise.toml` stays the one file for tools, and the other tools get checksums too.
* Bad, because GitHub's dependency graph does not read those files, so the advisories for `tar`
  would have raised no alert.
* Bad, because Renovate does not carry its seven-day wait into `mise lock`. mise has a setting of its
  own for that, which would repeat the rule in a second place.

### pnpm with its lockfile

pnpm would install the same `package.json` from a `pnpm-lock.yaml`.

* Good, because pnpm runs no install scripts unless they are allowed.
* Bad, because it adds a package manager to pin and update for one program.

## More Information

[mise on lockfiles](https://mise.jdx.dev/dev-tools/mise-lock.html),
[Renovate on mise](https://docs.renovatebot.com/modules/manager/mise/) and
[the files GitHub's dependency graph reads](https://docs.github.com/en/code-security/reference/supply-chain-security/dependency-graph-supported-package-ecosystems),
read on 2026-12-23.

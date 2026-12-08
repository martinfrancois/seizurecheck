---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; release-please and Conventional Commits are his standing setup"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# release-please opens the release pull request and starts the release build

## Context and Problem Statement

The tool version follows Conventional Commits and release-please
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)), martinfrancois's standing
setup. The workspace has six crates that share one version in `[workspace.package]` of the root
`Cargo.toml`, and the crates require each other with exact requirements such as
`seizurecheck-core = { version = "=0.0.0", path = "../seizurecheck-core" }`. Two other numbers must
never move with a release: the JSON report's `schema_version` and each rule set's analysis
version. A release should be cut by merging one pull request. How is release-please set up, and
how does its release start the build of the archives?

## Decision Drivers

* Merging the release pull request is the only manual step.
* The release pull request raises every version the build checks, or `cargo build --locked`
  fails on it, and touches no other number.
* A release is published only with all its files, and never half-filled.
* No secret, token or app that the maintainer has to create.
* While the repository is private, no hosted minute is spent without a person asking for it.

## Considered Options

* The `simple` strategy with marked lines, a draft release, and the build called from the
  release-please workflow
* The `rust` strategy with the `cargo-workspace` plugin
* A release workflow started by the `release` event

## Decision Outcome

Chosen option: "The `simple` strategy with marked lines, a draft release, and the build called
from the release-please workflow", because it is the only option that raises exactly the
workspace's versions and starts the build without a personal token.

* `release-please-config.json` and `.release-please-manifest.json` use manifest mode with one
  package, `.`, of type `simple`. The tag is `v<version>` (`include-component-in-tag: false`).
  The first release is 0.1.0 (`initial-version`; without it release-please starts at 1.0.0),
  and below 1.0.0 a breaking change raises the minor number (`bump-minor-pre-major`).
* The generic updater rewrites the lines that end in `# x-release-please-version`: the workspace
  version and every requirement between the crates, in the manifests the config lists. A
  TOML updater rewrites the version of every package in `Cargo.lock` that has no `source`, which
  are exactly the workspace's own crates. `schema_version` and the analysis versions carry no
  marker and are left alone.
* `draft: true` with `force-tag-creation: true`: merging the release pull request creates a
  draft release and its tag at once. The tag lets release-please find the release on its next
  run, and the draft keeps an incomplete release out of sight.
* `.github/workflows/release-please.yml` runs release-please on every push to `main` once the
  repository is public, and on a manual run at any time. When release-please reports a new
  release, its second job calls `.github/workflows/release.yml` with the tag. That workflow
  builds and checks the five archives, adds the checksums and the reference-set results, attests
  the build provenance and publishes the draft as the latest release.

### Consequences

* Good, because nothing outside the repository is needed: the workflow's own `GITHUB_TOKEN` does
  every step.
* Good, because a failed build leaves a draft that nobody sees, and a rerun of the release
  workflow fills it.
* Bad, because GitHub starts no workflow for a pull request that a workflow's own token opened,
  so CI does not run on the release pull request by itself. Before merging it, a maintainer
  starts it with `gh workflow run ci.yml --ref <release branch>`; `docs/releasing.md` has the
  step.
* Bad, because a new crate with a requirement on another crate of the workspace needs the marker
  and an entry in the config. The test
  `release_please_raises_every_version_of_the_workspace` in `xtask/src/release.rs` fails until
  both are there.
* Bad, because GitHub stores build provenance attestations for private repositories only on
  GitHub Enterprise Cloud, so the publishing job works once the repository is public. No release
  comes before that ([ADR 0019](0019-go-public-bar.md)).

### Confirmation

The test `release_please_raises_every_version_of_the_workspace` checks the markers, the config
and that the manifest's version is the workspace's. The pull request that added this record
applied the updaters of release-please 17.6.0, the version release-please-action v5.0.0 bundles,
to the repository for version 0.1.0: they changed the nine marked lines and the six workspace
entries of `Cargo.lock` and nothing else, and `cargo metadata --locked --offline` accepted the
result.

## Pros and Cons of the Options

### The `simple` strategy with marked lines, a draft release, and the build called from the release-please workflow

release-please writes the changelog and the marked versions, creates a draft release with its
tag, and the same workflow calls the release build.

* Good, because the versions it touches are listed in the repository and tested.
* Bad, because every manifest with a requirement between the crates is listed twice: in the
  manifest itself and in the config.

### The `rust` strategy with the `cargo-workspace` plugin

release-please's own Rust support reads `Cargo.toml` and raises `package.version` of every
member and the versions in `Cargo.lock`.

* Good, because it needs no markers.
* Bad, because the root manifest of this workspace has no `[package]`, and the code of the
  strategy in release-please 17.6.0 throws "is not a package manifest (might be a cargo
  workspace)" for it. The members take their version from the workspace
  (`version.workspace = true`), which it does not handle, and it would replace `=0.0.0` with a
  version without `=`.

### A release workflow started by the `release` event

`release.yml` would start on `release: published`, after release-please has published the
release.

* Good, because the two workflows would not depend on each other.
* Bad, because events caused by a workflow's `GITHUB_TOKEN` start no other workflow, so the
  release would need a personal access token or a GitHub App that the maintainer creates and renews.
* Bad, because the release would be public before its files were attached.

## More Information

release-please-action v5.0.0 is pinned by commit in the workflow. Its `dist/index.js` bundles
release-please 17.6.0, which knows every option the config uses, `force-tag-creation` among
them. The `$schema` of the config names the schema on release-please's main branch, for editors,
so that it needs no update with the action. The updaters were checked with the
`release-please` npm packages 17.6.0 and 17.11.2 alike: the jsonpath
`$.package[?(!@.source)].version` matched the six workspace crates of `Cargo.lock` and nothing
else.

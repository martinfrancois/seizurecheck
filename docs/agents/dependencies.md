# Dependencies

Rules for everything psecheck pins: crates, the Rust toolchain, the tools in `mise.toml`, GitHub
actions, and the container image. The reasons are in
[ADR 0005](../adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md).

## Every version is set in one place

| What | Where |
| --- | --- |
| Rust | `rust-toolchain.toml` |
| Crates | the member `Cargo.toml` files, as exact `=` requirements, and `Cargo.lock` |
| Node, OpenSpec, cargo-deny, actionlint, shellcheck | `mise.toml` |
| Base image, rustup, mise | `ci/Containerfile` |
| GitHub actions | `.github/workflows/`, by full commit SHA with the version in a comment |

`ci/Containerfile` installs Rust from `rust-toolchain.toml` and the tools from `mise.toml`, so
neither file's versions are repeated anywhere. Keep it that way: a version that appears twice
will drift.

## Adding a crate

1. Prefer an established library over hand-written parsing, hashing or encoding. Established means
   actively maintained, 100 or more GitHub stars, and a release in the last 12 months. Where a
   hash function is ours to choose, use SHA3-256.
2. Check that the version, and every new entry it adds to `Cargo.lock`, was published at least
   seven days ago. `https://crates.io/crates/<name>/versions` shows the dates.
3. Write the requirement as an exact version, such as `regex = "=1.13.1"`, and switch off default
   features the code does not use.
4. Run `ci/run`. `cargo deny check` fails on a licence outside the list in `deny.toml`, a known
   vulnerability, a yanked or unmaintained crate, a second version of a crate, and a source other
   than crates.io.
5. A new licence is a decision about what psecheck ships. Add it to `deny.toml` only if it fits the
   rule written there, and say so in the pull request.
6. Choosing between two or more maintained libraries is a decision. Record it, see
   [Specification and decision records](specification-and-decision-records.md).

`psecheck-core` never depends on FFmpeg or on a crate that links it.

## New releases wait seven days

A release of anything is used only once it is seven days old. Most bad releases are found and
pulled within that time. A security fix is exempt: apply it at once, and say in the pull request
which advisory it fixes.

Renovate applies the wait on its own (`minimumReleaseAge` in `renovate.json`). When you update
something by hand, check the release date yourself.

## Renovate pull requests

While the repository is private, Renovate opens its pull requests on Fridays in two bundles:

- **Routine dependency updates** holds minor, patch and digest updates. Renovate merges it on its
  own once the hosted Linux job ran and passed.
- **Reviewed dependency updates** holds major updates and the ones a check can't judge: the Rust
  toolchain, OpenSpec and rustup. Each comes with a note in the pull request that says what to do
  by hand. Do that, then run `ci/run`.

Security fixes arrive in their own pull requests on any day.

When the account's hosted minutes are used up, the Linux job fails without running, and Renovate
merges nothing on its own. That is intended. Run `ci/run` on the branch and merge it when it
passes. See [Local CI and platforms](local-ci.md).

## When the toolchain reaches Rust 1.100

Cargo 1.100 and newer can refuse registry versions younger than a set age. Older Cargo does not
apply the setting, so it is not in the repository yet. In the pull request that moves
`rust-toolchain.toml` to 1.100 or newer:

1. Add this to `.cargo/config.toml`:

   ```toml
   [registry]
   global-min-publish-age = "7 days"
   ```

2. Check that `cargo update --dry-run` skips a version published in the last seven days, and that
   `ci/run` still passes with the committed `Cargo.lock`.
3. Find out how a Renovate security update behaves when the fixed version is younger than seven
   days. `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` lifts the limit for one command.
4. Turn on `lockFileMaintenance` in `renovate.json`, so the crates that only `Cargo.lock` names
   get updates too. Until then they move only with a direct update or a security fix.
5. Supersede ADR 0005 with a record of what was found, and delete this section.

## After an OpenSpec update

`openspec update` regenerates the skills in `.agents/skills/`. The project's schema in
`openspec/schemas/psecheck/` was forked from the built-in `spec-driven` schema and does not follow
it on its own. Fork the new built-in schema under a temporary name, compare, and carry over what
changed. The Renovate pull request repeats these steps.

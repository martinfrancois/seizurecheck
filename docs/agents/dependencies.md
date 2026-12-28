# Dependencies

Rules for everything seizurecheck pins: crates, the Rust toolchain, the tools in `mise.toml`, GitHub
actions, and the container image. The reasons are in
[ADR 0296](../adr/0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md),
which keeps the pins, the seven-day wait and the security exemption of
[ADR 0005](../adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md).

## Every version is set in one place

| What | Where |
| --- | --- |
| Rust | `rust-toolchain.toml` |
| Crates | the member `Cargo.toml` files, as exact `=` requirements, and `Cargo.lock`; the fuzz target's own `Cargo.toml` and `Cargo.lock` in `crates/seizurecheck-decode/fuzz`, see [the fuzz target](#the-fuzz-target) |
| Node, cargo-deny, cargo-about, actionlint, shellcheck, cargo-fuzz, asciinema, agg | `mise.toml` |
| OpenSpec and every npm package it needs | `ci/npm/package.json` for OpenSpec, `ci/npm/package-lock.json` for all of them; see [the npm packages](#the-npm-packages) |
| Base image, rustup, mise | `ci/Containerfile` |
| The images that build and run the fuzzer on GitHub | `.clusterfuzzlite/Dockerfile` and `scripts/fuzz-findings/run-clusterfuzzlite`, by digest |
| GitHub actions | `.github/workflows/`, by full commit SHA with the version in a comment |
| FFmpeg libraries | `crates/seizurecheck-decode/ffmpeg-pin.toml`, as a release tag and a SHA3-256 digest per platform |
| release-please | `.github/workflows/release-please.yml`, as the commit SHA of release-please-action, which bundles release-please |
| seizurecheck's own version | `Cargo.toml`, `[workspace.package]`, raised by release-please; see [Releasing](../releasing.md) |

`ci/Containerfile` installs Rust from `rust-toolchain.toml`, the tools from `mise.toml` and OpenSpec
from `ci/npm/`, so none of these versions is repeated anywhere. Keep it that way: a version that appears twice
will drift.

## Established solutions before own ones

Before you write a library, a tool, a script or a workflow step of your own, search for an
established one that does the job and try it where it could fit. Established means actively
maintained, 100 or more GitHub stars, and a release in the last 12 months. The rule covers the
crates the program uses and the tools around it. Test runners, mutation testing, choosing tests by
what changed, limits on load and memory, and merge queues are all tools of this kind.

Write or keep your own only where it is a real improvement over the established ones, or overcomes
a limitation of theirs that nothing else overcomes. In the pull request, name the ones you looked
at and the limitation that rules each one out, and write a decision record where
[Specification and decision records](specification-and-decision-records.md#when-a-record-is-required)
asks for one. "Ours already works" is not such a limitation. When the search finds no established
one, write your own and say in the pull request what you searched.

martinfrancois, on 1 December 2026 (copyedited): "I don't want you to handle things or solutions for
them that already exist established, unless there's a genuine improvement or limitation of an
existing solution that we can only overcome this way."

## Adding a crate

1. Prefer an established library over hand-written parsing, hashing or encoding, as
   [Established solutions before own ones](#established-solutions-before-own-ones) says. Where a
   hash function is ours to choose, use SHA3-256.
2. Check that the version, and every new entry it adds to `Cargo.lock`, was published at least
   seven days ago. `https://crates.io/crates/<name>/versions` shows the dates.
3. Write the requirement as an exact version, such as `regex = "=1.13.1"`, and switch off default
   features the code does not use.
4. Run `ci/run`. `cargo deny check` fails on a licence outside the list in `deny.toml`, a known
   vulnerability, a yanked or unmaintained crate, a second version of a crate, and a source other
   than crates.io.
5. A new licence is a decision about what seizurecheck ships. Add it to `deny.toml` only if it fits the
   rule written there, and say so in the pull request. Add it to `accepted` in
   `release/about.toml` too.
6. A crate the program uses changes `release/THIRD-PARTY.txt`. Write it again with the command in
   [Releasing](../releasing.md#third-party-licences) and commit it; `ci/run` fails until then.
7. Choosing between two or more maintained libraries is a decision. Record it, see
   [Specification and decision records](specification-and-decision-records.md).

`seizurecheck-core` never depends on FFmpeg or on a crate that links it. Only `seizurecheck-decode` does.

## New releases wait seven days

A release of anything is used only once it is seven days old. Most bad releases are found and
pulled within that time. Two kinds of release are exempt.

**Security fixes.** Apply a security fix at once, and say in the pull request which advisory it
fixes. A point release of FFmpeg can fix memory errors without any advisory; a pull request that
pins it early then names the fixing commits, see
[Security fixes in FFmpeg point releases](#security-fixes-in-ffmpeg-point-releases).

**Releases of seizurecheck's own FFmpeg build.** A release of
[ffmpeg-decode-static](#the-ffmpeg-libraries) may be pinned before it is seven days old, when the
pull request that pins it tests the build in three ways:

1. `every_fixture_decodes_to_its_pinned_digest` passes, and every row that
   `crates/seizurecheck-decode/tests/fixtures/digests.txt` already holds keeps its value, a digest or
   `refused`. A fixture that the pull request adds gets a new row.
2. The 23 MPEG-2 samples of FFmpeg's test suite, listed in
   [MPEG video samples of FFmpeg's test suite](../research/mpeg-samples-of-ffmpegs-test-suite.md),
   give the same result as on `main`: the same exit code, the same report where there is one, and
   the same reason where seizurecheck refuses the sample. A sample whose result the pull request
   changes on purpose, through a change of seizurecheck's own code, is named in the pull request with
   the reason.
3. With `SEIZURECHECK_FOOTAGE` set, `cargo xtask real-footage --offline --require-all check`
   passes without skipping a clip, as in the complete check. See
   [Real footage](../reference-set/real-footage.md#running-it).

The exemption removes only the wait. The steps in
[Moving to another FFmpeg build](#moving-to-another-ffmpeg-build) apply as for any other release.
Say in the pull request what ran and where the results are. If any of the three tests fails, the
exemption does not apply. The exemption covers what the helper repository adds, its patches and
build scripts. The FFmpeg version, dav1d, zlib and the build images inside a release wait seven
days in the helper repository. Its `renovate.json` sets that wait, except for FFmpeg point
releases, which it opens at once; for those the person who handles the pull request keeps the
wait unless the release is a security fix. The reasons are in
[ADR 0321](../adr/0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md)
and, for FFmpeg point releases,
[ADR 0330](../adr/0330-an-ffmpeg-point-release-with-a-memory-fix-skips-the-wait-and-renovate-opens-it-at-once.md).

In this repository Renovate applies the wait on its own (`minimumReleaseAge` in `renovate.json`).
When you update something by hand, check the release date yourself.

## Renovate pull requests

Renovate opens one pull request per update, once the release is seven days old
([ADR 0296](../adr/0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)):

- A minor, patch or digest update merges on its own: Renovate merges it once the three CI jobs
  ran and passed.
- A major update, and an update a check can't judge, waits for a person: the Rust toolchain,
  OpenSpec, rustup, cargo-about and the FFmpeg libraries. Each comes with a note in the pull
  request that says what to do by hand. Do that, then run `ci/run`. These updates
  and a new crate can affect the whole build or its checks, so they get the complete check before
  the push.

The two images of the fuzzer come in one pull request on Fridays, because OSS-Fuzz builds them every
day ([ADR 0654](../adr/0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md)).
It merges on its own. If the next run of `.github/workflows/continuous-fuzzing.yml` on `main` then
fails in the build, revert it.

Security fixes arrive in their own pull requests at once. Review them before merging,
including minor and patch releases. Check the [lockfiles](#updates-to-the-lockfiles) for
unrelated updates.

Renovate merges nothing whose checks did not run. When a job is missing from a pull request,
start the workflow on its branch, `gh workflow run ci.yml --ref <branch>`. See
[Local CI and platforms](local-ci.md).

## The npm packages

`npm ci --ignore-scripts` installs exactly what `ci/npm/package-lock.json` names and runs no script of
a package. Renovate's lock file maintenance proposes new versions of the packages OpenSpec needs. To
change something by hand, let npm write the lockfile, with a date seven days back so that the wait
holds for every package:

```sh
cd ci/npm
npm install --package-lock-only --ignore-scripts --before "$(date -u -d '7 days ago' +%FT%TZ)"
npm audit
```

For a security fix younger than seven days, leave out `--before` only for the fixed package:
`npm update --package-lock-only --ignore-scripts <name>`, and check the dates of the others that
moved. `overrides` in `package.json` holds `tar` at a version without the open advisories of the one
that OpenSpec asks for. Remove the entry when `npm audit` reports nothing without it.

A new npm program goes into the same `package.json`, never into `mise.toml`: mise would choose the
versions of its packages while the image is built. The release build has no npm package at all. The
reasons are in
[ADR 0542](../adr/0542-the-npm-packages-of-the-ci-image-are-locked-and-the-release-build-has-none.md).

## The fuzz target

`crates/seizurecheck-decode/fuzz` is a workspace of its own, as cargo-fuzz expects, so it has its own
`Cargo.lock`. It holds the crates of `seizurecheck-decode` at the versions of the root `Cargo.lock`,
and three registry crates the root lockfile lacks. These are `libfuzzer-sys`, pinned in its
`Cargo.toml`, `arbitrary` and `jobserver`. `cargo deny` reads only the root lockfile.

Renovate moves the root lockfile alone. When it raises a crate that `seizurecheck-decode` or
`seizurecheck-core` names, the step `cargo fetch --locked` on the fuzz target fails, and the pull
request needs the fuzz lockfile again: copy the root `Cargo.lock` over it, run `cargo fetch
--manifest-path crates/seizurecheck-decode/fuzz/Cargo.toml`, which adds the three crates back at their
newest versions, and check that each was published at least seven days ago, as for a new crate. A
crate the root lockfile moves only as a dependency of another does not fail the step; the same
refresh brings it along.

When `cargo xtask fetch-ffmpeg` installs a new pin, it also removes the release build of
`ffmpeg-sys-next` for the host triple in this workspace. The next build links the new
libraries. Cargo uses the workspace's own target directory unless `CARGO_TARGET_DIR` names
another. Use the same setting for the fetch and the build. With a relative directory,
build from `crates/seizurecheck-decode/fuzz`, where the clean runs. Use an absolute
path to share a directory across workspaces. A matching pin leaves both builds alone. [ADR 0072](../adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md)
lists the commands to repeat if a clean fails.

## The FFmpeg libraries

`seizurecheck-decode` links a decode-only static build of FFmpeg. The build is a release of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static), with one archive
per platform. `crates/seizurecheck-decode/ffmpeg-pin.toml` names the release and the SHA3-256 digest of
each archive. It lists the archives CI uses, one per platform, and the ones the release archives
link: musl for Linux and the static C runtime for Windows. Two pages link the release too:
`README.md` for FFmpeg's source and `docs/what-it-reads.md` for the list of what the build holds. The
test `the_pages_link_the_ffmpeg_build_of_the_pin` in `xtask/src/dist.rs` compares them with the pin.

```sh
cargo xtask fetch-ffmpeg
```

That command downloads the archive for the machine it runs on, refuses it unless the digest
matches, and unpacks it into the directory `FFMPEG_DIR` names. `.cargo/config.toml` sets the
variable to `target/ffmpeg`, and `ci/Containerfile` sets it to a directory in the build volume.
`ci/check.sh` runs the command before it compiles, so `ci/run` and the hosted jobs need no extra
step. When the directory already holds the pinned archive, the command does nothing and needs no
network. It never removes a directory it did not write. `cargo clean` removes the libraries with
the rest of the build output, and the next `ci/run` downloads them again.

The reasons are in
[ADR 0072](../adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md).

### Moving to another FFmpeg build

Renovate proposes a new release of the build once it is seven days old, in a pull request a
person reviews. The pull request changes only the tag, and the download fails until the digests
follow:

1. Check that the helper's release workflow built the files from the tag, with the GitHub CLI and in
   an empty directory:

   ```sh
   tag=<release> repo=martinfrancois/ffmpeg-decode-static
   gh release download "$tag" --repo "$repo" --pattern checksums.txt \
     --pattern 'ffmpeg-decode-static-*.tar.xz'
   for file in *; do
     gh attestation verify "$file" --repo "$repo" --source-ref "refs/tags/$tag" \
       --signer-workflow "$repo/.github/workflows/build.yml" \
       && echo "verified: $file" || echo "FAILED: $file"
   done
   cksum --check --ignore-missing checksums.txt   # GNU coreutils 9.8 or newer
   ```

   Every file must pass both. Put the output into the pull request. When a file fails, or the
   release has no attestation, don't pin it: find out why first. The releases up to v9.0.3-3 were
   published without attestations. The reasons are in
   [ADR 0543](../adr/0543-moving-the-ffmpeg-pin-verifies-where-the-archives-were-built.md).
2. Copy the `SHA3-256` value of each archive that `ffmpeg-pin.toml` lists from that verified
   `checksums.txt` into the pin. Change the links in `README.md` and `docs/what-it-reads.md` to the
   new release.
3. Run `ci/run`. It downloads the new archive and removes the build output of `ffmpeg-sys-next`,
   which Cargo would otherwise reuse.
4. Read the result of the test `every_fixture_decodes_to_its_pinned_digest`. A digest that changed
   means the new FFmpeg decodes that fixture to other sample values. Find out why before you
   replace the digest in `crates/seizurecheck-decode/tests/fixtures/digests.txt`: a lossless fixture
   must never change, and a change in a lossy one can move a verdict.
5. Read the macOS and Windows jobs of the pull request, which build and test with their
   archives. Say in the pull request what ran.

The crates `ffmpeg-next` and `ffmpeg-sys-next` must fit the FFmpeg version of the build. The
`smoke-test/Cargo.toml` of the helper repository names the crate version the build was tested with.

### musl's notice

The Linux programs link musl statically, so their archives carry musl's `COPYRIGHT` as
`musl-COPYRIGHT`, copied from `release/musl-COPYRIGHT`
([ADR 0344](../adr/0344-the-linux-archives-carry-a-copy-of-musls-notice-from-the-repository.md)).
It is the file of musl 1.2.5, the version that Rust 1.100.1 builds its `*-linux-musl` targets with
(`MUSL=musl-1.2.5` in `src/ci/docker/scripts/musl.sh` of rust-lang/rust at the tag `1.100.1`). A
pull request that raises Rust in `rust-toolchain.toml` checks that script at the new tag. When the
version changed, it replaces `release/musl-COPYRIGHT` with the `COPYRIGHT` of the musl it names,
and sets the SHA3-256 of the new file in
`every_archive_holds_the_notices_and_each_musl_archive_musls_notice` of `xtask/src/dist.rs`.

### Releases of the build stay published

A seizurecheck release links the FFmpeg build of its pin, and its archives and release notes link
that build's release page as the place of FFmpeg's source and patches, which the LGPL asks
seizurecheck to offer. So a release of ffmpeg-decode-static that a seizurecheck release has linked
is never deleted, and its files are never replaced or removed. A fix goes into a new release.

### Security fixes in FFmpeg point releases

FFmpeg backports fixes for memory errors to its release branches and ships them in point
releases. In 9.0.3 such fixes came without a CVE, without an entry on
[FFmpeg's security page](https://ffmpeg.org/security.html) and without an advisory that Renovate
reads. Among them were out of bounds writes in the MP4 reader and in the VVC and VP9 decoders
([issue 398, the move to FFmpeg 9.0.3](https://github.com/martinfrancois/seizurecheck/issues/398)).

The helper repository's `renovate.json` opens the pull request for a point release of the pinned
FFmpeg line on Renovate's first run after the tag, without the seven-day wait. Whoever handles the
helper's Renovate pull requests, the maintainer or an agent working for him, checks the release the
way the helper's `AGENTS.md` says, section "Security fixes in FFmpeg point releases": list the
commits between the two tags whose message points at a memory error, read each, and decide whether
it fixes a memory error in a part the build enables. The filter only shortens the list, so a fix
whose message names no memory error can slip through.

- A memory fix in a part the build enables makes the release a security fix. The helper builds
  it and releases it once its patches, checksum and CI pass. The same person then opens the pull
  request here that pins that release, without waiting for Renovate, and follows the steps of
  [Moving to another FFmpeg build](#moving-to-another-ffmpeg-build) with the three tests of
  [New releases wait seven days](#new-releases-wait-seven-days). While the FFmpeg version is
  younger than seven days and no advisory covers it, the pull request names the fixing commits
  where the advisory would go.
- A release that fixes what a published advisory describes is a security fix as any other.
- Without either, the release waits seven days like any other. The helper's
  Renovate does not hold it back, so the person handling the pull request does not merge it
  before then.

Renovate has not run on the helper repository yet: it has no Dependency Dashboard. Until the
maintainer turns it on there, nothing opens these pull requests. In the meantime the maintainer, or
an agent working on the FFmpeg build for him, looks for new tags of the pinned FFmpeg line whenever
he works on the build, and checks a new one as above.

The reasons are in [ADR 0330](../adr/0330-an-ffmpeg-point-release-with-a-memory-fix-skips-the-wait-and-renovate-opens-it-at-once.md).

### Patches to FFmpeg

The helper repository applies patches of its own to FFmpeg, listed in
`patches/ffmpeg-<version>/series` there. Every patch has an open seizurecheck issue that tracks its
upstream state, titled "Offer the FFmpeg patch for ... upstream". Create the issue in the same step
as the patch, and link in it what FFmpeg's tracker, mailing list and pull requests hold about the
case. Sending a patch to FFmpeg is the maintainer's step.

When an FFmpeg release carries the fix, the helper repository drops the patch, seizurecheck pins the
build of that release, and the pull request that pins it closes the issue.

## Updates to the lockfiles

Cargo applies the seven-day wait to registry dependencies in both workspaces. Renovate opens
a separate pull request for lockfile maintenance. Review both lockfiles before merging it.
Check that the versions they share agree and that the update keeps any recent security fix.
A full update [can drop a fix younger than seven days](https://github.com/rust-lang/cargo/issues/17642).
If that happens, rerun maintenance once the fix has aged.

Maintenance brings in a second version of `windows-sys` and `windows-link`, which `deny.toml`
refuses. anstyle-query and anstyle-wincon accept both versions, and other crates only the older
one. Hold them at the older version on the maintenance branch:

```sh
cargo update -p windows-sys@0.101.0 --precise 0.61.2
```

Put the newer version in place of 0.101.0 once there is one. Remove this note when a plain
`cargo update` leaves one version of `windows-sys` and one of `windows-link`.

After maintenance, write `release/THIRD-PARTY.txt` again as
[Releasing](../releasing.md#third-party-licences) says.

For a crate security alert, Renovate asks Cargo to lift the wait for that command. If the
Renovate administrator disables this exception, run
`CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update -p NAME --precise VERSION` for
the affected crate. Update its exact requirement first if the manifest pins it. In either
case, check the publication date of every other crate that moved. Keep unrelated updates
out of the security fix. [ADR 0458](../adr/0458-cargo-enforces-the-seven-day-wait.md)
records how to verify the exception.

## After an OpenSpec update

The project's schema in `openspec/schemas/seizurecheck/` was forked from the built-in
`spec-driven` schema and does not follow it on its own. Fork the new built-in schema under a
temporary name, compare, and carry over what changed. The Renovate pull request repeats these
steps.

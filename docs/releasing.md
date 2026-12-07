# Releasing

How a release of seizurecheck is made, how to rebuild its archives on another machine, and what is
not verified yet. The decisions behind it are
[ADR 0135](adr/0135-release-archives-are-built-by-an-xtask-not-by-dist.md) to
[ADR 0139](adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md),
with per-video results in [ADR 0238](adr/0238-release-results-name-each-video.md).

No release exists yet, and none is published before the go-public bar is met
([ADR 0256](adr/0256-evidence-backed-reference-acceptance.md)). The release workflow has not run on GitHub: everything
below was run locally on Linux x86-64, and
[issue 43](https://github.com/martinfrancois/seizurecheck/issues/43) lists what its first run must
confirm.

## Evidence required before the first release

[ADR 0256](adr/0256-evidence-backed-reference-acceptance.md) defines four mandatory gates.
Keep the evidence against the exact candidate revision:

| Gate | Required evidence | Current limit |
| --- | --- | --- |
| Reference expectations | Original expectations, actual outcomes and a reviewed resolution for every overall or kind disagreement, with reproducible source evidence and regression protection | [Trace dispositions](reference-set/trace-disagreements.md) accept nine source-conflict videos, six Trace timing videos, two Trace kind-only videos, six broadcast timing videos and two broadcast kind-only videos. Every disagreement has a decision record; the owner has not yet reviewed ADR 0287, which the implementing agent decided under the owner's delegation |
| Own numeric thresholds | Passing generated tests just inside and outside each claimed limit, including patterns, HDR, NHK/JBA and rates other than 30 | The [threshold matrix](reference-set/README.md#synthetic-threshold-tests) records coverage; verify it on the candidate |
| Documented broadcasts | Expected verdicts on identified real recordings, their independent findings and the evidence linking the recordings to the broadcasts | The owner checked privately held recordings of two documented broadcasts, and both got the expected Ofcom fail of [bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668) and [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf). Their digests and the evidence linking them to the broadcasts stay with the recordings, outside the repository ([ADR 0286](adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)). Neither recording is shown to be an exact broadcast master, and whole-file failures do not verify the regulator's exact timing. These checks ran on Linux only. They do not mark the gate complete and supply no cross-platform evidence. Repeat the check on the candidate |
| Identical platforms | Green Linux, macOS and Windows runs on the candidate, with identical whole-reference-set verdicts and matching fingerprints and report digests: `gh workflow run ci.yml --ref <candidate> -f footage=all` | Local Linux evidence does not replace missing current macOS and Windows runs; see [platform status](agents/local-ci.md#real-footage-on-every-platform) |

Every Trace disagreement has a decision record. The last eight are in
[ADR 0287](adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md), which the
implementing agent decided under the owner's delegation. Its twelve red comparisons rest on
thinner evidence than its twelve luminance comparisons, and on the owner's priority. The
reference gate is met when the owner has reviewed that record and the ledger tests pass on the
candidate. A passing exception-ledger test only establishes that every observed disagreement is
accounted for. It does not resolve an uncertain interpretation.
Keep literal agreement totals separate from accepted source-conflict resolutions. The release's
`reference-results.json` preserves original expectations and actual outcomes; its presence alone
proves none of the four gates. A run with no verdict or incomplete coverage cannot be recorded
as a complete pass. Review all four gates before the owner changes repository visibility.

## What a release is

A tag `v<version>` on `main` and a GitHub release with these files:

| File | What it is |
| --- | --- |
| `seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz` | Linux x86-64, any distribution |
| `seizurecheck-<version>-aarch64-unknown-linux-musl.tar.gz` | Linux ARM64, any distribution |
| `seizurecheck-<version>-aarch64-apple-darwin.tar.gz` | macOS 11.0 or newer, Apple silicon |
| `seizurecheck-<version>-x86_64-apple-darwin.tar.gz` | macOS 11.0 or newer, Intel |
| `seizurecheck-<version>-x86_64-pc-windows-msvc.tar.gz` | Windows x86-64, static C runtime |
| `checksums.txt` | a SHA-256 and a SHA3-256 line for each of the files above and the next |
| `reference-results.json` | per-video reference-set results and expectations, with the analysis versions, Trace digests and changes since the release before |
| `provenance.sigstore.json` | the build provenance attestation of the archives and both files |

Each archive holds the program, `README.txt` (from `release/README.txt`), `LICENSE`, `NOTICE`,
`THIRD-PARTY.txt` (from `release/THIRD-PARTY.txt`), on Linux `musl-COPYRIGHT` (from
`release/musl-COPYRIGHT`, since the static program holds musl's C library), and
`ffmpeg/BUILD-INFO`, `ffmpeg/licenses/` and `ffmpeg/patches/` from the FFmpeg build it links: the
FFmpeg version, configure flags, source URLs and checksums, the licence texts of FFmpeg, dav1d and
zlib, `FFmpeg-NOTICES.txt` with the notices of the FFmpeg files under other licences and the
Independent JPEG Group credit, `dav1d-NOTICES.txt` with the copyright lines and ISC notices of
dav1d's files, and the changes made to FFmpeg's source. `cargo xtask dist` stops when the FFmpeg
build lacks one of the two notices files. It fills in `README.txt` with the tag and with the
release page of the FFmpeg build, which holds the source archives of FFmpeg, dav1d and zlib and
the patch archive; `sources` in `crates/seizurecheck-decode/ffmpeg-pin.toml` names that page.

The release notes end with a paragraph that `cargo xtask release-notes` writes from the same pin:
FFmpeg's licence, a link to that page, and where to find how to build seizurecheck with a
changed FFmpeg. FFmpeg asks for such a line on every download page of a program that uses it.

The tool version is the version in `[workspace.package]` of `Cargo.toml`, shared by every crate.
The JSON report's `schema_version` and the analysis version of each rule set are separate
numbers, which a release never changes.

## Cut a release

1. Make sure the release pull request is open. release-please keeps it up to date on every push
   to `main` once the repository is public. While it is private, start it by hand:
   `gh workflow run release-please.yml --ref main`. The pull request raises the version from the
   Conventional Commits since the last release and writes `CHANGELOG.md`. The first release is
   0.1.0.
2. Run CI on it. GitHub starts no workflow for a pull request that a workflow opened, so start it
   yourself on the pull request's branch:

   ```sh
   gh workflow run ci.yml --ref release-please--branches--main--components--seizurecheck
   ```

   A manual run also starts the macOS and Windows jobs. Or check out the branch and run `ci/run`.
3. Check the real broadcasts the owner holds, as [the reference set](reference-set/README.md)
   says: `SEIZURECHECK_BROADCASTS=/path/to/directory ci/run`.
4. Check the real footage, every file whole, as
   [real footage](reference-set/real-footage.md#running-it) says:
   `SEIZURECHECK_FOOTAGE=/path/to/footage ci/run cargo xtask real-footage`.
5. Optionally do a dry run of the release build on the branch, see below.
6. Merge the release pull request with a rebase merge, but only once the repository is public:
   on a private one the attestation step fails and the version is lost, see below. The push to
   `main` runs release-please, which creates a draft release with its tag and calls
   `.github/workflows/release.yml`. That workflow builds and checks the five archives, writes the
   reference-set results and the checksums, attests the provenance, uploads everything and
   publishes the draft as the latest release.

Nothing needs a secret. The workflow's own token does every step. Build provenance attestations
need a public repository (or GitHub Enterprise Cloud), so the publishing job fails while the
repository is private.

### When the release build fails

The draft release stays a draft and nobody sees it. Find the cause in the run's log:

- A cause outside the repository, such as a runner that did not start: rerun the failed jobs
  of the run.
- A cause in the repository: fix it with a pull request, and delete the draft release and its
  tag (`gh release delete v<version> --cleanup-tag`). That version is never published:
  `.release-please-manifest.json` already names it, so release-please's next pull request
  proposes the version after it, with the fix. Without the tag, release-please cannot find
  where the last release was, so that pull request's changelog lists every commit since the
  first one, and `CHANGELOG.md` keeps the section of the skipped version. So in the fix's pull
  request, also remove that section and, if a release was published before, set
  `"last-release-sha"` at the top of `release-please-config.json` to its commit. Remove the
  option again once the next release is out.

## Dry run

```sh
gh workflow run release.yml --ref <branch>
```

It builds and checks every archive, writes `reference-results.json` and `checksums.txt`, and
keeps them as the artifact `release` of the run, for 7 days. It publishes nothing and attests
nothing.

## Build an archive yourself

The command is the one the workflow runs. On Linux, it runs in the CI container, so it needs
only `podman` or `docker`:

```sh
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) ci/run cargo xtask dist --target x86_64-unknown-linux-musl
ci/run cargo xtask smoke-test --archive dist/seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz
```

On ARM64 Linux, use `aarch64-unknown-linux-musl`. On macOS and Windows, install Rust with
rustup and run `cargo xtask dist --target <target>` directly, with the target of the machine:
`aarch64-apple-darwin`, `x86_64-apple-darwin` or `x86_64-pc-windows-msvc`. Each archive is built
on a machine of its own platform: `cargo xtask dist` does not cross-compile.

The HTML report of an archive links the decision records at the tag `v<version>`
([ADR 0161](adr/0161-a-release-links-the-decision-records-at-its-tag.md)). An archive built from
another commit links that tag all the same: the tag lacks the records written after it, and before
the first release the tag does not exist.

`cargo xtask dist`:

1. downloads the FFmpeg archive that `crates/seizurecheck-decode/ffmpeg-pin.toml` pins for the target
   and checks its SHA3-256 digest;
2. stops unless the build's `BUILD-INFO` states "LGPL version 2.1 or later" and its FFmpeg
   configure command has none of `--enable-gpl`, `--enable-nonfree` and `--enable-version3`;
3. builds `seizurecheck-cli` with `--locked --release`;
4. writes `dist/seizurecheck-<version>-<target>.tar.gz`, with the tag and the FFmpeg release page
   filled in `README.txt`, and prints its SHA3-256 digest.

`cargo xtask smoke-test --archive <archive>` unpacks the archive, runs its program on a video it
generates and compares the JSON report with the digest pinned in `xtask/src/smoke.rs`.
`ci/check.sh` runs the same check on the program of every `ci/run`. When it fails after a change
that alters a result or the report on purpose, replace `REPORT_DIGEST` with the digest it
prints, in the same change.

The other two release files:

```sh
ci/run cargo xtask reference-results [--previous old/reference-results.json] dist/reference-results.json
ci/run cargo xtask checksums dist
```

### Reference-set results

The file is in format version 1, given in `format_version`. It holds the tool version, and the
rule-set metadata and Trace digests under `rule_sets`. The per-video objects have these sources:

| Field | What it records |
| --- | --- |
| `trace` | Seizurecheck's verdict and, for a fail, the broken limits for each rule set on each Trace video, keyed by `set/test`. Includes the NHK/JBA results on the scene-change set. |
| `real_footage` | The observations in [real-footage-results.toml](reference-set/real-footage-results.toml), keyed by the whole-file or time-range name. Each verdict keeps the analysis version at which it was recorded. |
| `pattern_tests` | The expected verdict of the pattern check for each rule set in the synthetic pattern test's definition. |
| `documented_rebuilds` | The expected verdict for each rule set on each synthetic rebuild, with the kind of flash expected for a fail. |

`--previous` takes the file of the release before, in the same format; a file with another
`format_version`, or none, is refused. `changes` lists changes to the rule sets' analysis versions and Trace digests, and
`video_verdict_changes` lists flips between pass and fail for the same Trace or real-footage video
key and rule set. Each entry includes the earlier and current outcomes. Trace entries show the
broken limits. Real-footage recordings give the verdict and analysis version. See the release
changelog for the code changes behind them.

When an intended change moves a Trace verdict or its broken limits, update the digest pins as
the existing test directs. Then record the outcomes in the same change:

```sh
ci/run cargo test --locked -p seizurecheck-core --test flash record_the_verdicts_on_the_trace_media -- --ignored
```

The recorder checks the digests before writing `crates/seizurecheck-core/tests/flash/trace-reference-results.tsv`.
The normal flash tests check the recorded outcomes against the analysis.

## Compare an archive with a published one

For the Linux x86-64 archive, a rebuild of the same commit gives the same bytes: two builds of
one commit in two checkouts, each with its own build volume, gave the same SHA3-256. The
archive's entries are sorted, carry the commit time as their time, owner 0 and a fixed mode,
and the program's paths of the checkout and of Cargo's downloads are replaced by `/seizurecheck`
and `/cargo`.

To compare with a release, check out its tag and build as above, then compare:

```sh
git checkout v<version>
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) ci/run cargo xtask dist --target x86_64-unknown-linux-musl
cksum -a sha3 -l 256 dist/seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz   # GNU coreutils 9.8 or newer
grep x86_64-unknown-linux-musl checksums.txt
```

The CI image installs Debian packages from the pinned base image's sources at build time
([ADR 0003](adr/0003-run-ci-checks-in-a-pinned-container-image.md)), so an image built months
later can link with a newer patch release of clang, which may change the program's bytes. If the
digests differ, compare the files inside the two archives first: the texts must be equal, and
only `seizurecheck` may differ. macOS and Windows archives have not been compared yet.

For Windows, `cargo xtask dist` passes `-C link-arg=/Brepro` together with the existing
`-C target-feature=+crt-static`. It retains caller `CARGO_ENCODED_RUSTFLAGS`, or whitespace-separated
`RUSTFLAGS` when the encoded variable is absent, before appending the release flags.
[ADR 0254](adr/0254-windows-release-linking-requests-reproducible-output.md) records the sources
and the scope of this setting. Local command-construction tests check the arguments, caller-flag
preservation and unchanged non-Windows targets. They do not run MSVC or prove equal Windows
binaries. Two clean Windows builds of the same commit, using the same toolchain and pinned
FFmpeg build, still need executable and archive hash comparisons and the archive smoke test.
Those checks remain open in [issue 43](https://github.com/martinfrancois/seizurecheck/issues/43).


## Build with a changed FFmpeg

The program links FFmpeg statically. The LGPL lets anyone who has the program run it with a changed
FFmpeg, so these are the steps to build seizurecheck again against other FFmpeg libraries. The
`README.txt` of each archive links this section at the archive's tag.

Below, `<target>` is the Rust target of the release program, and `<build>` the name of the FFmpeg
build it links. They are the same, except on Windows:

| Release program | `<target>` | `<build>` |
| --- | --- | --- |
| Linux | `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | the same |
| macOS | `aarch64-apple-darwin`, `x86_64-apple-darwin` | the same |
| Windows | `x86_64-pc-windows-msvc` | `x86_64-pc-windows-msvc-crt-static` |

1. Get the FFmpeg build that the release links. The `README.txt` of the archive names its release
   page of [ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static), with
   the source archives of FFmpeg, dav1d and zlib, and the archive of the patches it applies to
   FFmpeg. The archive's `ffmpeg/BUILD-INFO` names the revision of the build scripts and every
   configure command, and `ffmpeg/patches/` holds the patches.
2. Change FFmpeg and build it with the scripts of ffmpeg-decode-static at that revision. Add the
   change as one more patch in `patches/ffmpeg-<version>/`: the patch file, its SHA-256 and name
   in `series`, and the SHA-256 of each file it changes, before and after, in `files`. Set
   `FFMPEG_PATCH_SHA256` in `versions.env` to the SHA-256 of the output of
   `scripts/make-patch-archive.py patches/ffmpeg-<version>`, then follow its "Build it yourself"
   steps for `<build>`. They apply the patches with `scripts/apply-patches.sh`, as `BUILD-INFO`
   says, configure dav1d, zlib and FFmpeg with the commands that `BUILD-INFO` lists, build them,
   and put the objects of dav1d and zlib into `libavcodec.a`. The program links `libavcodec.a`,
   `libavformat.a` and `libavutil.a`, with their headers, from `lib/` and `include/` of one
   directory, so an FFmpeg built another way needs the same layout.
3. Unpack the build into a directory and build seizurecheck at the release's tag against it.
   `FFMPEG_DIR` takes the place of the pinned build, and `SEIZURECHECK_RECORDS_AT` makes the HTML
   report link the decision records at the tag. `CARGO_ENCODED_RUSTFLAGS` holds the flags that
   `cargo xtask dist` adds, separated by the byte 0x1F so that a path with a space stays one
   flag: the two path remappings keep the paths of the checkout and of Cargo's downloads out of
   the program, and on Windows `+crt-static` gives the program the static C runtime that the
   FFmpeg build uses, and `/Brepro` keeps the build time out. Cargo does not see a change to the
   libraries in a directory it built against before, so remove the build output of the FFmpeg
   bindings first. In a POSIX shell, on Windows in the MSYS2 or Git bash:

   ```sh
   git checkout v<version>
   mkdir -p target/changed-ffmpeg
   tar -xJf ffmpeg-decode-static-<build>.tar.xz -C target/changed-ffmpeg
   export FFMPEG_DIR=$PWD/target/changed-ffmpeg SEIZURECHECK_RECORDS_AT=v<version>
   sep=$(printf '\037')
   case <target> in
     *-windows-*)
       # rustc sees Windows paths, so the remappings name them.
       flags="--remap-path-prefix=$(cygpath -w "$PWD")=/seizurecheck"
       flags="$flags$sep--remap-path-prefix=$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")=/cargo"
       flags="$flags$sep-Ctarget-feature=+crt-static$sep-Clink-arg=/Brepro"
       ;;
     *)
       flags="--remap-path-prefix=$PWD=/seizurecheck"
       flags="$flags$sep--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
       ;;
   esac
   export CARGO_ENCODED_RUSTFLAGS="$flags"
   cargo clean --release --package ffmpeg-sys-next --target <target>
   cargo build --locked --release -p seizurecheck-cli --target <target>
   target/<target>/release/seizurecheck --help
   ```

   On Linux, the CI image has every tool the build needs, for the musl target of the machine's own
   architecture. `ci/run` mounts the checkout at `/work` and keeps the build output and Cargo's
   downloads in its build volume:

   ```sh
   flags="--remap-path-prefix=/work=/seizurecheck$(printf '\037')--remap-path-prefix=/var/cache/seizurecheck/cargo=/cargo"
   ci/run cargo clean --release --package ffmpeg-sys-next --target <target>
   ci/run env FFMPEG_DIR=/work/target/changed-ffmpeg SEIZURECHECK_RECORDS_AT=v<version> \
     CARGO_ENCODED_RUSTFLAGS="$flags" cargo build --locked --release -p seizurecheck-cli --target <target>
   ci/run /var/cache/seizurecheck/target/<target>/release/seizurecheck --help
   ```

4. The end of `seizurecheck --help` names the FFmpeg version the program links. To check that the
   changed FFmpeg decodes the test videos as the pinned one does, run the decode test against it,
   in the same shell, so with the same `FFMPEG_DIR` and `CARGO_ENCODED_RUSTFLAGS`:

   ```sh
   cargo clean --package ffmpeg-sys-next --target <target>
   cargo test --locked -p seizurecheck-decode --target <target> --test decode every_fixture_decodes_to_its_pinned_digest
   ```

   Through `ci/run`, which sets the pinned build's `FFMPEG_DIR` unless the command sets another,
   in the shell that holds `flags` from step 3:

   ```sh
   ci/run cargo clean --package ffmpeg-sys-next --target <target>
   ci/run env FFMPEG_DIR=/work/target/changed-ffmpeg CARGO_ENCODED_RUSTFLAGS="$flags" \
     cargo test --locked -p seizurecheck-decode \
     --target <target> --test decode every_fixture_decodes_to_its_pinned_digest
   ```

## Third-party licences

`release/THIRD-PARTY.txt` lists the licence of every crate in the program. `cargo-about`, pinned
in `mise.toml`, writes it from `release/about.toml` and the template `release/about.hbs`.
`ci/check.sh` writes it again and fails when the result differs. After a dependency change,
write it again and commit it:

```sh
ci/run bash -c 'cargo fetch --locked && cargo about generate --frozen \
  --manifest-path crates/seizurecheck-cli/Cargo.toml -c release/about.toml release/about.hbs \
  -o release/THIRD-PARTY.txt'
```

A licence that `deny.toml` admits must also be in `accepted` of `release/about.toml`.

## Adding a crate to the workspace

release-please raises the workspace version and every requirement between the workspace's
crates. A new crate that requires another one, such as
`seizurecheck-core = { version = "=0.1.0", path = "../seizurecheck-core" }`, needs
`# x-release-please-version` at the end of that line and its manifest in `extra-files` of
`release-please-config.json`. The test `release_please_raises_every_version_of_the_workspace`
fails until both are there.

## Not done yet

- [Issue 43](https://github.com/martinfrancois/seizurecheck/issues/43): what the first hosted run
  must confirm, on every platform and for publishing.
- [Issue 310](https://github.com/martinfrancois/seizurecheck/issues/310): a Homebrew tap, after the
  first release. The macOS and Windows programs stay unsigned
  ([ADR 0294](adr/0294-the-macos-and-windows-programs-ship-unsigned.md)), and
  `release/README.txt` says how to remove the quarantine mark and unblock the Windows program.

# Releasing

How a release of seizurecheck is made, how to rebuild its archives on another machine, and what is
not verified yet. The decisions behind it are
[ADR 0135](adr/0135-release-archives-are-built-by-an-xtask-not-by-dist.md) to
[ADR 0139](adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md),
with per-video results in [ADR 0238](adr/0238-release-results-name-each-video.md).

The [v0.1.0 publication run](https://github.com/martinfrancois/seizurecheck/actions/runs/48402421344)
built and smoke-tested all five archives and published [the first release](https://github.com/martinfrancois/seizurecheck/releases/tag/v0.1.0)
on 2026-12-09. The [first-release checklist](first-release-checklist.md#the-evidence) names the
candidate and records the outcome of each gate. All twelve SHA-256 and SHA3-256 lines matched the
downloads. `gh attestation verify` verified the five archives, reference results and checksums.
[Verification of the published files](https://github.com/martinfrancois/seizurecheck/issues/43#issuecomment-7571878379)

## Evidence required before the first release

[ADR 0256](adr/0256-evidence-backed-reference-acceptance.md) defines four mandatory gates. The
[first-release checklist](first-release-checklist.md) is the only list of them. It takes each
gate to its evidence on a named commit, to the work that is still open, or to a change of the
requirement that is not in force yet, and it keeps required work apart from accepted limits.

The release's `reference-results.json` holds the outcomes on the Trace videos and the real
footage, and the expectations of the pattern tests and the rebuilds. The checklist records
which checks ran and which files they covered. The maintainer made the repository public after
reading gates 1 to 3 and the emulated platform evidence. The comparison on native Linux, macOS
and Windows followed, before merging the release pull request
([ADR 0297](adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).

## What a release is

A tag `v<version>` on `main` and a GitHub release with these files:

| File | What it is |
| --- | --- |
| `seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz` | Linux x86-64, any distribution |
| `seizurecheck-<version>-aarch64-unknown-linux-musl.tar.gz` | Linux ARM64, any distribution |
| `seizurecheck-<version>-aarch64-apple-darwin.tar.gz` | macOS 11.0 or newer, Apple silicon |
| `seizurecheck-<version>-x86_64-apple-darwin.tar.gz` | macOS 11.0 or newer, Intel |
| `seizurecheck-<version>-x86_64-pc-windows-msvc.tar.gz` | Windows x86-64, static C runtime |
| `seizurecheck-<version>-x86_64-pc-windows-msvc.zip` | Same Windows executable, licence files and directory layout, packaged for Windows Package Manager |
| `install.sh` | the install script for Linux and macOS, with this version filled in |
| `install.ps1` | the install script for Windows, with this version filled in |
| `checksums.txt` | a SHA-256 and a SHA3-256 line for each of the files above and the next two |
| `reference-results.json` | per-video reference-set results and expectations, with the analysis versions, Trace digests and changes since the release before |
| `report.schema.json` | the schema of the JSON report that this version writes, a copy of `crates/seizurecheck-report/schema/report.schema.json` ([ADR 0662](adr/0662-each-release-has-the-schema-of-its-json-report.md)) |
| `provenance.sigstore.json` | the build provenance attestation of all files above |

Each archive holds the program, `README.txt` (from `release/README.txt`), `LICENSE`, `NOTICE` (with
the licence text of the Trace Center's clips in the self-test), `THIRD-PARTY.txt` (from
`release/THIRD-PARTY.txt`), on Linux `musl-COPYRIGHT` (from `release/musl-COPYRIGHT`, since the
static program holds musl's C library), and `ffmpeg/BUILD-INFO`, `ffmpeg/licenses/` and
`ffmpeg/patches/` from the FFmpeg build it links: the FFmpeg version, configure flags, source URLs
and checksums, the licence texts of FFmpeg, dav1d and zlib, `FFmpeg-NOTICES.txt` with the notices of
the FFmpeg files under other licences and the Independent JPEG Group credit, `dav1d-NOTICES.txt`
with the copyright lines and ISC notices of dav1d's files, and the changes made to FFmpeg's source.
`cargo xtask dist` stops when the FFmpeg build lacks one of the two notices files. It fills in
`README.txt` with the tag and with the release page of the FFmpeg build, which holds the source
archives of FFmpeg, dav1d and zlib and the patch archive; `sources` in
`crates/seizurecheck-decode/ffmpeg-pin.toml` names that page.

`install.sh` and `install.ps1` are `release/install.sh` and `release/install.ps1` with the
version, the repository and the release's download address filled in by
`cargo xtask installers`. `releases/latest/download/install.sh` and `install.ps1` are the
scripts of the newest release. Each picks the archive of the machine, refuses it unless its
SHA-256 equals its line in `checksums.txt`, checks the attestation when the GitHub CLI is
installed, unpacks it into the user's folders and puts the program on `PATH`
([ADR 0378](adr/0378-each-release-publishes-an-install-script-for-each-system.md)). A change to
the archive names, the top directory in an archive or the format of `checksums.txt` needs the
same change in both scripts; `cargo test -p xtask installers` fails until they match.

The release notes end with a paragraph that `cargo xtask release-notes` writes from the same pin:
FFmpeg's licence, a link to that page, and where to find how to build seizurecheck with a
changed FFmpeg. FFmpeg asks for such a line on every download page of a program that uses it.

The tool version is the version in `[workspace.package]` of `Cargo.toml`, shared by every crate.
The JSON report's `schema_version` and the analysis version of each rule set are separate
numbers, which a release never changes.

## Cut a release

1. Make sure the release pull request is open. release-please keeps it up to date on every push
   to `main`, and `gh workflow run release-please.yml --ref main` starts it by hand. The pull
   request raises the version from the Conventional Commits since the last release and writes
   `CHANGELOG.md`. The first release is 0.1.0.

   Until version 1.0.0 a breaking change raises the minor version, from 1.0.0 on the major version
   ([ADR 0730](adr/0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md)), and release-please lists it
   under "⚠ BREAKING CHANGES" in the changelog section, which also becomes the release notes
   ([ADR 0357](adr/0357-breaking-changes-stay-allowed-until-1-0-0.md)). Read the merged pull
   requests since the last release: every breaking change, as `CONTEXT.md` defines it, must be in
   that list, with what to do instead. How to correct the list depends on how the pull request was
   merged.

   **One commit on `main`, from a squash or a rebase of a single commit.** Add a section to the body
   of the merged pull request, and release-please uses it as that commit's message on its next run:

   ```text
   BEGIN_COMMIT_OVERRIDE
   feat!: rename --foo to --bar

   BREAKING CHANGE: --foo is now --bar; change scripts that pass --foo.
   END_COMMIT_OVERRIDE
   ```

   **Several commits on `main`, from a rebase, such as an integration pull request.** Never add that
   section. GitHub ties every one of these commits to the pull request, so release-please would use the
   section in place of the message of each, and their entries would be lost. Correct the text by hand in
   two places instead: the body of the release pull request, which becomes the release notes, and
   `CHANGELOG.md` on its branch. In the body, keep the header, the footer, the two lines `---` and the
   heading with the version, which has to stay the first line between them. Do this last, and keep a
   copy of your texts, because the next push to `main` lets release-please write both again.

   To put your texts back after such a push, wait until the run of `release-please.yml` for it has
   finished. Start from the two texts that release-please has just written, not from your copy, so that
   the entries of the new commits stay. Put your corrections into both, and read a comparison of old and
   new. Every other line must be unchanged. Then push `CHANGELOG.md` to the branch of the release pull
   request, replace the body, and go on with step 4. The branch must still start at the tip of `main`.
2. Get the whole-file comparison on Linux, macOS and Windows for the code that will be released.
   A milestone gets it on its integration pull request, beside the other checks
   (martinfrancois's request of 2026-12-23).

   First compare the analysis versions in `docs/reference-set/real-footage-results.toml` with those in
   `crates/seizurecheck-core/src/rule_set/`. When a change raised one since the last recording, the run
   fails on every file after about two hours. [Record the results
   again](reference-set/real-footage.md#when-the-results-change) before you start it:

   ```sh
   gh workflow run ci.yml --ref <branch of the integration pull request> -f footage=all
   ```

   Verify the run's commit. In that run, read the
   [real footage step](agents/local-ci.md#real-footage-on-every-platform) in part 0 on Linux,
   macOS and Windows. Each platform must compare every whole file and range against the pinned
   results with no skips or errors. The step after it checks the shared pattern scan on Linux and
   Windows and must pass too. Keep the run link with the commit.

   Also check a whole film with the program of the Linux archive from that commit, on a quiet
   machine with 24 threads, under all six rule sets and under Ofcom alone, as
   [the performance page](performance.md#reproducing-the-full-dominion-measurements) describes. With
   both reports, all six rule sets must end in less than 16 minutes and Ofcom in less than 15
   ([ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)).
   A hosted runner
   has four processors, so it can't show that fewer of 24 are busy
   ([ADR 0607](adr/0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md)).
3. On a clean checkout of that same commit, check only the private broadcasts locally. Do not
   repeat the public footage comparison
   ([ADR 0510](adr/0510-check-only-private-broadcasts-locally-for-a-release.md)). Reuse a passing
   broadcast log from that commit if it covers every held recording. Otherwise run both commands
   below. The first checks the FFmpeg pin even in a reused checkout and skips the download when the
   libraries match.

   ```sh
   ci/run cargo xtask fetch-ffmpeg &&
   SEIZURECHECK_BROADCASTS=/path/to/directory ci/run cargo test --locked \
     -p seizurecheck-decode --test broadcasts -- \
     --exact every_present_broadcast_gets_its_documented_verdicts --nocapture
   ```

   Verify that the broadcast test passed and printed `checked <id>` for each recording
   the maintainer holds. It can pass with every entry skipped. Investigate any missing recording
   or failed comparison before merging. Keep the recordings and their
   [pins](reference-set/README.md) off GitHub.
4. Get the pull request's own CI run to pass. GitHub creates that run and holds it, because a workflow
   opened the pull request. Until the run has passed, the pull request is blocked, whatever a run by
   hand says. Read the changes, then approve the run of the current head.
   `gh pr list --head release-please--branches--main--components--seizurecheck` gives the number:

   ```sh
   head="$(gh pr view <number> --json headRefOid --jq .headRefOid)"
   gh run list --workflow ci.yml --event pull_request --commit "$head" \
     --json databaseId,status,conclusion
   gh api -X POST repos/martinfrancois/seizurecheck/actions/runs/<databaseId>/approve
   ```

   Only a run with the conclusion `action_required` waits for an approval. It passes in about a minute
   when only the version and the changelog changed and a run passed the commit of `main` below on
   every platform. Otherwise it runs every part, for example after a merge that changed only Markdown
   ([ADR 0471](adr/0471-a-release-that-changes-only-the-version-runs-no-part.md),
   [ADR 0641](adr/0641-the-own-run-of-a-release-pull-request-skips-the-parts-too.md)).

   When there was no integration pull request, or code reached `main` after the commit of steps 2
   and 3, also do both steps on the release pull request's commit. Start its footage run by hand:

   ```sh
   gh workflow run ci.yml --ref release-please--branches--main--components--seizurecheck -f footage=all
   ```

   Wait for both runs, and open the footage run itself to read its result. The pull request doesn't
   show it reliably, so it can look ready while that run is still going or has failed.
5. Do a dry run of the release build on the branch, see below. Before the first release it is
   required, and [issue 43](https://github.com/martinfrancois/seizurecheck/issues/43) lists what
   it must confirm. After that it is optional.
6. Check the head again. If release-please moved it, repeat step 4 on the new commit. If `main` moved
   and the pull request is behind it, run `gh pr update-branch <number> --rebase`. The new run then
   starts without an approval and has to pass. If code reached `main` after the commit of steps 2 and
   3, do both again as step 4 says.
   Once martinfrancois has said to release, run `gh pr merge <number> --auto --rebase`. It merges when
   the required checks have passed. An administrator can bypass the ruleset, so never use `--admin` or
   merge through the API while GitHub shows the pull request as blocked or behind.
   An agent merges it only when he says so in the current task
   ([ADR 0416](adr/0416-an-agent-merges-only-when-martinfrancois-says-so.md)).
   The push to `main` runs release-please, which creates a draft release with its tag and calls
   `.github/workflows/release.yml`. That
   workflow builds and checks the five tar archives and the Windows ZIP, adds the reference-set
   results, the schema of the JSON report and the checksums, attests the provenance, uploads
   everything and publishes the draft as the latest release.

Nothing needs a secret. The workflow's own token does every step. Build provenance attestations
need a public repository (or GitHub Enterprise Cloud). Opening the release pull request needs
the repository setting "Allow GitHub Actions to create and approve pull requests".

### After the release is published

The same run then checks the release from its public addresses, with
`.github/workflows/published-release.yml`. It checks that the addresses in the README lead to this release,
downloads every file that `checksums.txt` lists, compares the checksums and verifies where each file was
built. On Linux and macOS, x86-64 and ARM64, and on Windows it runs the published install script,
compares `seizurecheck --version` with the tag and runs `seizurecheck --self-test`. For a release that is
out already, without the look at the README's addresses:

```sh
gh workflow run published-release.yml -f tag=v<version>
```

| Found | Faults |
| --- | --- |
| Before, and holds the release back | A build, the smoke test or the self-test of an archive, the Windows ZIP, the checksums, the attestation or the upload fails |
| Only after | A README address that gives another release, a file that is missing or damaged after the upload, an attestation that doesn't verify, a published install script that fails |

Rerun the failed jobs once, as a download can fail by itself. If they fail again, read the log. A
fault in the workflow gets a fix there, and then a run by hand. That run leaves out the README's
addresses, so open those yourself. When only those addresses give another release and it is a newer
one, nothing is wrong. When it is an older one, mark this release as the latest and rerun the failed
job:

```sh
gh release edit v<version> --latest
```

For any other fault in the release:

1. Give the "latest" mark back to the version before, so that the install scripts give that one:

   ```sh
   gh release edit v<version before> --latest
   ```

2. Let the Homebrew tap follow. It does so by itself only once a day:

   ```sh
   gh workflow run update.yml -R martinfrancois/homebrew-tap
   ```

3. Send nothing to WinGet, and withdraw a submission that is still open. If WinGet has the version
   already, ask there for its removal.
4. Fix the cause with a new version.

A browser marks a download as coming from the Internet, and no runner shows what macOS and Windows then
do at the first start. [Issue 640](https://github.com/martinfrancois/seizurecheck/issues/640) tracks
that check.

### When the release build fails

When the run's first job, `Update the release pull request`, fails with
`API rate limit exceeded for installation`, the workflows have used up the 5,000 requests to GitHub's REST
API that they share for an hour. It happened for v1.0.0, and
[issue 1231](https://github.com/martinfrancois/seizurecheck/issues/1231) tracks the cause. Check that
neither the tag nor a draft release exists yet:

```sh
git ls-remote origin refs/tags/v<version>
gh release list --limit 3
```

Then wait for the reset and rerun the failed job. `gh api rate_limit` on your machine shows the limit of
your own account, not this one. The log of a `Claim issue` run that failed for the same reason shows the
time of the reset as `x-ratelimit-reset`, in seconds since 1970. `date -d @<seconds>` turns it into a
time (`date -r <seconds>` on macOS).

```sh
gh run rerun <run> --failed
```

When the build itself fails, the draft release stays a draft and nobody sees it. Find the cause in the
run's log:

- A cause outside the repository, such as a runner that did not start: rerun the failed jobs
  of the run.
- A cause in the repository: fix it with a pull request, and delete only the draft
  (`gh release delete v<version> --yes`). The tag stays, because the ruleset for version tags
  refuses to delete it. That version is never published. `.release-please-manifest.json` already
  names it, so release-please's next pull request proposes the version after it and lists the
  commits since the tag. Give the fix a `fix:` commit, whatever it changes: release-please opens no
  pull request when only types such as `ci:`, `build:`, `chore:` or `docs:` follow the tag. In the
  fix's pull request, write under the heading of the skipped version in `CHANGELOG.md` that it was
  never published. Once the next release is out, put
  the changes of the skipped version into its notes too, with
  `gh release edit v<next version> --notes-file <file>`.

When only the publish job's last step failed, the release is out already, and a rerun stops at the
job's first step. The log says what failed:

- A file differs from the one the run built: publish a correction.
- Release immutability was off: turn it on. The setting covers later releases only, so the next
  version is the first one it protects. The step stopped before it compared the files.
- The request to GitHub failed: nothing was checked.

In the last two cases compare the files yourself, in an empty directory. The run keeps the files it
built for 7 days:

```sh
gh run download <run> --repo martinfrancois/seizurecheck --name release --dir built
gh release download v<version> --repo martinfrancois/seizurecheck --dir published
diff -r built published    # only provenance.sigstore.json may be missing from built
```

### Correct a published release

A published release and its tag never change
([ADR 0541](adr/0541-a-published-release-and-its-tag-never-change.md)). Release immutability locks
the files, and a ruleset refuses to change or delete a `v*` tag, for everyone. A correction is a new
version:

1. Fix the mistake with a pull request and release it as [above](#cut-a-release). A `fix:` commit
   is enough for a new version.
2. When people should no longer use the wrong version, say so at the top of its notes, with what
   is wrong and which version corrects it: `gh release edit v<version> --notes-file <file>`. The
   notes, the title and the "latest" mark are all that can still be edited.

Never delete a published release. GitHub never lets its tag name be used for a release again, and
the download links in the install scripts, the Homebrew formula and the WinGet manifest stop
working.

To check a published release, run these in an empty directory. The last two need the release to be
immutable, which v0.2.0 and v0.2.1 are not:

```sh
gh release download v<version> --repo martinfrancois/seizurecheck
cksum --check checksums.txt                                       # GNU coreutils 9.8 or newer
gh release verify v<version> --repo martinfrancois/seizurecheck
for file in *; do
  gh release verify-asset v<version> "$file" --repo martinfrancois/seizurecheck || echo "FAILED: $file"
done
```

## The README at the first release

The [installation instructions](../README.md#get-started) use the published binaries.
For a release that changes an archive name, target or layout, check the download links, the
checksum instructions and the commands for running the extracted program against the new
archives. Run the commands on each platform available and record the timings in the release
verification results. The build-from-source example uses a demo clip from the checkout.

The [v0.1.0 platform comparison](https://github.com/martinfrancois/seizurecheck/pull/631#issuecomment-7565443522)
records the verdicts and report digests behind the README's Status section.

## Dry run

```sh
gh workflow run release.yml --ref <branch>
```

It builds and checks every archive, adds `reference-results.json`, `report.schema.json` and
`checksums.txt`, and keeps them as the artifact `release` of the run, for 7 days. It publishes
nothing and attests nothing.

## Build an archive yourself

The command is the one the workflow runs. On Linux, it runs in the CI container, so it needs
only `podman` or `docker`:

```sh
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) ci/run cargo xtask dist --target x86_64-unknown-linux-musl
ci/run cargo xtask smoke-test --archive dist/seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz
```

The workflow sets `SEIZURECHECK_CONTAINER_TARGET=release`, which builds only the stage of the image
that these commands need, without Node and the tools of the checks.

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
   filled in `README.txt`. For Windows it also writes a `.zip` with the same base name and
   contents. The command prints the SHA3-256 digest of each output.

`cargo xtask smoke-test --archive <archive>` unpacks the archive and checks that `README.txt`
and `--help` link the guide to reading the output at the release tag. It also checks the README's
link to what a pass does not cover. It runs the archive's `seizurecheck --self-test`
([what it shows](reading-the-output.md#the-self-test)). It then runs the program on a video it
generates and compares the JSON report with the digest pinned in `xtask/src/smoke.rs`.
On Windows the release workflow also uses `Expand-Archive` to extract the ZIP and passes its
`seizurecheck.exe` to `cargo xtask smoke-test --program`, then runs its self-test. The ZIP
timestamps use UTC with the two-second resolution of the format
([ADR 0379](adr/0379-the-windows-release-also-ships-a-zip.md)).
`ci/check.sh` runs the same check on the program of every `ci/run`. When it fails after a change
that alters a result or the report on purpose, replace `REPORT_DIGEST` with the digest it
prints, in the same change.

The other release files:

```sh
ci/run cargo xtask installers dist
ci/run cargo xtask reference-results [--previous old/reference-results.json] dist/reference-results.json
cp crates/seizurecheck-report/schema/report.schema.json dist/
ci/run cargo xtask checksums dist
```

### Reference-set results

The file is in format version 1, given in `format_version`. It holds the tool version, and the
rule-set metadata and Trace digests under `rule_sets`. The per-video objects have these sources:

| Field | What it records |
| --- | --- |
| `trace` | seizurecheck's verdict and, for a fail, the broken limits for each rule set on each Trace video, keyed by `set/test`. Includes the NHK/JBA results on the scene-change set. |
| `real_footage` | The observations in [real-footage-results.toml](reference-set/real-footage-results.toml), keyed by the name of the whole file, the time range or the stated screen. Each verdict keeps the analysis version at which it was recorded. |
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
only `seizurecheck` may differ. At tag `v0.1.0`, the Linux x86-64 rebuild matched the
published SHA3-256, `390685474ad1321f08577a7b45e3cf66f4bc46e7c489829954c2ae68ebaf28b7`.

For Windows, `cargo xtask dist` passes `-C link-arg=/Brepro` together with the existing
`-C target-feature=+crt-static`. It retains caller `CARGO_ENCODED_RUSTFLAGS`, or whitespace-separated
`RUSTFLAGS` when the encoded variable is absent, before appending the release flags.
[ADR 0254](adr/0254-windows-release-linking-requests-reproducible-output.md) records the sources
and the scope of this setting. The [two hosted dry runs](https://github.com/martinfrancois/seizurecheck/issues/43#issuecomment-7551783984)
on the first commit of [release pull request 631](https://github.com/martinfrancois/seizurecheck/pull/631), before
its last change, smoke-tested the archives on their native platforms. All five archives and the reference results
matched byte for byte between runs.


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
   the program. On Windows `+crt-static` gives the program the static C runtime that the
   FFmpeg build uses, and `/Brepro` keeps the build time out. For Linux on ARM64 the `--cfg` flag
   makes it compute fingerprints without the SHA-3 instructions of the processor. Cargo does not
   see a change to the libraries in a directory it built against before, so remove the build output
   of the FFmpeg bindings first. In a POSIX shell, on Windows in the MSYS2 or Git bash:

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
   case <target> in
     aarch64-unknown-linux-musl) flags="$flags$sep--cfg$sep"'keccak_backend="soft"' ;;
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
   sep=$(printf '\037')
   flags="--remap-path-prefix=/work=/seizurecheck$sep--remap-path-prefix=/var/cache/seizurecheck/cargo=/cargo"
   case <target> in
     aarch64-unknown-linux-musl) flags="$flags$sep--cfg$sep"'keccak_backend="soft"' ;;
   esac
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

The fuzz target of `crates/seizurecheck-decode/fuzz` is a workspace of its own, with its own
`Cargo.lock` that records the versions of `seizurecheck-core` and `seizurecheck-decode`. So its
`version` line carries the marker too, and `extra-files` raises the crates of both lock files.
The same test finds each `Cargo.lock` under the repository root, outside dot directories and
build output, and fails when `extra-files` does not list it, because `ci/check.sh` runs
`cargo fetch --locked` on the fuzz target. The test reads the configuration and does not run
release-please.

## Homebrew distribution

The [Homebrew tap](https://github.com/martinfrancois/homebrew-tap#install-seizurecheck)
installs the published macOS and Linux binaries. Its updater checks the latest release and opens
a formula update when the version changes. The [v0.2.0 formula update](https://github.com/martinfrancois/homebrew-tap/pull/2)
passed on both supported Mac and Linux architectures. The macOS and Windows archives ship unsigned under
[ADR 0294](adr/0294-the-macos-and-windows-programs-ship-unsigned.md). Each archive's
`README.txt` explains how to remove the quarantine mark or unblock the executable.

## Windows Package Manager distribution

Each version of `martinfrancois.seizurecheck` needs a manifest in
[Microsoft's WinGet repository](https://github.com/microsoft/winget-pkgs). After publishing a
release, check the package's open pull requests before preparing an update. Use the versioned
Windows x86-64 ZIP and its SHA-256 from the release's verified `checksums.txt`. The portable
command alias is `seizurecheck`. The executable sits in a directory named for the new version,
so check the nested path whenever the version changes.

Until the [Dumplings updater](https://github.com/martinfrancois/seizurecheck/issues/635) is in
place, a maintainer submits the update with [Komac](https://github.com/russellbanks/Komac) after
the preceding version appears in the catalog. Validate the manifests on Windows, install the
package, check `seizurecheck --version` and run the demo before submitting. Check that the
installed executable has its README, licences and FFmpeg notices beside it. The manifest release
notes must preserve the LGPL notice and link the exact FFmpeg source release for that build.
Compare the submitted manifests with the files tested on Windows. After Microsoft
publishes the update, check the version with `winget show --exact --id martinfrancois.seizurecheck`.

## Not done yet

- [Issue 640](https://github.com/martinfrancois/seizurecheck/issues/640) tracks the browser
  download and first launch on macOS and Windows.

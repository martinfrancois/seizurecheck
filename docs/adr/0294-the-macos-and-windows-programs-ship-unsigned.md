---
status: accepted
date: 2026-11-29
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The macOS and Windows programs ship unsigned

## Context and Problem Statement

The macOS programs in the release archives are not signed with an Apple Developer ID and not
notarised, and the Windows program has no Authenticode signature
([ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)). macOS
refuses to open such a program after a browser downloads it, until the user removes the quarantine
mark. Windows SmartScreen may block it until the user unblocks it. `release/README.txt` gives the
one command for each: `xattr -d com.apple.quarantine seizurecheck` and `Unblock-File seizurecheck.exe`.
[Issue 44 about signing the macOS programs](https://github.com/martinfrancois/seizurecheck/issues/44)
asked martinfrancois to decide whether to sign and notarise, which needs an account only he can
open. Do the release archives carry signed programs?

## Decision Drivers

* seizurecheck is a command-line program. Its users type commands in a terminal to run it, so one
  more command before the first run asks nothing new of them.
* The release workflows read no repository secret today, so a release cannot leak one.
* A rebuild of a release must stay comparable with the published archive
  ([Releasing](../releasing.md#compare-an-archive-with-a-published-one)).
* A yearly fee or a certificate in martinfrancois's name is worth it only if users run into a
  problem that one command does not solve.

## Considered Options

* Unsigned programs, with the first-run steps in `release/README.txt`
* Sign and notarise the macOS programs with a Developer ID certificate
* Sign the Windows program with an Authenticode certificate

## Decision Outcome

Chosen option: "Unsigned programs, with the first-run steps in `release/README.txt`", because the
users run a command-line program and can run one command. A program fetched with `curl`, `gh` or
a Homebrew formula carries no quarantine mark at all. Widely used command-line tools ship the same
way, too. Ten of the sixteen surveyed below have no signing step in their release process.
martinfrancois decided it on 2026-11-29, "in the likes of jq, ripgrep etc.". He has no Apple
Developer Program membership.

Users who prefer not to run the extra command get a Homebrew tap of martinfrancois's, planned in
[issue 310 about a Homebrew tap](https://github.com/martinfrancois/seizurecheck/issues/310). Homebrew
downloads a formula's archive itself, without a quarantine mark. A tap needs public release
archives, so it follows the first release.

### Consequences

* Good, because the release needs no paid membership, no certificate that expires and no secret
  in the release workflow.
* Good, because the macOS and Windows programs keep the bytes the build gives.
  [Releasing](../releasing.md#compare-an-archive-with-a-published-one) lists the comparison of
  these archives with a rebuild as not done yet. It will need no step that strips a signature.
* Bad, because a user who downloads an archive in a browser must run `xattr` on macOS, and may
  have to run `Unblock-File` on Windows, before the first run.
* Bad, because Windows SmartScreen may keep warning about the program, and `release/README.txt`
  keeps saying what to do.

### Confirmation

`release/README.txt` keeps the `xattr -d com.apple.quarantine` and `Unblock-File` steps.
`.github/workflows/release.yml` has no `codesign`, `notarytool` or `signtool` step, and
`grep -n 'secrets\.' .github/workflows/*.yml` prints nothing.

## Pros and Cons of the Options

### Unsigned programs, with the first-run steps in `release/README.txt`

The archives carry the programs as `cargo xtask dist` builds them. `release/README.txt` says how
to remove the quarantine mark on macOS and how to unblock the program on Windows.

* Good, because it costs nothing and needs no account, certificate or secret.
* Good, because a download with `curl`, `gh release download` or a Homebrew formula carries no
  quarantine mark, so those users never see the macOS refusal.
* Bad, because a browser download needs one command on macOS before the first run.

### Sign and notarise the macOS programs with a Developer ID certificate

The maintainer joins the Apple Developer Program, creates a Developer ID Application certificate and
a notarisation key, and stores both as repository secrets. The release workflow runs
`codesign --timestamp --options runtime` and `xcrun notarytool submit --wait` on the two macOS
programs before it writes their archives.

* Good, because a browser download then opens without the `xattr` step.
* Bad, because the membership costs 99 USD a year in martinfrancois's name, and the certificate
  expires and has to be renewed.
* Bad, because the release workflow would hold secrets for the first time.
* Bad, because signing changes the program's bytes. A comparison with a rebuild would first have
  to strip the signature with `codesign --remove-signature`.

### Sign the Windows program with an Authenticode certificate

The maintainer buys a code-signing certificate or a cloud signing service, and the release workflow
signs `seizurecheck.exe` with `signtool` before it writes the archive.

* Good, because a signed program builds a SmartScreen reputation and the warning can go away.
* Bad, because the certificate or the service is a recurring cost in martinfrancois's name, and the
  release workflow would hold the credentials.
* Bad, because signing changes the bytes of `seizurecheck.exe`, as on macOS.

## More Information

martinfrancois's decision of 2026-11-29 settles
[issue 44 about signing the macOS programs](https://github.com/martinfrancois/seizurecheck/issues/44).
The Windows half follows the same reasons.

Look at this decision again when seizurecheck gains users who are not at home in a terminal, or when a
distribution channel it should be in requires a signed program.

Survey of sixteen widely used command-line tools, made on 2026-11-29 from each tool's release
workflow or build script at the commit linked. Each link points at the step or the file named.

Signing or notarising in the release process, six tools:

* GitHub CLI imports a Developer ID certificate, notarises its macOS archives and a `.pkg`
  installer, and signs on Windows through Azure Code Signing
  ([`deployment.yml` of `cli/cli`](https://github.com/cli/cli/blob/aec38089147ae38264668843fa6126022c56a0e4/.github/workflows/deployment.yml#L108-L309)).
* Deno signs the macOS program with `rcodesign` and the Windows program through Azure
  ([`ci.ts` of `denoland/deno`](https://github.com/denoland/deno/blob/7d6595b7160af4a673723b3f960cfc3ac1600b51/.github/workflows/ci.ts#L795-L875)).
* uv and Ruff sign and notarise on macOS and sign on Windows, each with the same actions of
  `astral-sh/github-actions`
  ([uv](https://github.com/astral-sh/uv/blob/2bb590d95c7df940359a2c094f33751a2e307d52/.github/workflows/sign-release-binaries.yml#L141-L190),
  [Ruff](https://github.com/astral-sh/ruff/blob/4d970500e563be9eac9d6399e3fd52fb8e59d903/.github/workflows/sign-release-binaries.yml#L125-L174)).
  Deno, uv and Ruff are backed by companies.
* fzf, a repository of a personal account, signs and notarises through GoReleaser's `notarize`
  block ([`.goreleaser.yml` of `junegunn/fzf`](https://github.com/junegunn/fzf/blob/ed173e71e44b2a5fa6264ecf232a153dee6994d0/.goreleaser.yml#L51-L84)).
* starship signs and notarises the macOS program, builds a notarised `.pkg` installer beside the
  tarball
  ([`build_and_notarize.sh`](https://github.com/starship/starship/blob/95edb5ee79533a52366c7973f5529dce64edec18/install/macos_packages/build_and_notarize.sh#L73-L106)),
  packs the signed program into the tarball, and signs on Windows through SignPath
  ([`release.yml` of `starship/starship`](https://github.com/starship/starship/blob/95edb5ee79533a52366c7973f5529dce64edec18/.github/workflows/release.yml#L168-L308)).

No step that signs or notarises a program for macOS or Windows, ten tools. Where these sign
anything, it is a checksum file signed with GPG or a build attestation:

* [ripgrep](https://github.com/BurntSushi/ripgrep/blob/3e85c6c148fdce38a99ceeb9d2780dc7b03b4a4f/.github/workflows/release.yml),
  [fd](https://github.com/sharkdp/fd/blob/c74413f5015d0f99006592321321e96521e5168b/.github/workflows/CICD.yml),
  [bat](https://github.com/sharkdp/bat/blob/c47644f027f726615eb239e249178e13bc21c3d2/.github/workflows/CICD.yml),
  [hyperfine](https://github.com/sharkdp/hyperfine/blob/c5161524980522320c7d3425e714cc0965a869a5/.github/workflows/CICD.yml),
  [jq](https://github.com/jqlang/jq/blob/5c001b18d7237cce1fdba63608732163f978dd23/.github/workflows/ci.yml),
  [yt-dlp](https://github.com/yt-dlp/yt-dlp/blob/da452a569fb3d04091468d920f9b9e68512e0373/.github/workflows/build.yml),
  [lazygit](https://github.com/jesseduffield/lazygit/blob/207dae7cf27b9027f6cd21d2043ca0f153dbeaec/.goreleaser.yml),
  [zellij](https://github.com/zellij-org/zellij/blob/29fbeb1cf6c4aa3689989824ed49f5d521bd934a/.github/workflows/release.yml),
  [restic](https://github.com/restic/restic/blob/12073885f74b8faf83c0da9023da495b4bce1267/helpers/build-release-binaries/main.go)
  and [rclone](https://github.com/rclone/rclone/blob/311d5270607240dac5774f0a7dd727ca5c02f943/bin/cross-compile.go).

Each of the sixteen publishes macOS files in its latest release, and each has a formula in
homebrew-core at commit
[0cc7601](https://github.com/Homebrew/homebrew-core/tree/0cc76019331fdf82370fb862e84c64df977041ce/Formula).
None of the sixteen READMEs mentions the quarantine mark, Gatekeeper or SmartScreen.

Homebrew adds the quarantine mark only to casks. Its quarantine module is
[`Cask::Quarantine`](https://github.com/Homebrew/brew/blob/17fbd1a26be5a232c38ce78383adb3dd67c6eb13/Library/Homebrew/cask/quarantine.rb),
and the code that downloads and installs a formula does not mention quarantine: the 19 files of
`Library/Homebrew/download_strategy/`, `download_strategy.rb`, `formula_installer.rb`,
`resource.rb` and `downloadable.rb`.

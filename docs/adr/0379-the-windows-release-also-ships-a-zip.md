---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The Windows release also ships a ZIP

## Context and Problem Statement

[Issue 533](https://github.com/martinfrancois/seizurecheck/issues/533) tracks a Windows Package
Manager submission. Its installer schema accepts a ZIP containing a portable executable and
identifies that executable by its relative path. The Windows x86-64 release ships a gzip-compressed
tar archive. How should the build produce a ZIP with the same executable and licence files?

## Decision Drivers

* Existing tar downloads and the installer scripts depend on the release filenames and layout.
* The ZIP must carry the same notices, licence texts, build record and patches as the tar archive.
* A rebuild with identical inputs must give the same archive bytes.

## Considered Options

* Convert the Windows tar archive to ZIP in `cargo xtask dist`
* Extract and repackage the Windows archive with PowerShell in the release workflow

## Decision Outcome

Chosen option: "Convert the Windows tar archive to ZIP in `cargo xtask dist`", because the tar
already contains the ordered release files and their timestamps. Local builds and the release
runner produce both formats through the same command.

The `zip` crate writes DEFLATE entries with the workspace's `flate2` backend. `time` converts
the commit time to UTC for the ZIP headers. The filename differs from the Windows tar archive only
in the extension. A portable manifest names the executable under the versioned directory using
`NestedInstallerFiles.RelativeFilePath`. The release job extracts it with PowerShell and runs the
same smoke test as the tar archive. The checksum file and build attestation cover the ZIP.

### Consequences

* Good, because the two formats always package the same executable and legal notices.
* Bad, because the Windows job compresses and stores a second copy of its release files.

### Confirmation

Run `cargo test --locked -p xtask windows_zip_preserves` to compare the two archives and check the
ZIP's reproducibility. A release dry run exercises `Expand-Archive` on the Windows runner.

## Pros and Cons of the Options

### Convert the Windows tar archive to ZIP in `cargo xtask dist`

Read each tar member and give its path, contents, mode and UTC time to the ZIP writer.

* Good, because one inventory controls both archives, including directories and patches.
* Bad, because the release tooling gains ZIP and calendar-conversion dependencies.

### Extract and repackage the Windows archive with PowerShell in the release workflow

The Windows runner ships PowerShell and its `Compress-Archive` command.

* Good, because PowerShell needs no new Rust dependencies.
* Bad, because a second packaging path would need to preserve member order and timestamps across
  extraction, and local `cargo xtask dist` would produce a different set of files from the workflow.

## More Information

* [Windows Package Manager installer manifest schema](https://github.com/microsoft/winget-cli/blob/master/schemas/JSON/manifests/v1.12.0/manifest.installer.1.12.0.json)
* [ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)
* [ADR 0378](0378-each-release-publishes-an-install-script-for-each-system.md)

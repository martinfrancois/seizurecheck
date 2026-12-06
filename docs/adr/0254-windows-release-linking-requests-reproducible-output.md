---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# Windows release linking requests reproducible output

## Context and Problem Statement

[Issue 43](https://github.com/martinfrancois/seizurecheck/issues/43) identifies the missing
`/Brepro` linker option in Windows release builds. `cargo xtask dist` already remaps build
paths and fixes archive metadata, but those steps do not control the executable's linker
metadata. How should the release build request deterministic MSVC linking?

## Decision Drivers

* Local builds and the release workflow use the same command.
* Windows keeps its static C runtime and matching FFmpeg archive.
* Caller-supplied environment flags survive the release command's additions.
* Argument checks on Linux do not establish Windows binary reproducibility.

## Considered Options

* Add the linker option to the Windows release target
* Add the linker option only in the Windows workflow

## Decision Outcome

Chosen option: "Add the linker option to the Windows release target", because both local
and hosted release builds use that target's flags.

Pass `-C link-arg=/Brepro` alongside `-C target-feature=+crt-static`. Microsoft BuildXL
uses `/Brepro` for its `linkDeterminism` setting, and Rust documents `-C link-arg` as
appending one linker argument. Keep the existing encoded transport for arguments with spaces.
Preserve `CARGO_ENCODED_RUSTFLAGS` when set, otherwise split `RUSTFLAGS` on whitespace as Cargo
does. Append release flags after caller flags. Cargo configuration-file flag resolution remains
unchanged: the release command supplies `CARGO_ENCODED_RUSTFLAGS`, which takes precedence.

### Consequences

* Good, because Windows release builds request deterministic linking in both entry points.
* Good, because the static runtime, path remappings and caller environment flags are retained.
* Neutral, because two Windows builds are still needed to verify equal executable and archive
  bytes. No Windows linker or executable is run by the command-construction tests.

### Confirmation

Run `cargo test --locked -p xtask dist::tests` for the constructed commands and archive tests.
On Windows, build the same commit twice in separate clean build directories with the same
Rust, MSVC and pinned FFmpeg versions. Compare the executable and archive hashes and run the
archive smoke test. Record the results in `docs/releasing.md` and issue 43 before claiming
Windows reproducibility.

## Pros and Cons of the Options

### Add the linker option to the Windows release target

The shared `dist` command passes the option only when building the Windows release target.

* Good, because local builds and hosted builds request the same linker setting.
* Good, because Linux and macOS receive no MSVC linker argument.

### Add the linker option only in the Windows workflow

The workflow would set an extra Rust flag before invoking `cargo xtask dist`.

* Bad, because local release builds would omit the setting.
* Bad, because the original `dist` implementation replaced inherited Rust flags.

## More Information

* [Microsoft BuildXL linker arguments](https://github.com/microsoft/BuildXL/blob/main/Public/Sdk/Experimental/Msvc/Native/Tools/Link/Link.dsc)
  associate `/Brepro` with deterministic linking.
* [Rust code-generation options](https://doc.rust-lang.org/rustc/codegen-options/#link-arg)
  describe forwarding one linker argument.
* [Cargo Rust flag precedence](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags)
  defines encoded flags before whitespace-separated environment flags.

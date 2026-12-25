---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Vendor the Trace Center's test definitions into the repository

## Context and Problem Statement

[ADR 0031](0031-reference-set-storage.md) decided that synthetic threshold tests are generated
when the tests run, and that the repository holds the generator and the definitions. The Trace
Center's test media, [traceRERC/pse-test-media](https://github.com/traceRERC/pse-test-media), are
346 JSON definitions with one list of expected results per set, 107 mask PNGs and 252 pattern CSVs
that the definitions use, under the BSD-3-Clause licence. The repository also holds Trace's Python
generator, READMEs, SVG drawings and 380 patterns and 190 masks that no definition uses: 3.4 MB in
all, against 1.5 MB for the files the definitions need. Its last commit, `ef78542`, is of
2026-09-09. How do seizurecheck's tests get these files?

## Decision Drivers

* Tests must give the same result on every machine and must not depend on the network
  (`docs/agents/testing.md`).
* Every platform must test the same frames ([ADR 0031](0031-reference-set-storage.md)).
* The repository should stay small.
* The BSD-3-Clause licence requires its text and copyright notice with every copy.
* A change in Trace's media must be a deliberate update with a review, never a surprise.

## Considered Options

* A partial copy in the repository, pinned to one commit
* A full copy of Trace's repository
* A Git submodule
* A download by commit and checksum when the tests run

## Decision Outcome

Chosen option: "A partial copy in the repository, pinned to one commit", because it is the only
option that keeps the tests hermetic and the repository small at once, and Trace's media are small
and change rarely: 1.5 MB, and no commit since 2026-09-09 (checked 2026-11-13).

The copy is `crates/seizurecheck-testgen/vendor/pse-test-media/`, with Trace's paths kept so the
relative paths inside the definitions resolve unchanged. It holds `LICENSE`, `video_config.json`,
every definition and list, and the masks and patterns the definitions name: 725 files, byte for
byte the ones at commit `ef78542aad496827f25064f57aaf13d6a741ba75`. The copy follows Trace's changes,
and the README beside it names its commit of today.
`crates/seizurecheck-testgen/vendor/update-pse-test-media.sh` makes the copy from a clone, and
`crates/seizurecheck-testgen/vendor/README.md` says how to update it. `NOTICE` names the copy and its
licence, and the crate's licence is `Apache-2.0 AND BSD-3-Clause`, so `deny.toml` allows
BSD-3-Clause.

### Consequences

* Good, because `cargo test` needs no network, no Python and no clone of anything.
* Good, because an update is a pull request whose diff shows every changed definition.
* Good, because the reader rejects unknown fields, columns and sets, so an update that changes the
  format fails the checks instead of being read wrongly.
* Bad, because a fix Trace publishes reaches seizurecheck only when someone runs the update.
* Neutral, because the copy adds 1.5 MB to the repository once; Trace's media have had no commit
  for two months.

### Confirmation

`the_vendored_tree_holds_exactly_the_files_the_definitions_use` in
`crates/seizurecheck-testgen/tests/trace_format.rs` fails when a mask or pattern is missing or unused.
`crates/seizurecheck-testgen/vendor/README.md` names the commit. Running the update script on the same
commit leaves `git status` clean.

## Pros and Cons of the Options

### A partial copy in the repository, pinned to one commit

The licence, the generator settings, the definitions, the lists and the masks and patterns the
definitions use, copied into the repository by a script, with the commit written down.

* Good, because the tests are hermetic and every platform reads the same bytes.
* Good, because it is 1.5 MB instead of 3.4 MB.
* Bad, because a script has to decide what to copy, and a later format change could make it miss
  a file. The tree test above catches that.

### A full copy of Trace's repository

Every file of Trace's repository at one commit, copied unchanged.

* Good, because the copy needs no selection and matches the upstream tree.
* Bad, because 1.9 MB of it, Python code, drawings and unused patterns, is never read.

### A Git submodule

Trace's repository linked as a submodule at one commit.

* Good, because the link records the commit exactly and adds no files to seizurecheck's history.
* Bad, because every clone and every CI job needs a second fetch from GitHub, and a clone without
  `--recurse-submodules` fails the tests.
* Bad, because the whole upstream repository comes along, including the Python generator.

### A download by commit and checksum when the tests run

The tests fetch an archive of the commit from GitHub and check its checksum before use.

* Good, because the repository stays smallest.
* Bad, because tests then depend on the network and on GitHub's archive service, which
  `docs/agents/testing.md` rules out.
* Bad, because it needs a download cache and an HTTP client in the test code.

## More Information

- What the media contain, which expected results are authoritative and where they are wrong:
  [Trace test media](../research/trace-test-media.md).
- How the vendored definitions are rendered and checked:
  [ADR 0041](0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md).
- Look at this decision again if Trace's media grow past about 20 MB, or if Trace starts to
  publish releases with their own checksums.

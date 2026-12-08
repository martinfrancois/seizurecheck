---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The list of real broadcasts is a TOML file, and their files are found by id

Narrowed by [ADR 0286](0286-privately-held-recordings-are-pinned-beside-the-files.md),
under which a digest may come from a pins file beside the maintainer's files instead of the list.

## Context and Problem Statement

[ADR 0031](0031-reference-set-storage.md) keeps copyrighted broadcasts out of the repository: the
repository holds a list of what each clip is, where it was documented, the time range, a checksum
and the expected verdict, and tests over the maintainer's files are skipped elsewhere with a visible
notice. The rebuilds of [ADR 0103](0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md)
cite the same findings. Where does the list live, in what format, who reads it, and how does a
test find the maintainer's file and tell a skip from a pass?

## Decision Drivers

* A finding is cited in one place, read by the rebuilds and by the test of real files alike.
* The list must read well for a person who wants to obtain the clips, and be checked by a test.
* An established parser already in the workspace, no new dependency.
* The test of real files decodes video, and `seizurecheck-core` never depends on FFmpeg.
* A skipped test must never look like a pass, also on a run where every test passes.
* The maintainer must be able to run the test with the same `ci/run` as every other check.

## Considered Options

* A TOML file under `docs/reference-set/`, read by `seizurecheck-testgen`
* A CSV file read with the `csv` crate
* The list as Rust constants in `seizurecheck-testgen`

## Decision Outcome

Chosen option: "A TOML file under `docs/reference-set/`, read by `seizurecheck-testgen`", because
each entry holds nested and free-text fields (the finding, a verdict per rule set) that TOML keeps
readable, and `toml` 1.2.1 is already in `Cargo.lock` through `xtask`.

* `docs/reference-set/broadcasts.toml` holds one `[[broadcast]]` per clip. Its header describes
  every field. `seizurecheck_testgen::broadcasts` embeds the file at build time and rejects an unknown
  field, rule set, verdict or kind, a repeated id, and a digest that is not 64 lowercase
  hexadecimal digits.
* A rebuild names its entry by id and takes the citation from there.
* The test of real files is `crates/seizurecheck-decode/tests/broadcasts.rs`, in the crate that
  decodes; it uses the analysis of `seizurecheck-core` through the public interface.
* The maintainer's files sit in one directory that the variable `SEIZURECHECK_BROADCASTS` names. A file is
  found by its name without the extension, which is the entry's id, so any container works.
* A present file must match the SHA3-256 digest of its entry. A present file whose entry has no
  digest fails and prints its digest, so the maintainer adds it after checking that the file is the
  documented broadcast.
* The test writes one line per entry, "checked" or "skipped" with the reason, straight to the
  standard error stream. The test harness captures `eprintln!` and shows it only for a failing
  test; a direct write shows on every run.
* `ci/run` mounts the directory read-only at `/broadcasts` and sets the variable in the
  container when `SEIZURECHECK_BROADCASTS` is set on the host.
* The test compares verdicts, and for an expected fail that a failure of the described kind
  exists. It does not compare time ranges: the list gives them in the broadcast's own time, and
  where a file starts within the broadcast is not known.

### Consequences

* Good, because the citation of a finding changes in one file, and a test checks that the
  rebuilds and the list agree.
* Good, because every run shows which broadcasts were checked and which were skipped and why.
* Bad, because `seizurecheck-testgen` embeds a file from `docs/`, outside its crate directory. The
  crate is never published, so packaging does not break; publishing it would need the file
  moved.
* Bad, because the time ranges are informative only until a file records where it starts.

### Confirmation

`crates/seizurecheck-testgen/tests/documented.rs` reads the list and checks it against the rebuilds.
The harness tests in `crates/seizurecheck-decode/tests/broadcasts.rs` run it on a decoder fixture:
skipped without a directory and without a file, failed without a digest and with another digest,
checked with the right one, failed on a wrong verdict.

## Pros and Cons of the Options

### A TOML file under `docs/reference-set/`, read by `seizurecheck-testgen`

One `[[broadcast]]` table per clip with a nested `[broadcast.finding]` table.

* Good, because nested data and long text stay readable.
* Good, because the parser is in the workspace already.
* Bad, because the file sits outside the crate that embeds it.

### A CSV file read with the `csv` crate

One row per clip, as the Trace Center's lists are.

* Good, because `csv` is already a dependency of `seizurecheck-testgen`.
* Bad, because a verdict per rule set and the finding's fields would be a dozen columns, several
  of them long free text, which a person can't read in a CSV.

### The list as Rust constants in `seizurecheck-testgen`

The entries as `const` items next to the rebuilds.

* Good, because the compiler checks every field.
* Bad, because a person who wants to obtain the clips would read Rust source, and the maintainer
  would edit Rust to add a digest.

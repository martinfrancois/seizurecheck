---
status: accepted
date: 2026-11-29
decision-makers: ["implementing coding agent, under martinfrancois's condition of 2026-11-14 that details of his privately held recordings stay out of anything public"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Privately held recordings are pinned beside the files, not in the list

Narrowed by [ADR 0510](0510-check-only-private-broadcasts-locally-for-a-release.md)
to run just the broadcast test locally before a release.

## Context and Problem Statement

[ADR 0104](0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md)
puts the SHA3-256 digest of each of the maintainer's broadcast files into
`docs/reference-set/broadcasts.toml`, and `crates/seizurecheck-decode/tests/broadcasts.rs` fails a
present file whose entry has no digest. The maintainer holds recordings of documented broadcasts on
the condition that nothing about them is documented publicly: where a recording came from, and
details such as its digest or size that identify the file. The repository will become public.
Gate 3 of [ADR 0256](0256-evidence-backed-reference-acceptance.md) still asks to record file
identity and the evidence that links each recording to its finding.

Where does a recording's digest live, so that the check stays meaningful and the repository says
nothing about a privately held recording?

## Decision Drivers

* Nothing in the repository, its issues or its pull requests may say or imply where a privately
  held recording came from, or pin its digest, size or source.
* A present file must still be identified before its verdict counts, so a wrong file can't pass
  as the documented broadcast.
* The maintainer runs the check with the same `SEIZURECHECK_BROADCASTS=/path ci/run` as before.
* The list still serves as the public record of each finding and its expected verdict.
* One place for each digest, and a typo in an id or a digest fails loudly.

## Considered Options

* A pins file beside the recordings, read by the test
* Digests in an environment variable
* No pin: check any file named after an entry
* Keep the digests in the public list

## Decision Outcome

Chosen option: "A pins file beside the recordings, read by the test", because it keeps the
identity check of ADR 0104 and moves only the digest, into the directory that already holds the
recordings and never enters the repository.

* The directory `SEIZURECHECK_BROADCASTS` names may hold `pins.toml`, with one table `[sha3_256]`
  that maps an entry's id to the digest of the maintainer's file. `Broadcasts::pinned` in
  `crates/seizurecheck-testgen/src/broadcasts.rs` reads it and refuses an id the list lacks, an entry
  the list pins already, a digest that is not 64 lowercase hexadecimal digits and any other table.
* The list's `sha3_256` field stays, for a recording whose digest may be public. No entry uses it
  today.
* A present file with no digest in either place fails and prints the line to add to `pins.toml`.
* The maintainer keeps the evidence that links each recording to its finding, and his observations
  from it, in the same directory. The repository states only that privately held recordings of
  documented broadcasts were checked and which verdict they got, with the regulator's findings
  linked.

This narrows ADR 0104, whose digest may now come from the pins file as well as the list. It
narrows [ADR 0031](0031-reference-set-storage.md), whose list held a digest for every
broadcast: the digest of a privately held recording stays out. It narrows gate 3 of ADR 0256:
the record of file identity and the evidence linking a recording to its broadcast is kept with
the recording, outside the repository. The gate itself, a small set of real broadcasts that get
the expected verdict, is unchanged.

### Consequences

* Good, because the public list and docs say nothing about a privately held recording, and the
  test still refuses a file whose bytes differ from the pinned ones.
* Good, because a recording whose digest may be public can still be pinned in the list, as
  before.
* Bad, because a reader of the repository can't see which file the maintainer checked; the release
  evidence for gate 3 rests on the maintainer's private directory.
* Bad, because losing the directory loses the pins with the recordings. The pins are useless
  without the recordings, so they share their backup.

### Confirmation

The harness tests in `crates/seizurecheck-decode/tests/broadcasts.rs` run a decoder fixture through
the pins file: checked with its pinned digest, failed with another one, a list unchanged without
a pins file, and a pins file refused for each mistake above. `git grep` for `sha3_256 = "` in
`docs/reference-set/broadcasts.toml` finds no digest of a privately held recording. Before a
release the maintainer runs `SEIZURECHECK_BROADCASTS=/path ci/run` and reads a "checked" line for
each recording he holds.

## Pros and Cons of the Options

### A pins file beside the recordings, read by the test

A `pins.toml` in the maintainer's broadcast directory names each recording's digest by its id, and
the test adds those digests to the list it reads.

* Good, because the identity check stays as strict as before.
* Good, because the pins move with the recordings and are mounted by the existing `ci/run`
  volume.
* Bad, because the test reads a second file format, with its own errors.

### Digests in an environment variable

A variable such as `SEIZURECHECK_BROADCAST_PINS=id=digest,...` that `ci/run` passes into the
container.

* Good, because no file is needed beside the recordings.
* Bad, because the digests then live in a shell history or a script, apart from the recordings,
  and `ci/run` needs one more variable.

### No pin: check any file named after an entry

The test analyses every file whose name matches an id, without a digest.

* Good, because nothing identifies the file anywhere.
* Bad, because any file with the right name would count as the documented broadcast, so the
  check could pass on the wrong recording.

### Keep the digests in the public list

Leave the digests in `broadcasts.toml`, as ADR 0104 has it.

* Good, because nothing changes.
* Bad, because the digest identifies one exact file, which breaks martinfrancois's condition once
  the repository is public.

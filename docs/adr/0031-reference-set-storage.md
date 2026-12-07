---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Where each part of the reference set lives

Narrowed by [ADR 0286](0286-privately-held-recordings-are-pinned-beside-the-files.md),
which keeps the digest of a privately held recording out of the list.

## Context and Problem Statement

The reference set ([ADR 0015](0015-four-step-procedure-for-interpretations.md), [ADR 0019](0019-go-public-bar.md)) has three
kinds of video with different legal situations: synthetic threshold tests, harmless real footage,
and real broadcasts known to have failed. Video files are large, and Git keeps every version of
every file forever. How is each kind stored?

## Decision Drivers

* Anyone should be able to rerun as much of the reference set as the law allows.
* Copyrighted broadcasts must never be published by seizurecheck.
* The main repository should stay small.
* Every platform must test the same frames.

## Considered Options

* Split by what the law and the size allow
* Everything in the main repository through Git LFS
* Synthetic tests only, no real footage

## Decision Outcome

Chosen option: "Split by what the law and the size allow", because each kind sits where its licence
allows, the main repository stays small, and anyone can rerun the synthetic and harmless-footage
tests from public material alone.

- **Synthetic threshold tests** (Trace's and seizurecheck's own) are not stored. The repository holds
  the generator and the definitions, and the videos are produced when the tests run. A checksum per
  generated video proves every platform tests the same frames. Trace's generator and definitions are
  BSD-3-Clause.
- **Harmless real footage** (pans, grain, credits, distant fireworks) comes only from openly
  licensed sources, such as Creative Commons films and public-domain archives. It lives in a
  separate public media repository with a file listing each clip's source, licence and checksum. The
  main repository downloads clips by checksum.
- **Real broadcasts known to have failed** are copyrighted. The repository holds only a list: what
  each clip is, where it was documented as failing, the time range, a checksum and the expected
  verdict. The files stay on the maintainer's storage; those tests run locally before each release
  and are skipped elsewhere with a visible notice.

Origin: interview decision by martinfrancois, Q19, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:05:22 UTC):

> 1

This was the agent's recommendation.

### Consequences

* Good, because the main repository holds no video.
* Good, because the list tells outsiders which broadcasts to obtain if they want to rerun those
  tests.
* Bad, because the known-failed broadcast tests can only run where the maintainer's files are, so
  outside maintainers cannot reproduce that part.
* Bad, because the public media repository is another repository to maintain, and it can be public
  only once naming it does not reveal seizurecheck while seizurecheck is private.

### Confirmation

The test suite generates synthetic videos and checks each against its recorded checksum. Clip
downloads are checked by checksum. Tests that need the known-failed broadcasts print a visible skip
notice when the files are missing. `docs/agents/testing.md` and `docs/agents/never-commit.md` forbid
committing video files without an open licence.

## Pros and Cons of the Options

### Split by what the law and the size allow

Generated synthetic tests, a public media repository for openly licensed footage, and a list for
copyrighted broadcasts, as described above.

* Good, because of the reasons above.
* Bad, because the set lives in three places.

### Everything in the main repository through Git LFS

All reference videos committed to seizurecheck's repository, stored through Git's large-file extension.

* Good, because there is one place for everything.
* Bad, because the copyrighted broadcasts could never be included once the repository is public, and
  GitHub's free large-file storage is limited to 1 GB.

### Synthetic tests only, no real footage

The reference set holds only generated threshold tests.

* Good, because it is the simplest.
* Bad, because step 2 of the four-step procedure needs harmless real footage to set limits on camera
  motion and grain, so this would undo that decision.

## More Information

- What Trace's definitions contain and which expected results are authoritative:
  [Trace test media](../research/trace-test-media.md).
- "Reference set" is defined in `CONTEXT.md`.
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q19.

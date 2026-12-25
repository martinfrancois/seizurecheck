---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois, "implementing coding agent, for the checks in the workflow and the steps after a failed build"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A published release and its tag never change

## Context and Problem Statement

`release.yml` uploads files with `--clobber`, which replaces a file of the same name. Before
2026-12-14 nothing on GitHub stopped a later run, or anyone with a token that can write, from
replacing an archive and `checksums.txt` of a published release, or from moving its tag. Then the
checksums still match the replaced archive, and only a user who runs `gh attestation verify`
notices. What may change after a release is published, and how is a mistake in one corrected?
([issue 438](https://github.com/martinfrancois/seizurecheck/issues/438))

## Decision Drivers

* Someone who checked an archive once can rely on that version staying the same.
* release-please creates the tag together with a draft, and `release.yml` fills the draft
  ([ADR 0137](0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md)).
  That must keep working without a person or a secret.
* A failed build must have a way forward that needs no exception to the rule.

## Considered Options

* Release immutability and a tag ruleset, with checks in the publish job
* The tag ruleset alone
* Replace the files of a release when it has a mistake

## Decision Outcome

Chosen option: "Release immutability and a tag ruleset, with checks in the publish job".
martinfrancois decided on both settings and on the correction by a new version in issue 438:

* GitHub's release immutability is on. It locks the files and the tag of each release published
  since. The title, the notes and the "latest" mark can still be edited.
* The ruleset "Protect version tags" blocks changing and deleting `v*` tags, with nobody exempt.
  Creating one stays allowed.
* A correction is a new version. A published release is neither changed nor deleted.

The coding agent chose the rest. The publish job stops unless the release is still a draft. After
publishing it fails unless GitHub reports the release as immutable and the SHA-256 of every
published file equals the file the run built. When a build fails and its version is given up, the
draft is deleted and the tag stays, because the ruleset refuses to delete it.

### Consequences

* Good, because a downloaded version can be compared with the release at any later time.
* Good, because release-please finds the tag of a given-up version. Its next pull request lists
  the commits since that tag, and `last-release-sha` is not needed.
* Bad, because release-please opens that pull request only when a commit it lists, such as a `fix:`,
  follows the tag. The fix of a failed build needs that type even when it changes CI alone.
* Bad, because the notes of the release after a given-up version lack that version's changes until
  someone adds them. `docs/releasing.md` has the step.
* Bad, because a mistake in a published file, however small, costs a new version.
* Bad, because v0.2.0 and v0.2.1 were published without immutability, and GitHub applies the
  setting to later releases only. The ruleset protects their tags, but their files can still be
  replaced.

### Confirmation

v0.3.0 and v0.4.0 went through the draft, the upload and the publication with both settings on.
For both, every line of `checksums.txt` matched the downloaded files, and `gh release verify` and
`gh release verify-asset` confirmed the release and all eleven files. GitHub reports both as
immutable. The publish job checks this for each later release, and
[Repository settings](../agents/repository-settings.md) has the commands that read the settings.

## Pros and Cons of the Options

### Release immutability and a tag ruleset, with checks in the publish job

GitHub locks the files and the tag, and the publish job stops when that lock or a file is not as
expected.

* Good, because GitHub refuses the change itself, also to a token that can write.
* Good, because the check fails on the first release that is published after someone turned
  immutability off.
* Bad, because an administrator can turn either setting off.

### The tag ruleset alone

A ruleset blocks changing and deleting `v*` tags, and the files of a release stay replaceable.

* Good, because a tag always names the same commit.
* Bad, because the archives, which are what most people download, can still be replaced.

### Replace the files of a release when it has a mistake

A corrected file is uploaded over the wrong one, as `gh release upload --clobber` allows.

* Good, because no new version is needed.
* Bad, because two people with the same version can have different programs, and a verdict from
  one can't be repeated with the other.

## More Information

[GitHub on immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)
and [on rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets).

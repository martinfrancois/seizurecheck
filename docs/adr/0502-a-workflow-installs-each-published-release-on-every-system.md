---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A workflow installs each published release on every system

## Context and Problem Statement

The release workflow builds each archive, checks it on the system it is for and publishes it. Nothing
looked at the release after that. A wrong address, a file that is missing or damaged, an attestation
that doesn't verify or an install script that fails would show only when somebody installs the release.
[Issue 667](https://github.com/martinfrancois/seizurecheck/issues/667) asks for a check of the published
files. What does it do, and when does it run?

## Decision Drivers

* It takes the way of a user: public addresses, no token for a download, the published install script.
* It runs without anybody starting it, on GitHub's runners alone.
* It covers each archive on the system it is for.
* It needs no build and no Rust.

## Considered Options

* Run the published install script and the self-test on each system
* Download each archive and run the smoke test of `xtask` on it
* Check the draft release before it is published

## Decision Outcome

Chosen option: "Run the published install script and the self-test on each system", because the script
already downloads the archive, compares its checksum and checks where it was built, and the self-test
compares the program's verdicts with the reference ones on the user's system. The release build ran the
self-test on each archive before. Here it shows that the installed copy works.

`.github/workflows/published-release.yml` has two jobs. One checks that the addresses in the README lead
to this release, downloads every file that `checksums.txt` lists, compares the checksums and verifies the
attestation of each. The other installs the program on five runners, one for each archive, compares its
version with the tag and runs `seizurecheck --self-test`. `release-please.yml` calls the workflow after
the release build. It can also be started by hand for an older release, and then leaves out the README's
addresses.

### Consequences

* Good, because the install scripts are tried as published, which nothing did before.
* Good, because the workflow needs no Rust, no build and no secret.
* Bad, because it can only report a fault of a release that is already out. `docs/releasing.md` says
  what to do then.
* Bad, because it says nothing about a download with a browser, which macOS and Windows treat in another
  way.

### Confirmation

Tried on version 0.7.0 as published, on 26 December 2026
([run 51899243015](https://github.com/martinfrancois/seizurecheck/actions/runs/51899243015)): all nine
listed files have the stated checksum and a valid attestation. On each of the five runners the script
installed the program, and 72 of 72 cases of the self-test gave the expected verdict. The job on macOS
x86-64 took 79 seconds, each of the others less than half a minute. The look at the README's addresses
passes for 0.7.0 and fails for 0.6.0, which isn't the latest release
([run 51902963799](https://github.com/martinfrancois/seizurecheck/actions/runs/51902963799)).

## Pros and Cons of the Options

### Run the published install script and the self-test on each system

The workflow described above, which does what a user does.

* Good, because it is short: the script and the program do the work.
* Bad, because no program runs from the Windows ZIP here. Its checksum and attestation are checked, and
  the release build has run the program from it.

### Download each archive and run the smoke test of `xtask` on it

A job for each system downloads the archive and runs the check of the release build again.

* Good, because it also compares a whole report with a pinned digest.
* Bad, because the release build has made that comparison on the same bytes, and the checksums say that
  they are the same.
* Bad, because it builds `xtask` on five runners.

### Check the draft release before it is published

The same check runs on the draft, between the build and the publication.

* Good, because a fault would hold the release back.
* Bad, because a draft has no public address. The check would use a token and other addresses than a
  user, and would miss the faults it is for.

## More Information

[ADR 0378](0378-each-release-publishes-an-install-script-for-each-system.md) has the install scripts and
[ADR 0551](0551-the-self-test-runs-the-program-on-encoded-reference-clips.md) the self-test.

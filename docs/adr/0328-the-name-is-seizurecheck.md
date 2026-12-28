---
status: accepted
date: 2026-12-02
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The name is seizurecheck, with a tagline wherever it stands alone

## Context and Problem Statement

[ADR 0029](0029-the-first-name-joined-pse-and-check-in-one-word.md) named the tool after the
industry term "PSE check", the abbreviation broadcasters and delivery specs use. Outside
broadcasting few people know the abbreviation, and martinfrancois wants anyone who sees the name to
understand what the tool is for. The tool has no release yet, so the name can still change at no
cost to any user
([ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md)). What
should the tool be called at its first release?

## Decision Drivers

* Anyone who sees the name understands what the tool is for.
* The name must not suggest "safe" ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* One spelling in repository, crates, command and code.
* The name is free on crates.io, PyPI, npm, Homebrew and GitHub, as a .com domain and in the
  trademark databases.

## Considered Options

* `seizurecheck`
* Keep the name of ADR 0029

## Decision Outcome

Chosen option: "`seizurecheck`", because it says what the tool looks for in a word anyone knows,
and it keeps the "check" that ADR 0029 chose to follow tools such as `shellcheck`.

martinfrancois decided this on 2026-12-02 ([issue 391](https://github.com/martinfrancois/seizurecheck/issues/391)).
Before the choice, crates.io, PyPI, npm, Homebrew, GitHub, the .com domain and the US trademarks
were checked and found free. martinfrancois then checked the EU and international trademark
databases, found nothing, and registered seizurecheck.com.

A tagline travels with the name wherever the name stands alone, so nobody reads "seizure" as a
confiscation: "seizurecheck: find flashes in videos that can trigger seizures". It stands in the
README's title line, the command's `--help` and the crates' descriptions. The repository's
description on GitHub says the same in a sentence of its own: "Finds flashes in videos that can
trigger seizures and reports a pass or fail per photosensitive epilepsy (PSE) standard".

The crates, the command, the binary in the release archives, the environment variables, the
report's tool name, the docs, the decision records, the workflows and the scripts take the new
name in one change, and the GitHub repository is renamed right after it merges. Nothing keeps the
earlier name: no alias, no second command and no shim, since nothing was released under it.

### Consequences

* Good, because the name tells a newcomer what the tool is for.
* Good, because one spelling holds everywhere, as ADR 0029 wanted.
* Bad, because broadcast people who search for "PSE check" no longer find the term in the name.
  The README's first sentence still says "photosensitive epilepsy (PSE)".
* Bad, because "seizure" alone can be misread, which the tagline answers.

### Confirmation

A case-insensitive search of the tree for the earlier name finds only history: the changelog and
dated documents. The crates' package names,
the binary and the README heading use `seizurecheck`.

## Pros and Cons of the Options

### `seizurecheck`

One word: the condition the standards guard against, plus "check".

* Good, because it is clear to people outside broadcasting.
* Good, because it was free in every registry and trademark database checked.
* Bad, because "seizure" also means a confiscation, which the tagline has to rule out.

### Keep the name of ADR 0029

The industry abbreviation PSE plus "check", in one word.

* Good, because nothing changes.
* Bad, because the abbreviation means nothing to most people who need the tool.

## More Information

The rename and the restart of the version numbers
([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)) landed in the same change.
The domain points at the repository only once the repository is public (issue 391).

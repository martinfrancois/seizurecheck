---
status: superseded by [ADR 0328](0328-the-name-is-seizurecheck.md)
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The first name joined PSE and check in one word

[ADR 0328](0328-the-name-is-seizurecheck.md) replaces this decision: before the first release the
tool became seizurecheck, a name that people outside broadcasting understand.

## Context and Problem Statement

The repository needs a name to exist. The tool never claims a video is "safe"
([ADR 0007](0007-definite-verdict-per-standard-and-version.md)), so the name must not suggest it either, which
rules out names like "seizuresafe" or "flashguard". Broadcasters and delivery specs call this work a
"PSE test" or "PSE check". Every candidate below was free on crates.io when checked (18:55:07 UTC).
What is the tool called?

## Decision Drivers

* People search for the industry term.
* The name must not suggest "safe".
* One spelling in repository, package, command and code.

## Considered Options

* PSE check as one word
* `pse-check`
* `photic`
* `threeflash`
* `strobecheck`

## Decision Outcome

Chosen option: "PSE check as one word", because it uses the industry term and is the same string
as repository, package, command and code.

Origin: interview decision by martinfrancois, Q17, 2026-11-13. He answered the agent's list by
asking whether to write the name as one word or as `pse-check` (18:57:39 UTC). The agent recommended
one word (18:57:48 UTC) and martinfrancois accepted
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:58:28 UTC):

> Go with that

### Consequences

* Good, because people typing the industry term into a search box find it.
* Good, because the one-word name follows the pattern of tools such as `shellcheck` and
  `yamllint`.
* Bad, because "PSE" does not stand out as a word at first glance. The README heading covered
  that by following the name with "PSE check for video files".

### Confirmation

The repository, the crates' package names, the binary and the README heading used the one-word
name until ADR 0328.

## Pros and Cons of the Options

### PSE check as one word

One word, the industry abbreviation PSE plus "check".

* Good, because it is one spelling everywhere, and GitHub has one near match.
* Bad, because it reads less clearly than the hyphenated form at first glance.

### `pse-check`

The same words with a hyphen between them.

* Good, because "PSE" stands out as its own word.
* Bad, because Rust turns a hyphen into an underscore in code, so the code would say `pse_check`
  while the repository and command keep the hyphen.
* Bad, because on GitHub it also matches unrelated "pseudo-check" projects (45 results), and one
  repository already has that exact name.

### `photic`

The medical word for "caused by light".

* Good, because it is short and covers flashes and patterns alike.
* Bad, because it does not tell a newcomer what the tool does, and 76 small unrelated GitHub
  repositories share the name.

### `threeflash`

From the "three flashes" rule at the centre of every standard.

* Good, because it is memorable and unused on GitHub.
* Bad, because it undersells the pattern and red checks.

### `strobecheck`

A plain-English name built on "strobe".

* Good, because it is unused on GitHub and clear to lay people.
* Bad, because it is less clear to the broadcast people who say "PSE".

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q17.

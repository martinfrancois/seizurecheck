---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [coordinating coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The docs name martinfrancois for his decisions and the maintainer for role rules

## Context and Problem Statement

The docs, decision records, specs, workflows and code comments called the person who runs
seizurecheck "the owner", about 700 times. `docs/agents/documentation-and-writing.md` asked for
that word. It served two meanings: a decision or a statement of one person, and a rule for
whoever runs the project, such as who merges. The README used it once, for who checks the
privately held recordings.

On 2026-12-07 martinfrancois said he was not sure about "owner", especially in the README, and
asked how other projects word it. The coordinating agent read the docs of ten popular
command-line projects on 2026-12-07: [ripgrep](https://github.com/BurntSushi/ripgrep),
[bat](https://github.com/sharkdp/bat), [fd](https://github.com/sharkdp/fd),
[hyperfine](https://github.com/sharkdp/hyperfine), [ruff](https://github.com/astral-sh/ruff),
[just](https://github.com/casey/just), [eza](https://github.com/eza-community/eza),
[zoxide](https://github.com/ajeetdsouza/zoxide), [lazygit](https://github.com/jesseduffield/lazygit)
and [GitHub CLI](https://github.com/cli/cli). None uses "owner" for a person; they say
"maintainer" or "maintainers", "author", or the person's name.
Which word do the docs use for him?

## Decision Drivers

* A reader of a decision record must see who decided. The front matter already names him in
  `decision-makers`.
* A rule must still hold when someone else maintains the project.
* The repository goes public, and its README reads like other command-line projects'.
* The word must not come back by habit, from a person or a coding agent.

## Considered Options

* Split by meaning
* "The maintainer" everywhere
* His name everywhere
* Keep "the owner"

## Decision Outcome

Chosen option: "Split by meaning", because it is the only option that meets the first two drivers: a
record names who decided, and a rule stays true when someone else maintains the project.
martinfrancois chose it on 2026-12-07. A decision or a statement of his names him: "martinfrancois
decided on 2026-12-01 ...", as the `decision-makers` front matter does. A rule for whoever has the
role says "the maintainer", or "maintainers" where it applies to everyone who maintains the project:
"the maintainer makes the repository public". The README's sentence about the recordings says "The
maintainer checks ...".

`cargo xtask check-wording` fails on the word "owner", also in the plural and the possessive, in
any file under the repository's directory, apart from build output. In Rust source it reads the
comments and the string literals. It skips licence texts, the vendored Trace media, and its own
source with its tests. It accepts the word inside a file name, a flag, a variable or a format
placeholder, GitHub's repository argument in GraphQL queries, the user that owns a file, the tile
that owns an edge in the pattern detector, and the word in quotes.

### Consequences

* Good, because a record says who decided by name, and a rule says what any maintainer does.
* Good, because `ci/check.sh` fails on the word, so it does not return unnoticed.
* Bad, because a new use of the word for something other than a person needs a pattern in
  `xtask/src/wording.rs`.
* Neutral, because the change touched accepted records in place. It changes the word and no
  meaning, so no record was superseded or narrowed for it. The file names of records 0028, 0038
  and 0347 keep "owner", because links point at them.

### Confirmation

`cargo xtask check-wording` passes in `ci/check.sh`, and the tests of `xtask/src/wording.rs`
show which uses it reports and which it accepts.
`docs/agents/documentation-and-writing.md` states the rule under "For any reader on any machine".

## Pros and Cons of the Options

### Split by meaning

A text that records what he decided or said names him, and a rule for the role says "the
maintainer".

* Good, because each sentence says what it means: one person's decision, or a duty of the role.
* Good, because it matches the `decision-makers` front matter.
* Bad, because a writer has to tell the two cases apart.

### "The maintainer" everywhere

Every use becomes "the maintainer".

* Good, because it is one word to remember.
* Bad, because "the maintainer decided on 2026-11-13" hides who decided once a second maintainer
  joins.

### His name everywhere

Every use becomes "martinfrancois".

* Good, because it is exact today.
* Bad, because a rule such as "martinfrancois merges" stops being true when someone else
  maintains the project.

### Keep "the owner"

Leave the docs as they are.

* Good, because nothing changes.
* Bad, because none of the ten surveyed projects uses the word for a person, and
  martinfrancois was unsure about it in the README.

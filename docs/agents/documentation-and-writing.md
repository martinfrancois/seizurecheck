# Documentation and writing

Rules for every piece of prose in the repository: docs, decision records, specs, comments, commit
messages, pull request text, and the messages the tool prints.

## Plain words

- Short sentences, one idea each. Active voice: name who or what acts.
- The plain word over the fancy one: "use", "help", "many", "because".
- Facts and numbers with their source. Give the measurement, the version, the clause. Leave out
  words that praise.
- Sentence-case headings. No em dashes. No decorative emoji. Bold is for the rare term that needs
  it. The fixed MADR headings in decision records keep their title case.
- Say what a thing does. If a sentence could stand unchanged in another project's docs, cut it.

## Words of the glossary

Use the terms in `CONTEXT.md` exactly, and none of the words it lists under "Avoid". A verdict is
a pass or a fail of one video against one standard. seizurecheck never calls a video "safe" or
"unsafe", in a doc, a message or a test name. The Trace Center 2024 text is a proposal; say so
wherever it is named to a user.

## For any reader on any machine

Write for a maintainer who has a different computer, a different coding agent and no access to
the conversation that produced the change. Name martinfrancois where a text records what he
decided or said ("martinfrancois decided on 2026-12-01 ..."). A rule for whoever does a job says
"the maintainer" ("the maintainer merges"). Never write "the owner" for him:
`cargo xtask check-wording` fails on it
([ADR 0361](../adr/0361-the-docs-name-martinfrancois-for-his-decisions-and-the-maintainer-for-role-rules.md)).
Say "the user" for the person driving an agent. Describe a condition by its cause, such as "a
machine without a C compiler", never as "here" or "this host".

## Keep the docs true

- The README describes what exists. It states the status plainly, promises nothing with a date,
  and changes in the pull request that changes what it describes. [The README](readme.md) has
  the rest of its rules.
- When a doc promises something the code does not do, decide which one is wrong before editing
  either.
- When you fix a wording pattern, search the docs for its other occurrences and fix them in the
  same change.
- An issue that finds a case where seizurecheck can pass what a standard's text may fail, or judges
  other pictures than a player shows, gets its row in `docs/what-a-pass-does-not-cover.md` in the
  pull request that files or finds it. If you file it outside a pull request, add the row in a
  pull request of its own. The pull request that fixes the case removes the row; a case whose
  issue is closed as not planned keeps it.
- A change that makes seizurecheck handle something differently from the tools before it adds or
  updates its row in [What makes seizurecheck different](../what-makes-seizurecheck-different.md) in the
  same pull request, with a source for seizurecheck's side and for the other tools', or "Not
  compared" where the sources do not cover them. Keep the words modest: no "best" or "only", no
  claim about a tool that the sources do not cover, and "publishes no method" where a tool's
  method is not public. A decision still in an open pull request appears there only as planned.
- Detailed agent guidance goes into the page under `docs/agents/` that owns the topic. `AGENTS.md`
  stays a short router with the rules every task needs.

## Standards

Restate a rule of a standard in your own words and cite the standard, its edition and the clause.
[What must never be committed](never-commit.md) says what may be quoted.

## Comments, commits and pull requests

- A code comment gives a lasting reason. The history of a change goes into the commit message.
- Commit subjects follow Conventional Commits and say what changes for someone reading the log.
- Pull request text is written in the first person, in plain words: what changes, why, how it was
  verified with the exact commands and results, what is out of scope, and what could not be run.
- Decision records cite issues and pull requests as full Markdown links with text that says what
  they point to.
- Name a commit only when it is on `main` or under a tag. Commits of open pull requests and of trials get
  lost or replaced. Say in words what such a state had and lacked, and link the pull request that holds
  the change. For figures measured before version 1.0.0,
  [the table of states](../performance.md#states-of-the-code-between-070-and-100) has the names. The
  evidence of a release candidate may name its commit where the page also names the tag with the same
  files.

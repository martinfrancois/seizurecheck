# Specification and decision records

How OpenSpec governs what the tool does, and when and how to write a decision record. The specs
say what seizurecheck must do. The records say why it was decided that way and what else was weighed.

## Behaviour changes go through an OpenSpec change

A change in what a user can observe starts as an OpenSpec change and is archived in the pull
request that implements it. Archiving merges the change's requirements into `openspec/specs/`, so
`main` always holds specs that match the code.

The project uses its own workflow schema, `seizurecheck`, set in `openspec/config.yaml` and defined in
`openspec/schemas/seizurecheck/`. A change has five artifacts, written in this order:

1. `proposal.md`: why the change is needed and which capabilities it adds or modifies.
2. `specs/<capability>/spec.md`: the requirements, as a delta against `openspec/specs/`.
3. `design.md`: how it will be built.
4. `adr.md`: the decision review, described below.
5. `tasks.md`: the checklist the implementation works through.

### Commands

`ci/run openspec <arguments>` runs it in the CI container. To run it directly, install it with
`mise install` for Node and then `npm ci --ignore-scripts --prefix ci/npm`. With mise active in your
shell, `openspec` is then on `PATH`. Without mise, set `OPENSPEC_TELEMETRY=0` and call
`ci/npm/node_modules/.bin/openspec`.

```sh
openspec new change <name>                        # start a change; <name> is kebab-case
openspec status --change <name>                   # which artifacts exist, which comes next
openspec instructions <artifact> --change <name>  # what to write, with the project's rules
openspec validate <name> --strict                 # check one change
openspec validate --all --strict                  # check every change and spec; CI runs this
openspec archive <name> --yes                     # merge the deltas into openspec/specs/
openspec list --specs                             # the capabilities that exist
openspec show <spec> --type spec                  # one spec in full
```

The repository keeps no OpenSpec skills
([ADR 0353](../adr/0353-the-generated-openspec-skills-are-removed.md)). A contributor who wants
them installs them on the machine where their coding agent runs, with
`openspec init --scope global --tools <tool>` from OpenSpec
[2.1.0](https://github.com/Fission-AI/OpenSpec/releases/tag/v2.1.0) or later. Through `ci/run` they
would go to the container's home directory, which is removed when the container ends.

### Rules for specs

- Each standard has its own capability, named after the standard, for example `itu-r-bt1702`.
- A requirement that restates a rule of a standard names the standard, its edition and the clause,
  in words of our own. [What must never be committed](never-commit.md) says why the words must be
  ours.
- An interpretation is a requirement plus a decision record. The requirement says that it is an
  interpretation and names the record.
- A requirement with a numeric limit has one scenario just inside the limit and one just outside
  it.
- A change that can alter any verdict against a standard raises that standard's analysis version
  in the same change, from the first release on. Before it the version stays 1
  ([ADR 0329](../adr/0329-the-version-numbers-restart-at-the-first-release.md)).

A change with no requirement at all, such as a refactor, sets `skip_specs: true` in its
`.openspec.yaml`. Most such work needs no OpenSpec change in the first place.

## The decision review

Every OpenSpec change has an `adr.md` that answers one question: does this change make a lasting
decision? If it does, each decision becomes a record under `docs/adr/` and `adr.md` lists them. If
it does not, `adr.md` says so in a sentence or two. The schema's `adr` step carries the full
instruction; `openspec instructions adr --change <name>` prints it.

After archiving, resolve links from the archived file. A relative link from its `adr.md` to
`docs/adr/` starts with `../../../../docs/adr/`.

Work without an OpenSpec change gets the same review before its pull request: go through the
choices made and write the records they need.

## When a record is required

Write a record, in the same pull request, when:

- a choice can't be recovered from the code, and the obvious cleanup of a line would undo it;
- several options were weighed and one was picked, by a maintainer, by an agent, or by both. The
  record names the options that lost and why. A decision must not live only in a chat, a pull
  request, a commit message or an agent guide such as `docs/agents/readme.md`;
- an approach, library, tool or setting was tried or seriously considered and rejected for a
  reason that is not obvious, so the next maintainer does not try it again;
- a measured or verified fact decided the choice. Keep the numbers with the versions and
  conditions they were taken under. A file copied into the repository from a dependency that
  nothing pins, such as the musl that the Rust toolchain bundles, counts: the record says where the
  copy comes from and what keeps it current;
- a gap in a standard is filled by an interpretation. The record gives the source or the
  measurements that settled it, and [the page of open
  questions](../open-questions-in-the-standards.md) gets the question or names the interpretation in
  the row that has it. A test in `crates/seizurecheck-core/tests/rule_set.rs` fails otherwise;
- the code deviates from the issue or the spec that asked for it;
- a setting outside the repository is kept on purpose, or an issue is closed because something
  "doesn't matter";
- a session settled several lasting decisions. Review the conversation and the commit history
  before finishing and capture them.

If someone has to ask for a record after the decision was made, add the record and sharpen the
trigger in this list that should have fired.

## How to write a record

- Copy `docs/adr/adr-template.md` to `docs/adr/NNNN-short-title-in-kebab-case.md`. `NNNN` is one
  more than the highest number on the branch the pull request targets.
  When several pull requests are prepared side by side, whoever plans them gives each a range of
  numbers. Numbers a range leaves unused stay skipped; `docs/README.md` says so for readers.
- Add the record to the list in `docs/README.md` under the heading it belongs to, in the same pull
  request. `cargo xtask check-adr` fails on a record the list does not link.
- Keep the [MADR 4](https://adr.github.io/madr/) shape: front matter with `status`, `date`,
  `decision-makers`, `consulted` and `informed`, then the sections of the template in its order.
  `More Information` is the only optional section.
- Fill every section with facts of this project. No placeholder from the template survives.
- `decision-makers` is `[martinfrancois]` for a choice he made. For a choice a coding agent
  made, write `implementing coding agent`, plus how martinfrancois approved it when he did.
  `consulted` names only people or parties who gave input and may be `[]`.
- Open every option under `Pros and Cons of the Options` with one or two sentences that say what
  the option concretely is, before any Good or Bad bullet.
- Say in `Confirmation` how to check that the decision still holds: a test name, a command, a
  file to look at.
- Cite issues and pull requests as full Markdown links whose text says what they point to, also
  inside the front matter. No bare `#12` and no bare URL.
- Point at the record from the code or configuration it protects, with a one-line comment that
  says what breaks if the line goes, plus the record's path.
- Write plain, short, factual sentences, for a reader on any machine.

### Accepted records are superseded, not rewritten

`status` is `accepted`, or `superseded by [ADR NNNN](NNNN-short-title.md)` once a later record
replaces the decision. When a decision changes, write a new record. In the old one change only the
`status` line and add one sentence under the title that names the new record. Everything else in
the old record stays as it was written, so the history of the reasoning survives. Correcting a
fact, a link or the wording without changing the decision is fine.

A later record can narrow a decision without replacing it, for example by saying when a check
runs. The old record then keeps `status: accepted` and gets one sentence under the title that
starts "Narrowed by" and names the later record and what it changed. Its entry in
`docs/README.md` ends with "narrowed by ADR NNNN".

### The shape check

`cargo xtask check-adr` checks every record: file name and number, front matter, status values,
the required sections in order and not empty, a chosen option that is one of the considered
options, an opening sentence for each option, no leftover placeholder, link style and no em dash.
It also checks that `docs/README.md` links every record and links no record that does not exist,
that every note under the title of an accepted record starts "Narrowed by", that a superseded
record's note links the record that replaces it, and that each record's entry in `docs/README.md`
says "superseded by ADR NNNN" exactly when its status says so and names after "narrowed by"
exactly the records its "Narrowed by" notes link. A record that a note only mentions, without a
link, does not count. `ci/check.sh` runs it. The checker and its tests are in `xtask/src/adr.rs`.

## The glossary

`CONTEXT.md` fixes the project's terms. When a change adds a term, redefines one or retires one,
the same change updates `CONTEXT.md`, and code, specs and docs follow the new wording. If a
discussion needs a word the glossary lacks, add it there first.

## Maintainer feedback

When the maintainer or the user corrects something repeatable or states a preference for this
repository, write it into the page under `docs/agents/` that owns the topic, in the same change.
If a rule already covered it and was missed, sharpen the rule or move it closer to where the work
starts. Use `AGENTS.md` only for rules that apply to every task.

# Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from what a
standard's text says. seizurecheck gives a pass or a fail against one standard at a time and never
calls a video safe; please keep to those words in issues and pull requests too.

**Coffee on me.** If you've had a pull request merged here and we meet in person, at a conference
or anywhere else, tell me your GitHub handle and I'll buy you a coffee or a drink. It's one per
person, however many pull requests you've made. It's a thank-you, not payment: the project doesn't
pay for contributions or offer bounties.

Please follow the [code of conduct](CODE_OF_CONDUCT.md). If AI helped with a change, follow the
[AI contribution policy](AI_CONTRIBUTION_POLICY.md) and fill in the
[AI disclosure](#ai-disclosure). For a suspected vulnerability, don't open a public issue; use the
private path in the [security policy](SECURITY.md).

## Reporting a wrong verdict

Say which standard, which verdict you expected and why, with the clause of the standard, and
attach the JSON report (`seizurecheck --json report.json <file>`). Attach the video only if its
licence lets you share it. Broadcast footage, clips from streaming services and files of unknown
origin can't enter the repository or its issues; describe them instead, with where the public
finding about them is. Don't embed a flashing video or GIF where it plays without a click.

## Three ways to contribute

I want your time to go into pull requests that don't collide with someone else's work and that I
can accept. So every contribution takes one of these paths:

- **Small fix**: a bug fix, a typo, a docs improvement or a similar small change needs no issue.
  Open a pull request straight away. If an issue for it already exists, claim that issue first as
  described in [Solve an issue](#solve-an-issue).
- **Existing issue**: claim it with `/take` and wait for the assignment before you open a pull
  request (see [Solve an issue](#solve-an-issue)).
- **New feature**: start a thread in the
  [Ideas discussions](https://github.com/martinfrancois/seizurecheck/discussions/categories/ideas).
  Once I approve the feature there, I open an issue for it, and you claim that issue with `/take`.
  Open a pull request for a feature only once its issue is approved and assigned to you.

## Solve an issue

I add the `help wanted` label to issues where contributions are especially welcome and the
`good first issue` label to tasks suited to new contributors.

Before you start on an issue, check that nobody is assigned to it and that no open pull request
already addresses it. The issue's **Development** section in the sidebar lists the linked pull
requests. Then claim it by commenting `/take` on a line of its own, and wait until you're assigned
before you open a pull request. If the issue has the `help wanted` or `good first issue` label,
nobody holds it and no open pull request addresses it, a bot assigns it to you right away;
otherwise it replies with the reason. Nobody can take an issue that someone else holds, and you can
hold up to 3 issues at a time (set in the [claim workflow](.github/workflows/claim-issue.yml)). A
new issue keeps the `needs triage` label until I've looked at it, and it can't be claimed before.
For other issues without those labels, leave a comment asking if you can work on it and I'll get
back to you. If you ask in plain words on a labeled issue ("can I take this?"), the bot answers
once and tells you whether `/take` would work.

If you haven't opened a pull request for the issue 14 days after you were assigned (or after your
last comment there), the bot asks in the issue whether you're still working on it. Reply there or
open a pull request, a draft is fine; if neither happens within 7 days of that reminder, the bot
unassigns you so someone else can take the issue. Once you have an open or merged pull request for
the issue, there are no reminders. If your pull request is closed without merging, the 14 days
start again from that day. The [claim reminders workflow](.github/workflows/claim-reminders.yml)
sets both waiting times. If you stop working on an issue, say so in a comment so someone else can
take it.

A contributor's pull request that closes an issue its author doesn't hold, or an issue that another
open pull request already closes, gets a comment and the `claim conflict` label.

## How changes are made

[AGENTS.md](AGENTS.md) and the pages under [docs/agents/](docs/agents/) are the working rules,
for people and coding agents alike. In short:

- Write the failing test first.
- A change in what the tool does, such as a verdict, an option, the report or an error message,
  goes through an OpenSpec change under `openspec/`, archived in the same pull request.
- A choice the code can't explain gets a decision record in `docs/adr/`.
- Restate a standard's rule in your own words and cite the clause. Never copy text from
  ISO 9241-391 or add any standards document; [what must never be committed](docs/agents/never-commit.md)
  has the rules for texts and media.
- Commit messages and pull request titles follow
  [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).

Each pull request from before the repository was published has an entry under its number that
names the commit it became on `main`.

## Run the checks

`ci/run` runs every check CI runs, inside a container, and needs only `podman` or `docker`:

```sh
ci/run
```

CI runs the same checks on Linux, and builds and tests on macOS and Windows as well.
[Local CI and platforms](docs/agents/local-ci.md) has the details, including how to run one
command and how to work without a container.

## Where things are

| You look for | Where |
| --- | --- |
| The working rules, for people and coding agents | [AGENTS.md](AGENTS.md), [docs/agents/](docs/agents/) |
| The words to use | [CONTEXT.md](CONTEXT.md) |
| Every decision and its reason | [docs/adr/](docs/adr/), indexed in [docs/README.md](docs/README.md#decision-records) |
| The specifications | [openspec/](openspec/) |
| The crates and what each does | [The crates](docs/README.md#the-crates) |
| How the Trace Center's test videos are rendered and checked | [Testing](docs/agents/testing.md), [the reference set](docs/reference-set/README.md) |
| How the README's demo is recorded | [docs/demo/README.md](docs/demo/README.md) |
| How a release is made | [Releasing](docs/releasing.md) |

## AI disclosure

AI-assisted contributions are welcome when a person owns the result. Follow the
[AI contribution policy](AI_CONTRIBUTION_POLICY.md) and fill in the `AI assistance (if used)`
section of the pull request template. Tick exactly one of these two:
`No AI assistance beyond short completion, search, formatting, or typo fixes` or
`AI-assisted pull request`.

If AI helped, the collapsed block `AI prompts / session logs` below those two choices is optional,
but it helps the review a lot. Paste into its text block a short trace of the agent session: the
prompts that caused the change, with typos fixed and the meaning kept, the follow-up prompts that
changed the scope, what happened between them, and what the agent checked and what it saw. The
comment in the template lists the parts. You don't have to paste the whole transcript. Leave out
tokens, private links, local paths of your machine, names of private repositories, standards
text and anything else that may not be shared, and say that you left something out. The issue
forms have a box for AI help, an understanding box and an optional field for the prompts.

### Understanding box

`I understand and reviewed the change`, the first item of the review checklist, is your personal
statement, whether or not AI helped. Tick it only after you've read every change in the pull
request and understand what it does. An AI agent may tick it for you only after it asked you
whether you read the changes and understand them, you said yes explicitly in that conversation,
and you told it that it may tick the box. Silence, "looks good", or approving a plan isn't that
yes. Only with all three may the agent tick it; otherwise it asks you to review the change and
tick it yourself.

I don't review, change or merge a pull request until its author has ticked this box. Once it's
ticked, I may push fixes to your branch and merge without asking you to review my changes again,
so please allow edits by maintainers when you open a pull request from a fork.

The same holds for `I understand and reviewed this report` and
`I understand and reviewed this request` in the issue forms. Each is required whenever the AI box
above it is ticked. No check can tell who ticked a box; my review is the check.

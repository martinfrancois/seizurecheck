# Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from what a
standard's text says. seizurecheck gives a pass or a fail against one standard at a time and never
calls a video safe; please keep to those words in issues and pull requests too.

**Coffee on me.** If you've had a pull request merged here and we meet in person, at a conference
or anywhere else, tell me your GitHub handle and I'll buy you a coffee or a drink. It's one per
person, however many pull requests you've made. It's a thank-you, not payment: the project doesn't
pay for contributions or offer bounties.

Please follow the [code of conduct](CODE_OF_CONDUCT.md). If AI helped with a change, follow the
[AI contribution policy](AI_CONTRIBUTION_POLICY.md). For a suspected vulnerability, don't open a
public issue; use the private path in the [security policy](SECURITY.md).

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
  Please don't open a pull request for a feature without an approved issue that is assigned to
  you.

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

## Reporting a wrong verdict

Say which standard, which verdict you expected and why, with the clause of the standard, and
attach the JSON report (`seizurecheck --json report.json <file>`). Attach the video only if its
licence lets you share it. Broadcast footage, clips from streaming services and files of unknown
origin can't enter the repository or its issues; describe them instead, with where the public
finding about them is. Don't embed a flashing video or GIF where it plays without a click.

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
  [Conventional Commits](https://www.conventionalcommits.org/).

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

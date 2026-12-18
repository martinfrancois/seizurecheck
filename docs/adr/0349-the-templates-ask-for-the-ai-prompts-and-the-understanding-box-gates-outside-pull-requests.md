---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois, "implementing coding agent, for moving the understanding box to the review checklist, the list of what the prompts block leaves out, and leaving the enforcing check to an issue"]
consulted: []
informed: [Contributors, Future maintainers and coding agents working on this repository]
---

# The templates ask for the AI prompts, and the understanding box gates outside pull requests

Narrowed by [ADR 0416](0416-an-agent-merges-only-when-martinfrancois-says-so.md): the 80% bar
decides what the agent recommends, and it merges only under the three conditions that record
names.

## Context and Problem Statement

The pull request template had a section `AI assistance (if used)` with two boxes,
`AI-assisted pull request` and `I understand and reviewed the change`. The bug report form had
the same two boxes for a report, and the feature request form had none. Neither template asked
for the prompts behind a change, and no page said who ticks the boxes or what happens to an
outside contributor's pull request whose author left the understanding box empty.

martinfrancois's public repository
[symphony-trello](https://github.com/martin-francois/symphony-trello) asks for more. Its
[pull request template](https://github.com/martin-francois/symphony-trello/blob/e5521d399b92d2984870f36de1d5c745bcaca416/.github/pull_request_template.md)
has a choice `No AI assistance beyond short completion, search, formatting, or typo fixes`, and a
collapsed block `AI prompts / session logs` whose comment lists what helps a reviewer: the prompts
that caused the change, follow-ups that changed the scope, a trace between prompts, the
verification and what was redacted. Its issue forms have a field for the prompts. Its
[default workflow](https://github.com/martin-francois/symphony-trello/blob/e5521d399b92d2984870f36de1d5c745bcaca416/docs/agents/default-workflow.md)
and
[ADR 0132](https://github.com/martin-francois/symphony-trello/blob/e5521d399b92d2984870f36de1d5c745bcaca416/docs/adr/0132-tick-the-understanding-box-on-martinfrancois-pull-requests.md)
record martinfrancois's rules for the boxes: on his own pull requests his agent ticks both, and an
outside contributor's pull request waits until its author ticks the understanding box, then is
reviewed, fixed and merged at 80% confidence, with a thank-you in every comment.

martinfrancois's request of 2026-12-07
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made)):

> The pull request and issue templates are lacking the AI disclosure part of the prompts etc., as
> they are usually useful. Feel free to copy from symphony-trello.

and, when the first reading would have replaced the existing boxes:

> No, the checkbox is already there, but what is missing is the prompts that were used etc.

What do the templates ask for, and which rules go with it?

## Decision Drivers

* A reviewer sees the prompts and the trace that produced a change, as in symphony-trello.
* The boxes this repository already has keep their wording.
* An outside contributor confirms that they understand their change, whether or not AI helped,
  and nobody spends review time before that.
* martinfrancois's pull requests do not wait for him to tick a box.
* Public text holds nothing private: no paths of one machine, no names of private repositories,
  no tokens, nothing [What must never be committed](../agents/never-commit.md) keeps out.
* Commits and pull requests still carry no AI attribution trailer and no "generated with" line
  ([ADR 0039](0039-review-loop-then-agent-merges.md)).

## Considered Options

* Add symphony-trello's prompts parts, keep this repository's boxes, and move the understanding box to the review checklist
* Add symphony-trello's prompts parts and keep the understanding box in the AI section
* Replace this repository's AI section with symphony-trello's as it stands
* Also copy symphony-trello's check that flags and closes a pull request without the disclosure

## Decision Outcome

Chosen option: "Add symphony-trello's prompts parts, keep this repository's boxes, and move the understanding box to the review checklist", because it brings over what martinfrancois found missing in symphony-trello's wording, keeps the boxes he pointed out, and makes the understanding box read as a statement for every pull request, which the gate for outside contributors needs.

What changed:

* `.github/pull_request_template.md`: the AI section gets symphony-trello's choice
  `No AI assistance beyond short completion, search, formatting, or typo fixes` beside
  `AI-assisted pull request`, and its collapsed `AI prompts / session logs` block with the
  guidance comment and an empty text block. The redaction sentence names this repository's
  rules: tokens, private links, local paths, names of private repositories, standards text and
  media without an open licence. `I understand and reviewed the change` moves, unchanged, to the
  first item of the review checklist, with symphony-trello's comment above it on when an agent
  may tick it for its user.
* `.github/ISSUE_TEMPLATE/bug_report.yml`: the AI boxes get symphony-trello's description of the
  understanding confirmation, and the form gets the field `ai-context`,
  `AI prompts / session logs (optional)`.
* `.github/ISSUE_TEMPLATE/feature_request.yml`: the same boxes, worded for a request, and the same
  field.
* `CONTRIBUTING.md` says what the disclosure is for and what a contributor fills in, after
  symphony-trello's "AI Disclosure" and "Understanding box" sections.
* `docs/agents/default-workflow.md` says who ticks the boxes, what an agent puts into the prompts
  block of martinfrancois's pull requests, that the section is the whole disclosure and adds no
  trailer, and how an outside contributor's pull request is handled: untouched until its author
  ticks the box, then a check for malicious content, review, fixes, and a merge at 80%
  confidence, with a thank-you in every comment. `docs/agents/issue-triage.md` says how an agent
  working for martinfrancois fills in an issue form, by his rule: it ticks the AI box
  and leaves the understanding box unticked, without asking him, although the form calls that box
  required once the AI box is ticked: the requirement is meant for reporters from outside.
  symphony-trello's
  [ADR 0144](https://github.com/martin-francois/symphony-trello/blob/e5521d399b92d2984870f36de1d5c745bcaca416/docs/adr/0144-require-the-understanding-box-on-every-pull-request.md)
  has its agents ask for the user's explicit yes instead; this repository does not take that
  part over.

### Consequences

* Good, because a reviewer can read the prompts and the trace behind a change whenever its author
  fills in the block, without asking.
* Good, because an outside contributor who used no AI still meets the understanding box, in the
  checklist they fill in anyway.
* Good, because an outside pull request is handled by the same rules as in martinfrancois's other
  public repository, though without its automated check.
* Bad, because no check enforces the boxes. An outside pull request with the box empty gets no
  message about the box until someone notices it. Pull request review checks who ticked the box, from
  the body as first posted and its edit history.
* Bad, because martinfrancois's prompts become public text, so every agent that fills in the block
  has to leave out what may not be shared.

### Confirmation

`.github/pull_request_template.md` has `I understand and reviewed the change` as the first item of
`## Review checklist`, and the `<details>` block under `## AI assistance (if used)`. Both issue
forms have the `ai-assistance` boxes and the `ai-context` field. `docs/agents/default-workflow.md`
has the sections "The AI part of the pull request template" and "Pull requests from outside
contributors".

## Pros and Cons of the Options

### Add symphony-trello's prompts parts, keep this repository's boxes, and move the understanding box to the review checklist

The prompts block, the no-AI choice and the issue form field come from symphony-trello; the boxes
keep this repository's wording; the understanding box becomes the first review checklist item.

* Good, because martinfrancois's request is met without rewording what he said was already there.
* Good, because the understanding box no longer sits under a heading that says "if used".
* Bad, because the box moved, so a reader who knew the old template finds it elsewhere.

### Add symphony-trello's prompts parts and keep the understanding box in the AI section

The same additions, with the understanding box left as the last line of the AI section.

* Good, because the template changes least.
* Bad, because a contributor who ticks the no-AI choice reads the box under "AI assistance (if
  used)" as not applying, leaves it empty, and their pull request waits at the gate with no reason
  given. symphony-trello moved its box to the checklist for the same reason in its ADR 0144.

### Replace this repository's AI section with symphony-trello's as it stands

Copy the section word for word, with `AI-assisted PR` and `I confirm I understand what the code
does`.

* Good, because the two repositories would match to the letter.
* Bad, because martinfrancois said the boxes are already there and the prompts are what is missing.
* Bad, because symphony-trello's comment carries an emoji, an em dash and phrases this repository's
  writing rules leave out.

### Also copy symphony-trello's check that flags and closes a pull request without the disclosure

symphony-trello runs `pull-request-disclosure.yml` with a script that labels an incomplete pull
request, comments, and closes it after 14 days, beside a metadata script and a CodeRabbit check.

* Good, because an outside contributor would learn at once that the box is missing.
* Bad, because martinfrancois asked for a template change, and the check needs its own decisions: a
  shared workflow in martinfrancois/.github or a copy here, new labels, tests, and which authors
  it skips.
  [The issue for a check that flags a missing disclosure](https://github.com/martinfrancois/seizurecheck/issues/535)
  holds it.

## More Information

The rules on the boxes and on outside pull requests are martinfrancois's standing rules from
2026-10-29 to 2026-10-31, as symphony-trello's ADR 0132 and its default workflow record them. They
match [ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md), which lets an agent act
alone where it is 80% sure what martinfrancois would choose.

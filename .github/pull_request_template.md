## Summary

- What changes:
- Why:
- What does not change:

## Linked issue

<!-- For an existing issue, wait for assignment. Use /take if it is still available. Use "Part of #123" for partial work. For a small fix without an issue, write "None". -->
- Closes #

## Behaviour a user can see

Describe what a user of seizurecheck can observe after this pull request: a verdict, an option, the report, an exit code or a message. If nothing changes, write `None`. A change here needs an archived OpenSpec change in this pull request.

## Bug fix details

For a bug fix, say why it happened and which test now fails without the fix. Otherwise write `N/A`.

## Verification

List the commands you ran and their results. If a check was unavailable, say what stopped it.

<!--
For a performance change, give the base and proposed revisions, input and frame count,
build settings, rule sets, threads and repeat count. Include the commands for both runs,
their elapsed times and the comparison of JSON, HTML and exit codes. Say which work a
timer covers. If you measured one function, label it as such. Estimates need the sample size.
-->

- [ ] The checks this pull request needs passed on the final commit (name them):
- [ ] Narrow checks while developing (name them):
- [ ] `openspec validate <change> --strict`, if there is an OpenSpec change
- [ ] Checks that did not run, and why:

```text

```

## Review checklist

<!--
Tick the first box only if you've read every change in this pull request and understand what it does, whether or not AI helped. A coding agent may tick it for you only after asking whether you read the changes and understand them, getting your explicit yes, and being told it may tick the box. See CONTRIBUTING.md, "Understanding box".
-->

- [ ] I understand and reviewed the change
- [ ] There is an issue for this change and I'm assigned to it, or it is a small fix that needs none. A feature needs an idea approved in Discussions and the issue opened for it.
- [ ] No other open pull request addresses this issue.
- [ ] The test was written first and failed for the expected reason.
- [ ] Each choice the code can't explain has a decision record in `docs/adr/`.
- [ ] Words follow `CONTEXT.md`: a verdict is a pass or a fail against one standard, and no video is called safe.
- [ ] No standards text or extract, and no video or image without an open licence stated next to it.
- [ ] No tokens, private links or local paths of my machine.
- [ ] The pull request title follows Conventional Commits.

## AI assistance (if used)

<!-- AI-assisted pull requests are welcome. Tick the second choice when an AI tool materially helped, otherwise the first. -->

- [ ] No AI assistance beyond short completion, search, formatting, or typo fixes
- [ ] AI-assisted pull request

<!--
One model? Give just the harness and model. Leave the last column empty.
For multiple models, add a row for each and say what it did, including subagent work
and review. Write "unknown" if the tool hides the model. Remove the table if no AI helped.
-->

| Harness (app, CLI or extension) | Model and version if shown | What it did (multiple models only) |
| --- | --- | --- |
| | | |

<!--
Fill this in only if an AI agent files the PR. Human submitters can ignore this comment,
even if AI helped. Filing agent: replace this comment without asking the author. Give your
own two estimates from 0 to 100 and one short reason for each. Mention any missing checks.
Do not count an estimate as a review or approval.

- Change is valuable: NN%. Explain which problem it solves and the evidence.
- PR quality is sufficient to merge: NN%. Explain the checks, open risks and remaining work.
-->

<details>
<summary>AI prompts / session logs (optional, but super helpful)</summary>

<!--
If AI assistance was used, include a concise sanitized trace that helps reviewers understand the
agent session. Use whatever format is clearest for this pull request. You do not have to include
the full transcript.

Include when relevant:
- The user prompt(s) that caused the substantive changes in this pull request. Fix typos only for
  readability and preserve meaning.
- Follow-up prompts that changed scope, constraints, or implementation.
- A chronological trace of what happened between prompts, including relevant changes, decisions,
  commands, checks, review findings, fixes, limits, and handoff state before the next prompt or
  final handoff.
- Verification evidence: what the agent checked, how it checked it, and what result it observed.
- What was redacted, if anything.

Always redact tokens, private links, local paths of your machine, names of private repositories
and other private details. No standards text: restate a rule in your own words and cite the
clause. No video, image or audio without an open licence stated next to it. Keep this concise
unless a longer trace materially helps review.
-->

```text

```

</details>

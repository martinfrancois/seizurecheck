---
status: accepted
date: 2026-12-12
decision-makers: [martinfrancois]
consulted: []
informed: [Contributors and maintainers]
---

# Ask for the AI harness and model

## Context and Problem Statement

[ADR 0349](0349-the-templates-ask-for-the-ai-prompts-and-the-understanding-box-gates-outside-pull-requests.md)
asks contributors to disclose AI assistance. A tool can offer several
models, and the same model can run in several tools. How does a reviewer
find out which combination helped prepare a contribution?

## Decision Drivers

* Make the answer easy to find without a transcript.
* Accommodate tools that hide the model or switch models during a task.
* Keep the forms usable when no AI helped.

## Considered Options

* Ask for the harness and model in separate fields
* Rely on the optional prompts section

## Decision Outcome

Chosen option: "Ask for the harness and model in separate fields".
The pull request template and both issue forms ask which app, CLI or
extension the contributor used and which model it ran. One model needs only the
two names. For multiple models, describe what each did, including work
by subagents or reviewers. Use "unknown" when the tool hides the model.

### Consequences

Contributors who used no AI can leave both fields out. The personal
review statement and the choice about AI assistance retain their meaning.
Agents that submit a body directly need to read the template first.
[Issue 535](https://github.com/martinfrancois/seizurecheck/issues/535)
tracks automatic reminders separately.

An agent filing a pull request also estimates the value of the change
and its readiness to merge separately. A useful change can still lack
tests. The template keeps these prompts in a comment so a human filing
a PR has no extra fields to complete. Neither estimate grants approval.

### Confirmation

Check the pull request template and both issue forms under `.github/`.
Verify that the fields appear outside the optional prompts section
and that someone who used no AI can still submit either issue form.

## Pros and Cons of the Options

### Ask for the harness and model in separate fields

A reviewer can see who did each task even when a single tool used
different models to write and review a change. The PR template uses
a table and each issue form uses one line per pair.

### Rely on the optional prompts section

Contributors can already include the names in their notes. A reviewer
would have to read the notes to find them, and the notes are optional.

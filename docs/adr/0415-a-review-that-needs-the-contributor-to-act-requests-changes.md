---
status: accepted
date: 2026-12-18
decision-makers: [martinfrancois]
consulted: []
informed: [Maintainers and contributors]
---

# A review that needs the contributor to act requests changes

## Context and Problem Statement

Agents posted reviews of outside pull requests as plain comments with a numbered list of what
was still needed. On 2026-12-18 martinfrancois found that contributors answer a review that requests
changes but not such a comment. How should an agent tell a contributor that their pull request
needs work from them?

## Decision Drivers

* The contributor sees that the pull request waits on them.
* The list of what's needed is in the place they read.

## Considered Options

* Request changes in a review on the current head
* Post a plain comment with the list

## Decision Outcome

Chosen option: "Request changes in a review on the current head", because contributors act on a
review that requests changes, and GitHub then shows the pull request as waiting on them. The list
of what they need to do goes in the review body. A longer comment with the evidence can go next to
it. After the contributor's next push, the agent reviews again under the rules for outside pull
requests.

### Consequences

* Good, because the pull request shows that it waits on the contributor until a later review
  clears the request.
* Bad, because the agent has to review again after each push from the contributor.

### Confirmation

Check the rule in [Pull requests from outside contributors](../agents/default-workflow.md#pull-requests-from-outside-contributors).

## Pros and Cons of the Options

### Request changes in a review on the current head

The agent submits a GitHub review with the "Request changes" event on the pull request's current
head commit, and the review body lists what the contributor needs to do.

* Good, because GitHub marks the pull request as needing changes, and contributors act on it.
* Bad, because the request stays on the pull request until a later review replaces it.

### Post a plain comment with the list

The agent posts an ordinary pull request comment that lists what the contributor needs to do.

* Good, because it needs no later review to clear.
* Bad, because contributors didn't act on such comments.

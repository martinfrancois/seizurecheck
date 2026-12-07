---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent; martinfrancois asked for the test this record rests on"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# OpenSpec's verify step is not used, and the Spec reviewer stays the gate

## Context and Problem Statement

Every pull request is reviewed in rounds by a Standards and a Spec reviewer
(`docs/agents/default-workflow.md`, section 8). The Spec reviewer is a separate Codex run. A median
round takes 555,000 Codex tokens and 115 s. OpenSpec has an optional workflow,
`openspec-verify-change`: the author's own agent checks the code against the change before
archiving. Should verify replace the Spec reviewer, run before it, or reduce its rounds?

## Decision Drivers

* A damaged file must get no verdict, and a failing video must not pass. The review is where a
  change that breaks either is caught.
* Codex tokens are scarce. A round saved is worth having, if it costs no finding.
* One mechanism per concern.

## Considered Options

* Keep the Spec reviewer, and give its brief three more checks
* Replace the Spec reviewer with verify
* Run verify as the author's first pass, before the Codex round
* Fewer Spec rounds when verify reports nothing

## Decision Outcome

Chosen option: "Keep the Spec reviewer, and give its brief three more checks", because verify named
7 of 28 defects the reviewer had found on the same states (95% interval 13% to 43%). It also gave a
clean report on a state where a damaged APNG gets a verdict.

### Consequences

* Good, because the gate that caught all 28 defects stays.
* Good, because the three kinds of finding verify added, which the brief did not ask for, move into
  the brief ([issue 546](https://github.com/martinfrancois/seizurecheck/issues/546)):
  * requirements elsewhere that a change makes untrue;
  * tests that pass without the code path;
  * claims about outside code that its source contradicts.
* Bad, because the rounds keep their Codex cost: 3.13 rounds on average for a pull request with an
  OpenSpec change.

### Confirmation

`openspec/config.yaml` and the OpenSpec profile add no verify workflow, and section 8 of
`docs/agents/default-workflow.md` names the Spec reviewer as the reviewer against the change.
Issue 546 adds the three checks to that section.

## Pros and Cons of the Options

### Keep the Spec reviewer, and give its brief three more checks

The current review, with three checks added to the Spec brief for a pull request with an OpenSpec
change.

* Good, because it found every known defect, including the one that let a damaged file through.
* Good, because with the three checks, one Codex run on the merged version of each of 8 pull
  requests named 3 of the 8 findings that verify had made, that neither reviewer had raised and
  that are still there, and 1 more in part, with 2 false findings in all and never more than 1 in
  a run ([issue 546](https://github.com/martinfrancois/seizurecheck/issues/546)).
* Bad, because those runs still missed 4 of the 8.

### Replace the Spec reviewer with verify

The author runs verify before archiving, and no Spec round follows.

* Good, because a Sonnet run costs about $0.60 and 90 s.
* Bad, because it missed 4 of the 7 code defects found from a spec line, and 332-r3-1.

### Run verify as the author's first pass, before the Codex round

The author runs verify and fixes what it reports, and the Spec rounds follow as now.

* Bad, because it would save about no rounds. A round ends early only when every finding is gone,
  and in none of the 13 rounds rebuilt did verify name all of a round's findings.
* Bad, because it adds a second mechanism for one concern.

### Fewer Spec rounds when verify reports nothing

The author runs verify, and a clean report lowers the round budget of the Spec reviewer.

* Bad, because both Sonnet runs reported nothing on the state that holds 332-r3-1. The rule would
  have shipped that defect.

## More Information

[The OpenSpec research page](../research/openspec-experiments/README.md), section 7, gives the test:

- 21 states of 9 pull requests, 8 of them controls;
- 64 verify runs on Sonnet and Haiku;
- a blind grade by Opus;
- the 28 known defects with what each run named.

Of 27 further findings verify made, 11 had been raised by neither reviewer. None lets a failing
video pass; issues [541](https://github.com/martinfrancois/seizurecheck/issues/541) to
[545](https://github.com/martinfrancois/seizurecheck/issues/545) file them.

The same section gives the follow-up measurement of the three checks.

Look again if OpenSpec's verify gains an adversarial check that builds inputs.

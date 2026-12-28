---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent, on the measurements of the OpenSpec research page; martinfrancois asked for the record"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# OpenSpec stays, and no other spec tool replaces it

## Context and Problem Statement

[ADR 0002](0002-openspec-changes-with-a-decision-review-step.md) adopted OpenSpec on 2026-11-13.
By 2026-12-07 the repository held 17 specs with 435 requirements, and 140 archived changes. The
archive alone was 1.83 MB. [The OpenSpec research page](../research/openspec-experiments/README.md)
measured six problems:

1. duplication in the change folders;
2. MODIFIED blocks that are 68% unchanged copies;
3. archived changes that go stale;
4. implementation detail in half the sampled requirements;
5. review findings about spec wording;
6. no link from a scenario to its test.

OpenSpec 2.3.0 also put the archive merge this project relies on into maintenance mode. Should
the project keep OpenSpec, change to another spec tool, or drop spec tools altogether?

## Decision Drivers

* The specs must give the current rules per standard in one place. Decision records give history,
  and many are narrowed or superseded.
* Something must keep the specs in step with each change.
* A switch must show a benefit on this project. The effort of moving the specs counts for little:
  martinfrancois would take it for a shown benefit.
* Fewer mechanisms to learn and maintain.

## Considered Options

* Keep OpenSpec and use less of it
* No spec tool
* spec-kit
* An executable spec with the `cucumber` crate
* The AI Unified Process (AIUP)
* Another spec tool: Kiro specs, cc-sdd, BMAD or LeanSpec

## Decision Outcome

Chosen option: "Keep OpenSpec and use less of it", because it is the only option that keeps a
checked view of the current rules and allows problems 1, 3, 4 and 5 to be fixed inside it. The
drift check found 16 of 20 requirements matching the code, 4 matching in part, and none drifted. No
other option showed a benefit: dropping the tool loses the current view, five tools help with
none of the six problems, and executable scenarios and AIUP did not meet the thresholds of their
proofs of concept.

### Consequences

* Good, because the specs keep their CLI-checked merge and their strict validation.
* Good, because the costs can be cut inside the tool: fewer change artifacts
  ([issue 547](https://github.com/martinfrancois/seizurecheck/issues/547)), rules for writing
  specs ([issue 548](https://github.com/martinfrancois/seizurecheck/issues/548)), and a split of
  the 165 KB decoding spec ([issue 550](https://github.com/martinfrancois/seizurecheck/issues/550)).
* Bad, because MODIFIED blocks keep restating whole requirements: 4,104 of 6,073 lines were copies.
* Bad, because the archive merge is in maintenance mode upstream. A later OpenSpec release could
  change how changes restate requirements
  ([issue 552](https://github.com/martinfrancois/seizurecheck/issues/552)).

### Confirmation

`ci/npm/package.json` pins `@fission-ai/openspec`, and `ci/check.sh` runs `openspec validate --all
--strict`.

## Pros and Cons of the Options

### Keep OpenSpec and use less of it

The current OpenSpec workflow, with the per-change artifacts cut down and the specs kept to
behaviour.

* Good, because the deltas and the archive merge keep `openspec/specs/` current with every change.
* Neutral, because nothing has to be rewritten. That did not decide.
* Bad, because the per-change prose and the MODIFIED copies stay in part.

### No spec tool

Decision records and tests only, with the specs removed or kept by hand.

* Good, because there would be no OpenSpec text and no MODIFIED copies.
* Bad, because the only view of the current rules per standard goes, or nothing keeps it in step.

### spec-kit

GitHub's spec-kit, 154,271 stars, version 1.4.8 of 2026-12-04.

* Good, because it has a path for bug fixes.
* Bad, because it helps with none of the six problems. It writes a folder per feature that piles
  up, which makes problems 1 and 3 worse, living specs are optional, and no CI validation was
  found.

### An executable spec with the `cucumber` crate

Scenarios as Gherkin files run as tests, 760 stars, version 0.23.0.

* Good, because each scenario would be its own test, which fixes problem 6.
* Bad, because in a one-hour proof of concept on 3 requirements of `itu-r-bt1702`, the scenarios
  caught none of 6 broken rules that the existing tests missed: both caught all 6. The gain is the
  link from a scenario to its test, which a scenario name in each test gives inside OpenSpec
  ([issue 551](https://github.com/martinfrancois/seizurecheck/issues/551)).
* Neutral, because the 1,416 scenarios would need rewriting with a custom harness. That cost did
  not decide.

### The AI Unified Process (AIUP)

Simon Martinelli's method with agent skills (`aiup-core` 3.27.0, 178 stars): one living use case
file per user goal, a spec lint, a review of spec against spec, and a test marker convention.

* Good, because it has no change folders, deltas or archive, which removes problems 1, 2 and 3.
* Bad, because in a one-hour proof of concept on `command-line`, the spec that fits it best, the
  use case form led a reviewer to fewer known defects than OpenSpec (2 against 3.5 of 9), with 9
  false claims against 3. AIUP's own lint and review named 3.5, the same as OpenSpec.
* Bad, because the rule-set, decoding, photometry and analysis specs are not user goals, and its
  decision record rules clash with "Narrowed by" notes.
* Neutral, because the cheaper change it promises for problems 1 to 3 was not measured.
* Neutral, because its test markers and three checks of its review fit inside OpenSpec, and are
  taken there ([issue 551](https://github.com/martinfrancois/seizurecheck/issues/551),
  [issue 546](https://github.com/martinfrancois/seizurecheck/issues/546)).

### Another spec tool: Kiro specs, cc-sdd, BMAD or LeanSpec

Kiro's specs in its own IDE and CLI, cc-sdd (3,798 stars), BMAD (56,305 stars) or LeanSpec (306
stars), each in place of OpenSpec.

* Bad, because none of them helps with the six problems.
* Bad, because Kiro's specs are run by Kiro's own IDE and CLI, and Kiro and BMAD write a folder
  per feature.
* Bad, because cc-sdd does not state living specs and validates through the agent.
* Bad, because LeanSpec has no merged living specs.

## More Information

[The OpenSpec research page](../research/openspec-experiments/README.md) gives every number above
with its method, sections 1 to 4 and 6; section 6 also gives the two proofs of concept, their
thresholds and their results. Stars and versions were read at each project's source on
2026-12-07. One peer-reviewed study (ESEM 2026, 88,052 pull requests) found no supported effect of
specification artifacts on defects.

Look again when OpenSpec settles the future of its archive merge, or when a spec tool shows a
benefit on this project, such as a cheaper change on the specs that are user goals.

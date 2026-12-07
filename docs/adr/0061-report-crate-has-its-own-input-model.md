---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report crate has its own input model, which refuses contradictions

## Context and Problem Statement

The analysis core will produce an `Analysis` result per video
([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)), but its types did not exist when the
report was built. The JSON and the HTML report must show the same facts, and nothing in them may
mislead: a fail without a failure, a span that ends before it starts, or an interpretation a
failure relies on but the rule set does not list would each tell a reader something false. What
does the report crate take as input, and how does it write times, shares and counts?

## Decision Drivers

* The report work should not wait for the core, and should not change when the core's internals
  change.
* Both report forms must show the same facts.
* Equal input must give equal bytes on every platform.
* A report must never contradict itself.

## Considered Options

* An input model of the report's own, checked when a report is built
* The core's `Analysis` type as the input
* An input model of the report's own, unchecked

## Decision Outcome

Chosen option: "An input model of the report's own, checked when a report is built", because it
lets the report be built and tested before the core exists, keeps the JSON contract apart from
the core's internals, and makes a contradictory report impossible to write.

The model and its rules:

- `Report::new` takes the tool version, the input file, the video, the viewing condition and one
  `RuleSetResult` per rule set. It refuses a fail without a failure and a pass with one, a span
  that ends before it starts, an interpretation a failure or warning relies on that its rule set
  does not list, a failure that rests on an interpretation alone but names none, a rule set given
  twice, and an input file name that holds a directory. The
  verdict stays an explicit field, so the reader sees it without counting failures.
- A time is kept as an exact fraction of seconds, the presentation timestamp times the time base,
  and written both as that fraction and in seconds. The fraction is what the analysis compared;
  the seconds are for reading.
- A share is computed by the report from two pixel counts, so the count and the share can't
  disagree. Numbers are written by `serde_json`'s shortest round-trip form, and a whole number
  without a fraction. IEEE 754 division is correctly rounded, so every platform writes the same
  digits.
- The transition count over time is a list of stretches with a constant count above zero, not one
  value per frame. A two-hour video at 30 frames per second has 216,000 frames per rule set, and
  most of them count zero.
- The JSON carries every fact the HTML report shows, so the HTML can be written from the same
  model.

### Consequences

* Good, because the report crate builds and tests with no dependency on `seizurecheck-core`.
* Good, because a mistake in mapping the core's result onto the model shows as an error, not as a
  wrong report.
* Bad, because the command line must map the core's `Analysis` onto this model, field by field.
* Bad, because a new kind of failure or warning in the core needs an enumeration value here too,
  which raises the schema's minor version ([ADR
  0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).

### Confirmation

`cargo test -p seizurecheck-report --test json` holds a test per refusal, the byte-for-byte example
`tests/data/example-report.json`, and the tests for times and numbers.
`crates/seizurecheck-report/Cargo.toml` has no dependency on `seizurecheck-core`.

## Pros and Cons of the Options

### An input model of the report's own, checked when a report is built

Serde types in `seizurecheck-report` that the caller fills, and a constructor that checks them.

* Good, because the contract and the core can change apart.
* Bad, because the mapping is code that someone has to write and test.

### The core's `Analysis` type as the input

The report crate depends on `seizurecheck-core` and serialises its result directly.

* Good, because there is no mapping.
* Bad, because every refactoring of the core would change the public JSON.
* Bad, because the report could not be built before the core's types exist.

### An input model of the report's own, unchecked

The same types with public fields and no constructor check.

* Good, because it is the least code.
* Bad, because a mapping mistake writes a report that contradicts itself, which a reader has no
  way to notice.

## More Information

The shape of the core's result is in `docs/architecture/analysis-model.md`, section "Shape of the
core".

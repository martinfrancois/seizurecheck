---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, announced to martinfrancois on 2026-11-13 and not confirmed on its own"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# seizurecheck sends no telemetry

## Context and Problem Statement

Many tools report usage to their makers. seizurecheck reads video files that may be unreleased or
confidential, at broadcasters and studios, and is often run in CI. Should seizurecheck send any data
about its use?

## Decision Drivers

* Users must be able to run seizurecheck on confidential material with no network contact.
* Behaviour must be the same on every machine, online or offline.
* Release results on the reference set are the published measure of quality, not usage data.

## Considered Options

* No telemetry
* Opt-in telemetry
* Opt-out telemetry

## Decision Outcome

Chosen option: "No telemetry", because nothing about a video or its analysis should leave the
machine, and the project needs no usage data to measure quality.

Origin: agent choice. The summary at 19:19:45 UTC listed "No telemetry in the tool" among four
assumptions, "Say so if any is wrong"; martinfrancois answered "go ahead" (19:24:21 UTC) without
confirming it on its own. This is about seizurecheck itself. OpenSpec's own usage statistics are turned
off by a separate rule in [ADR 0002](0002-openspec-changes-with-a-decision-review-step.md).

### Consequences

* Good, because seizurecheck makes no network connection during analysis.
* Good, because there is no privacy notice or data handling to maintain.
* Bad, because the project does not learn which rule sets or formats people use; issue reports are
  the only signal.

### Confirmation

The analysis and command-line crates have no HTTP client dependency, which `cargo tree` shows; a
dependency that adds one is a review finding. Fetching test material at test time is part of the
test suite, not of the shipped tool.

## Pros and Cons of the Options

### No telemetry

seizurecheck sends nothing about its use or its input anywhere.

* Good, because nothing leaves the machine.
* Bad, because there is no usage data.

### Opt-in telemetry

seizurecheck sends anonymous usage data only after the user turns it on.

* Good, because users who agree help the project.
* Bad, because it adds network code and data handling to a tool that otherwise needs none.

### Opt-out telemetry

seizurecheck sends anonymous usage data unless the user turns it off.

* Good, because it gives the most data.
* Bad, because it sends data from confidential material by default.

## More Information

martinfrancois can reverse this choice; a new record would supersede this one.

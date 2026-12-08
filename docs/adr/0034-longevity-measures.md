---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for the measures, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Measures that keep seizurecheck from decaying with age

## Context and Problem Statement

The Trace Center's PEAT page says PEAT is "breaking in slow motion": its last release is from 2017,
it runs only on Windows, it reads only AVI files, and its screen capture "does not always work".
martinfrancois quoted that phrase
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 2026-11-13 18:01:23 UTC):

> Just to make sure, I want our tool to also be able to handle [typed: "ganlfe"] this aspect as well
> "but it's breaking in slow motion". I don't want it to break in slow motion.

The agent read the phrase as being about PEAT's age, not about slow-motion video (18:04:20 UTC), and
took from it the requirement that seizurecheck must not decay the same way. Slow-motion footage is
covered separately, because the analysis measures real time from frame timestamps. What keeps
seizurecheck working as formats, platforms and dependencies change?

## Decision Drivers

* New video formats should work without changes to seizurecheck.
* Nothing should depend on a proprietary or unmaintained engine.
* A platform breaking should be found by CI, not by users.
* Dependencies should stay current without anyone remembering to update them.

## Considered Options

* FFmpeg decoding, no proprietary engine, full tests on three platforms, automated dependency
  updates
* Rely on maintainers noticing and fixing breakage

## Decision Outcome

Chosen option: "FFmpeg decoding, no proprietary engine, full tests on three platforms, automated
dependency updates", because each measure removes one way PEAT decayed.

- Decoding goes through FFmpeg ([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md)), so new formats
  arrive with FFmpeg updates.
- No proprietary engine anywhere.
- Every change runs the full test set; Linux runs locally on every change, and macOS and Windows run
  on demand until publication and on every pull request after it
  ([ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md)).
- Dependency updates are automated with Renovate ([ADR
  0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md)).

Origin: the goal is martinfrancois's, from the interview message above. The measures are the agent's
proposal from 18:04:20 UTC, "to confirm as we reach each part". They were never put to
martinfrancois as a question; several were later decided on their own (FFmpeg in Q13, the platform
runs in Q18). The rest is an agent choice under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)).

### Consequences

* Good, because a format, platform or dependency problem shows up in CI or an update pull request.
* Bad, because the measures cost ongoing work: update pull requests to review, and three-platform
  runs to start by hand while private.
* Neutral, because longevity also depends on people; the docs are written so a maintainer on another
  machine can take over, as martinfrancois asked at 19:24:21 UTC.

### Confirmation

`renovate.json` configures automated updates. `ci/run` runs the full local check, and the
three-platform matrix is in `.github/workflows/ci.yml`. The dependency list in `deny.toml` admits no
proprietary licence.

## Pros and Cons of the Options

### FFmpeg decoding, no proprietary engine, full tests on three platforms, automated dependency updates

The four measures listed above, each enforced by a build, a test run or an update bot.

* Good, because each measure is checked by a machine.
* Bad, because of the ongoing review work.

### Rely on maintainers noticing and fixing breakage

No standing measures; maintainers fix what users report.

* Good, because it costs nothing now.
* Bad, because it is how PEAT decayed.

## More Information

PEAT's history and status: [existing tools](../research/existing-tools.md).

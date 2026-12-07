---
status: superseded by [ADR 0256](0256-evidence-backed-reference-acceptance.md)
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The bar for making the repository public

Superseded by [ADR 0256](0256-evidence-backed-reference-acceptance.md), which requires evidence-backed reference resolution and retains the other three gates.

Narrowed by [ADR 0297](0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md),
which moves the native three-platform comparison after the visibility switch and before the first release.

## Context and Problem Statement

martinfrancois's brief: "initially private on GitHub, as soon as it works well I'll make it public"
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 17:13:31 UTC). What does
"works well" mean? Facts given (18:37:45 UTC):

- Trace publishes test videos with expected results for five of the six rule sets: 346 definitions
  today.
- Nobody publishes test videos for regular patterns, HDR, the NHK/JBA guideline, or frame rates
  other than 30.
- Real broadcasts with a documented outcome exist, such as the 1997 Pokémon episode and clips named
  in Ofcom rulings. They are copyrighted.
- PEAT is free but Windows-only, limited to AVI, and banned for commercial use. Harding FPA needs a
  paid licence.

## Decision Drivers

* Every rule the tool claims to check needs a test at its threshold.
* Synthetic tests alone can miss a tool that fails on real footage.
* An unfinished tool that issues verdicts on seizure risk should not be public early.
* Identical verdicts on every platform are part of the claim.

## Considered Options

* Every published test passes, plus seizurecheck's own tests for what nobody has published
* Trace test videos only
* The first option plus agreement with Harding FPA or PEAT on a sample

## Decision Outcome

Chosen option: "Every published test passes, plus seizurecheck's own tests for what nobody has
published", because every rule then has a test at its threshold, and real broadcasts guard against a
tool that passes synthetic tests and fails on real footage.

The bar has four parts. The first three are from Q9, the fourth from Q18:

1. seizurecheck matches the expected result on all Trace test videos for the rule sets they cover.
2. seizurecheck's own generated threshold tests cover what nobody has published: regular patterns, HDR,
   the NHK/JBA guideline and frame rates other than 30. Each is built just above or just below a
   threshold.
3. A small set of real broadcasts with a documented outcome gets the expected verdict. Those files
   stay outside the repository ([ADR 0031](0031-reference-set-storage.md)).
4. Linux, macOS and Windows are all green, with identical verdicts on the whole reference set.

Comparison with PEAT or Harding FPA is welcome later and does not block going public.

Origin: interview decisions by martinfrancois, 2026-11-13. Q9
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:38:46 UTC):

> 1

Q18 added part 4 ([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:00:02
UTC):

> 1

Both were the agent's recommendations.

### Consequences

* Good, because the public release comes with evidence for every rule it claims to check.
* Good, because seizurecheck's pattern tests will be the first public ones.
* Bad, because going public waits on pattern, HDR and NHK/JBA work, on a reference set of real
  broadcasts, and on macOS and Windows runs that a private repository cannot run routinely
  ([ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md)).
* Bad, because the known-failed broadcasts stay on the maintainer's storage, so part 3 can only be
  checked where those files are.

### Confirmation

Before the visibility switch, a release candidate's reference-set results show all four parts: the
Trace results per rule set, the generated threshold results, the known-failed broadcast results and
the three platform runs with matching result fingerprints. The maintainer switches the visibility
after reading them.

## Pros and Cons of the Options

### Every published test passes, plus seizurecheck's own tests for what nobody has published

The four-part bar described above: Trace tests, own threshold tests, known real broadcasts and three
green platforms.

* Good, because every rule has threshold evidence.
* Bad, because it is the most work before release.

### Trace test videos only

Go public once seizurecheck matches the expected result on every Trace test video.

* Good, because it is faster to reach.
* Bad, because patterns, HDR and the Japanese guideline, about half of what sets seizurecheck apart from
  IRIS, would go public untested.

### The first option plus agreement with Harding FPA or PEAT on a sample

The four-part bar plus a run of Harding FPA or PEAT on a sample of videos, with seizurecheck agreeing on
each.

* Good, because it is the strongest evidence.
* Bad, because PEAT is Windows-only, AVI only and non-commercial, Harding FPA is paid, and going
  public would wait for the comparison.

## More Information

- An Ofcom bulletin scan during the research covered 142 of 526 broadcast bulletins and found no
  pattern ruling; the rest are candidates for known-failed clips.
- What Trace's test media contain: [Trace test media](../research/trace-test-media.md).
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q9 and Q18.

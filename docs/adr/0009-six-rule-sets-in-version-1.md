---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Verdicts for all six rule sets in version 1, with ISO provisional

Narrowed by [ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md): the ISO rule set follows the published ISO 9241-391:2016,
and its verdicts are no longer provisional.

Narrowed by [ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md): the
option that selects rule sets is `--rule-set`.

## Context and Problem Statement

Six published texts set photosensitive epilepsy limits for video:

| Text | Facts given when the question was asked |
| --- | --- |
| ITU-R BT.1702-3 (11/2023) | International broadcast; free; covers SDR and HDR |
| Ofcom guidance note, Annex 1 | UK broadcast, what Harding certificates are checked against; free; SDR only |
| WCAG Success Criterion 2.3.1 | Web content; free; its area rule uses a 10° field |
| ISO 9241-391:2016 | Paid; flash rules close to Ofcom's, plus an allowance above 65 flashes per second |
| NHK/JBA guideline, 2020 revision | Japanese broadcast; free, Japanese only; its own luminance units and a two-tier rule; no Trace test videos |
| Trace Center 2024 proposal | Not a standard; extends the others to phones, large screens and high frame rates; two working values, 66 ms and 20 ms |

Trace has test videos with expected results for ITU-R, Ofcom, ISO, WCAG and its own proposal, not
for NHK/JBA. ITU-R and Ofcom say red flashes are harmful without defining one; ISO and WCAG 2.2
define it. Which rule sets does version 1 give verdicts for?

## Decision Drivers

* martinfrancois wants the tool to "follow established requirements and standards in the industry"
  and to work with any kind of content (opening brief).
* Every verdict should be checkable against published test material where it exists.
* The ISO text costs money, and martinfrancois offered his own copies instead.
* ITU-R and Ofcom verdicts on red flashes need ISO's red definition.

## Considered Options

* ITU-R, Ofcom and WCAG first, the rest later
* ITU-R, Ofcom, WCAG and ISO first, with the ISO text bought
* All six in version 1, ISO from public sources and the 2014 draft

## Decision Outcome

Chosen option: "All six in version 1, ISO from public sources and the 2014 draft", because
martinfrancois chose it over both of the agent's recommendations.

Origin: interview decision by martinfrancois, Q2, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 17:41:13 UTC):

> I would do all of them in version 1, with ISO being best effort from what we can do from public
> resources. What I could also offer you if it helps is the 2010 version and a 2014 draft

What followed: martinfrancois supplied the German draft E DIN EN ISO 9241-391:2014-04. The file he
offered as the "2010 version" turned out to be ISO 9241-210 (human-centred design), and the draft's
own history shows there is no 2010 edition of Part 391 (agent, 18:04:20 UTC). The ISO text was not
bought.

The six rule sets, in the form the report names them:

- ITU-R BT.1702-3;
- Ofcom guidance note, Annex 1 (Issue Twelve, 18 July 2017);
- WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 ([ADR 0010](0010-current-editions-only-one-wcag-choice.md));
- ISO 9241-391, provisional;
- Trace Center 2024 proposal, labelled a proposal, not a standard;
- NHK/JBA guideline, 2020 revision.

### Consequences

* Good, because users in broadcast, web and Japan all get a verdict against the text they answer to.
* Good, because the red-flash definition ISO and WCAG share serves all six
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).
* Bad, because every ISO verdict is a provisional verdict: built from the 2014 draft and public
  summaries, not checked against the published 2016 text. The report says so. The label can come off
  if someone buys the 2016 edition and checks the rule set against it.
* Bad, because NHK/JBA has no published test videos, so its verdicts rest on seizurecheck's own
  generated threshold tests ([ADR 0019](0019-go-public-bar.md)).
* Bad, because it is more work before version 1 than either recommendation.

### Confirmation

`seizurecheck` with no `--standard` option reports six verdicts
([ADR 0027](0027-command-defaults-exit-codes-and-report.md)). Every ISO verdict carries the provisional label in
the JSON result and the HTML report. Each rule set has its own spec area in `openspec/specs/`.

## Pros and Cons of the Options

### ITU-R, Ofcom and WCAG first, the rest later

The agent's first recommendation (17:23:14 UTC): three free English texts with Trace test videos,
then the Trace proposal, then ISO "once someone buys the text", then NHK/JBA "once the Japanese text
is translated with care".

* Good, because every verdict in version 1 could be checked against Trace's videos.
* Bad, because ITU-R and Ofcom red verdicts would need ISO's red definition, cited only second-hand.

### ITU-R, Ofcom, WCAG and ISO first, with the ISO text bought

The agent's revised recommendation (17:32:33 and 17:40:00 UTC), after reading that ISO's red
definition is what the broadcast standards lack. It needed martinfrancois to buy the ISO document
before the ISO verdict was released.

* Good, because ISO verdicts would cite the published text.
* Bad, because it costs the ISO price and leaves Trace 2024 and NHK/JBA for later.

### All six in version 1, ISO from public sources and the 2014 draft

Every rule set from the start, with ISO built from martinfrancois's 2014 draft and public summaries.

* Good, because the tool covers every published standard and the Trace proposal at once.
* Bad, because ISO verdicts are provisional and NHK/JBA verdicts have no outside test material.

## More Information

- Digests of each text: [ITU-R](../standards/itu-r-bt-1702-3.md),
  [Ofcom](../standards/ofcom-annex-1-2017.md), [WCAG](../standards/wcag-2-3-1.md),
  [ISO](../standards/iso-9241-391-2016.md), [Trace
  2024](../standards/trace-2024-proposal.md), [NHK/JBA](../standards/nhk-jba-2020.md).
- The JBA currency check, which martinfrancois asked for at 18:10:50 UTC ("Also check if there's
  maybe a new version of the Japanese standard to follow",
  [copyedited](../design-interview-2026-11-13.md#how-this-page-was-made)), found the 2020 revision
  current; details in the NHK/JBA digest.
- Why the ISO draft is never quoted: [ADR 0011](0011-standards-texts-stay-out-of-the-repository.md).
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q2.

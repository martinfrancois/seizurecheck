---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The standard's text decides where it disagrees with Harding FPA

## Context and Problem Statement

martinfrancois chose verdicts built to the rigor of a listed device such as Harding FPA
([ADR 0007](0007-definite-verdict-per-standard-and-version.md)). When the agent offered that level it warned that
it "pushes the design toward matching Harding's verdicts on borderline cases, even where Harding and
the standard's text disagree" (17:16:54 UTC). The interview never settled which side wins.

Harding and the texts do disagree in places. Examples: Harding resizes all video to 16:9 and judges
"the most active 25% of the image frame"; its Japan mode follows the 2006 Japanese text without the
2020 HDR rules; it treats Ofcom and ITU-R as one mode in its HD manual. Most of Harding's own
readings are unpublished, so they could not be matched exactly in any case.

When the text of a standard and Harding FPA's behaviour disagree, which does seizurecheck follow?

## Decision Drivers

* Every verdict must trace to a clause of a named standard
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* Interpretations are settled by published sources in a fixed order
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)); a tool maker's published reading is one of them,
  after another standard's number and Trace's test videos.
* Harding publishes only fragments of its method; its current red rule, motion handling and
  thresholds in physical units are unpublished. Its maker's [explanatory notes of
  2004](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf),
  found on 2026-12-23, give a red rule and a limit for motion for the analyser of that time.

## Considered Options

* The standard's text decides; Harding's published readings only fill gaps
* Match Harding FPA's verdicts on borderline cases
* Ignore Harding FPA entirely

## Decision Outcome

Chosen option: "The standard's text decides; Harding's published readings only fill gaps", because
it keeps every verdict traceable to a clause and follows directly from the four-step procedure
martinfrancois chose, in which a tool maker's published reading is used only where the text is
silent.

Origin: agent choice. The coordinating agent made this ruling after the interview, under
martinfrancois's autonomy rule of 2026-11-13 19:24:21 UTC ([ADR
0038](0038-agent-choices-under-the-owners-autonomy-rule.md)), because it is more than 80% sure what
martinfrancois would choose and the choice follows from Q14. It was not put to him. It is
on the list of agent choices reported to him.

### Consequences

* Good, because a verdict never depends on behaviour nobody can read.
* Good, because a difference from a Harding certificate can be explained by citing the clause.
* Bad, because a video may pass in seizurecheck and fail in Harding FPA, or the reverse, on borderline
  cases. Users who need a UK delivery certificate still need a listed device.
* Neutral, because Harding's published readings still settle gaps, for example the scene-change
  reading for the Japanese rule 2 (80% of the image with a 20 IRE transition).

### Confirmation

Every requirement in `openspec/specs/` that restates a rule cites the standard's clause; a
requirement that rests on a Harding reading is an interpretation with its own decision record naming
Harding as the step 1 source. Reviewers reject a requirement that follows Harding where the clause
says otherwise.

## Pros and Cons of the Options

### The standard's text decides; Harding's published readings only fill gaps

The rule text is the authority. Harding's manuals, FAQ and data sheets are a source only where the
text leaves something undefined, in the order of the four-step procedure.

* Good, because verdicts stay traceable and reproducible by anyone with the standard's text.
* Bad, because agreement with Harding on borderline cases is not a goal.

### Match Harding FPA's verdicts on borderline cases

Tune thresholds and methods until seizurecheck's verdicts agree with Harding FPA on material near the
limits.

* Good, because UK users would see fewer disagreements with their certificates.
* Bad, because it needs Harding licences and borderline test material, and Harding's methods are
  unpublished, so agreement would be found by trial.
* Bad, because a verdict could then contradict the clause it cites.

### Ignore Harding FPA entirely

Use only the standards' texts, Trace's material and the science; never use a Harding reading.

* Good, because nothing rests on a commercial vendor.
* Bad, because some gaps have no other published source, for example the Japanese scene-change rule.

## More Information

Harding's published behaviour is collected in [existing tools](../research/existing-tools.md) and
[flash measurement details](../research/flash-measurement-details.md). martinfrancois should confirm
or reverse this ruling; reversing it would mean a new record that supersedes this one.

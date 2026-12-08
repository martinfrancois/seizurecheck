---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for extending the rule to every standards text under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Standards texts stay out of the repository, and the ISO draft is never quoted

## Context and Problem Statement

seizurecheck's rules come from texts with different licences. ITU-R, Ofcom, W3C and JBA publish theirs
free of charge. ISO 9241-391:2016 is sold. martinfrancois supplied a German draft of it (E DIN EN
ISO 9241-391:2014-04) for the work, together with a file that turned out to be ISO 9241-210, a part
on human-centred design with nothing on seizures. The repository will become public. Text extracts
of the PDFs were made during the research.

What from these texts may go into the repository?

## Decision Drivers

* martinfrancois's rule: nothing that may not be shared goes into the repository, in any form. The
  ISO texts may not be shared.
* The repository will be public once the go-public bar is met ([ADR 0019](0019-go-public-bar.md)).
* Every rule must still be traceable to its clause
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* Reviewers and maintainers need the exact boundary wording to check the code.

## Considered Options

* Commit the PDFs or extracts so maintainers have the texts at hand
* No standards PDF or extract in the repository; the ISO draft restated with clause numbers only
* Keep out only the files martinfrancois named, treat the free texts case by case

## Decision Outcome

Chosen option: "No standards PDF or extract in the repository; the ISO draft restated with clause
numbers only", because it keeps out everything martinfrancois may not share for certain and needs no
case-by-case judgement about each document's licence.

What this means in practice:

- No standards PDF, scan or text extract is committed, whatever its licence.
- The ISO draft is never quoted. Docs, specs and code comments restate its rules in their own words
  and cite clause numbers.
- Short quotes from the free ITU-R, Ofcom, W3C and JBA texts are allowed where the exact wording
  matters, for example a boundary such as "20 cd/m2 or more". Each digest in `docs/standards/` says
  where to get the full text.

Origin: the rule that nothing that may not be shared goes into the repository, in any form, is
martinfrancois's. In the interview, at 2026-11-13 18:01:23 UTC, he asked to keep the standards texts
out of the GitHub repository, because they may not be shared
([design interview](../design-interview-2026-11-13.md)). On 2026-11-15 he stated the rule in
general: nothing that may not be shared is added to the repository.

At the time of the interview message that covered the ISO 391 draft and the ISO 9241-210 file.
The Ofcom guidance came later (18:10:00 UTC), after the agent asked for it with a public
ofcom.org.uk address. martinfrancois's rule settles such a case in principle: what counts is whether
a text may be shared, which its licence decides, not who supplied it. Keeping every standards text
and every extract out, whatever its licence, is stricter than his rule and is an agent choice under
martinfrancois's autonomy rule ([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)),
because the wider rule is easy to relax and the narrow one is easy to get wrong. It also needs no
licence judgement per document.

### Consequences

* Good, because nothing martinfrancois may not share can reach a public repository through a commit.
* Good, because the digests in `docs/standards/` give a maintainer the clause numbers and boundary
  wording without the texts themselves.
* Bad, because a maintainer must get each text from its publisher to check a rule, and must buy ISO
  9241-391:2016 to check the ISO rule set ([ADR 0009](0009-six-rule-sets-in-version-1.md) explains why ISO
  verdicts are provisional).
* Bad, because restating the ISO draft risks small shifts in meaning; the digest flags every place
  where the exact wording decides a boundary.

### Confirmation

`.gitignore` lists `*.pdf` to catch the common accident. `docs/agents/never-commit.md` states the
rule for every format and forbids copying ISO 9241-391 passages anywhere, and reviewers check every
docs change for quoted ISO passages. No automated check detects a restated or extracted text, so the
review is the control.

## Pros and Cons of the Options

### Commit the PDFs or extracts so maintainers have the texts at hand

Put the standards PDFs, or text extracts of them, under a `docs/standards/sources/` folder.

* Good, because maintainers would have every text in one place.
* Bad, because it puts files into the repository that martinfrancois may not share, against his rule
  and ISO's copyright.
* Bad, because once the repository is public, the files stay in its history.

### No standards PDF or extract in the repository; the ISO draft restated with clause numbers only

One rule for all texts, plus the stricter rule for the ISO draft.

* Good, because it needs no licence judgement per document.
* Bad, because the free texts must be fetched from their publishers, whose addresses can move (the
  JBA page has moved once already).

### Keep out only the files martinfrancois named, treat the free texts case by case

Keep the ISO files out, and decide for each free text whether its licence allows a copy.

* Good, because free texts could be kept beside the code.
* Bad, because each text needs a licence reading, and the Ofcom case is already ambiguous.

## More Information

The six digests: [ITU-R](../standards/itu-r-bt-1702-3.md),
[Ofcom](../standards/ofcom-annex-1-2017.md), [WCAG](../standards/wcag-2-3-1.md),
[ISO](../standards/iso-9241-391-2016.md), [Trace 2024](../standards/trace-2024-proposal.md),
[NHK/JBA](../standards/nhk-jba-2020.md). The bibliography with publisher addresses is
[sources](../research/sources.md).

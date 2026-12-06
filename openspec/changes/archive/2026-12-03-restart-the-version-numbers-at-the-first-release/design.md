## Context

ADR 0032 makes each analysis version a counter that goes up with any change that could alter a
verdict, and ADR 0060 versions the JSON report. Both counted from the first commits. ADR 0318
removed compatibility with earlier states before the first release and left the restart of these
numbers as a separate decision.

## Goals / Non-Goals

**Goals:** the first release's reports, schema and results file start at 1.0, 1 and 1, and
nothing in the code, the schema or the specs explains a number before that.

**Non-Goals:** rewriting decision records, research notes or archived changes that name the
earlier numbers; ADR 0329 says how to read them.

## Decisions

- One change for all three numbers and the rename, so the real-footage results are recorded once.
- The Trace digests are left as they are: they hold no version, so an unchanged digest beside
  version 1 shows that the restart changes no result.

## Risks / Trade-offs

An open branch that raises a version drops its raise when it is rebased and keeps version 1,
updating only the pinned digests and the recorded results.

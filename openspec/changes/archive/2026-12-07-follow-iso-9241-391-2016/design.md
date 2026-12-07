## Context

`RuleSet` has a `provisional` flag that only ISO set. The CLI summary added ", provisional" to the
verdict, the HTML report printed a note, and the JSON report and its schema carried the field for
every rule set. The pattern rule's clause string, "5.3.1", goes into the pattern failure, the JSON
and HTML reports, the summary, the Trace results file and the ISO digest of the Trace results.

## Goals / Non-Goals

**Goals:** cite the clause numbers of ISO 9241-391:2016 everywhere the report, the specs, the code
and the docs name an ISO clause; remove the provisional flag and everything that shows it; prove
that only the clause, the name and the removed field change what the pinned digests cover.

**Non-Goals:** any change to a limit, a measurement, an interpretation or a verdict; any change to
the Trace proposal's label, which says it is not a standard; the bibliography entries the 2016 text
adds, which go into the research pages separately.

## Decisions

- The field is removed, not kept at false: no other rule set used it, and before the first release
  no compatibility is kept (ADR 0318).
- The name carries the year, "ISO 9241-391:2016", as ITU-R's name carries its revision, and the
  edition says "first edition of 1 February 2016" in the form of the other rule sets.
- The display model for SDR video stays the interpretation `sdr-video-on-the-ofcom-table`. Annex F
  of the 2016 text gives the same table but is informative and says the table can be used, so the
  choice is still a reading.
- Records keep their wording. ADR 0351 holds the map from the draft's numbers to the 2016 numbers,
  and ADR 0009, ADR 0287 and ADR 0333 get a note that names it.

## Risks / Trade-offs

Every report digest of the real footage changes, because each report names the ISO rule set and
held the field. The change is checked against the earlier digest where it can be rebuilt: the
smoke report and the Trace digest, with the earlier words put back, give the earlier digests.

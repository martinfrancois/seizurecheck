# Decision review

## Does this change make a lasting decision?

Yes, one: where the decision-record links of the HTML report point.

## Decision records of this change

- Added docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md: a release archive links
  its tag, every other build links `main`.

The warning's wording needs no record of its own: ADR 0007 and the glossary already say that a
warning changes no verdict and what extended flashing is. This change makes the report say so.

## Records in force that this change relies on

- docs/adr/0007-definite-verdict-per-standard-and-version.md
- docs/adr/0135-release-archives-are-built-by-an-xtask-not-by-dist.md
- docs/adr/0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md

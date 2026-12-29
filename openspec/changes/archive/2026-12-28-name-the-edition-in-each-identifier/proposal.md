# Proposal

## Why

The identifiers of the rule sets name no edition. `itu-r-bt1702` stands for the current one, so the same command would
check against other limits once BT.1702 gets a new edition. A user can be held to one edition by a contract or a law:
Warner Bros. Discovery asks for ITU-R BT.1702-3, and Section 508 in the US points to WCAG 2.0.

## What Changes

- **BREAKING** Each identifier names one edition and never moves to another: `wcag-2-2-sc-2-3-1`, `trace-2024`,
  `iso-9241-391-2016`, `itu-r-bt1702-3`, `ofcom-2017` and `nhk-jba-2020`. The ones without an edition are refused.
- Once a standard has several editions, only the newest runs without `--rule-set`. Today each has one, so nothing changes
  yet.
- The message about an unknown identifier suggests the new one for each old one.
- The short names carry the edition too, such as "Ofcom 2017".
- **BREAKING** `schema_version` is 5.0, because the values of `rule_sets[].id` and `rule_set` changed. No release had 4.1.
- The comparison of a release with the one before finds the rule sets of version 0.7.1 under their new identifiers.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: what an identifier names, and which names the message about an unknown one recognises.
- `iso-9241-391`: the name in the summary.
- `report`: the schema version, the identifiers and the short names.
- `release-reference-results`: a preceding release without editions in its identifiers.

## Impact

Every command and program that names one of the six old identifiers has to change once. No verdict, count or time changes,
and no analysis version goes up.

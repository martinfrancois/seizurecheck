## ADDED Requirements

### Requirement: Zero MPEG-2 macroblock quantiser updates are damage

The decoder SHALL end with a Damaged error when an MPEG-2 macroblock updates its
quantiser scale code to zero. This applies to intra macroblocks, P macroblocks
with implicit zero motion and P macroblocks with explicit motion. H.262, February
2000, sections 6.2.5, 6.3.16, 6.3.17 and 7.4.2.2, Table 7-6, define the update
and forbid zero. The command SHALL return exit 2 without a verdict or a fresh
JSON or HTML report.

#### Scenario: Each macroblock quantiser-update branch receives zero

- **WHEN** the first macroblock of a tiny MPEG-2 picture updates the code to zero
  in any of the three branches
- **THEN** the public decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: Nonzero controls remain readable

- **WHEN** the otherwise identical three-picture streams use quantiser code 2
- **THEN** all three frames decode with the pinned samples

# Proposal

## Why

WCAG results name the retained red duration limit but do not explain how the detector selects
opposing colour changes. Issue 181 remains unresolved for red. A passing result needs to state
which paths the current implementation omits.

## What Changes

Expand the existing WCAG red interpretation's report text to disclose its saturation-based
direction, retained borrowed duration and unevaluated duration-independent alternative.
Record the competing trajectory designs and counterexamples in ADR 0252.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `wcag-2-3-1`: disclose the retained red trajectory restrictions on passing and failing results.

## Impact

Only WCAG interpretation metadata and its public Analyzer regression change. The CLI already
copies this metadata into JSON and HTML. Detection, interpretation identifiers, result digests
and analysis versions stay unchanged. Other standards retain their existing interpretation.

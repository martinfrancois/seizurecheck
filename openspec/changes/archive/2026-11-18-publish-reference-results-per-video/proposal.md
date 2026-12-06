# Proposal

## Why

A release's Trace digests show whether results changed for a rule set. Readers need the verdict
for each video to identify what changed between releases. The real-footage recordings and the
expectations that the synthetic pattern and documented-case tests enforce are available in the
repository. [Issue 45](https://github.com/martinfrancois/seizurecheck/issues/45)

## What changes

- Publish per-video Trace verdicts and failure summaries alongside the existing digests.
- Include the real-footage recordings and the checked expectations of the synthetic pattern tests
  and documented-case rebuilds.
- Compare the same videos and rule sets with the preceding release when it has per-video results.

## Capabilities

### New capabilities

- `release-reference-results`: the inputs, contents and comparison of `reference-results.json`.

### Modified capabilities

None.

## Impact

The release task and the Trace result test share a checked-in per-video result file. The release
workflow invokes the same command with the same arguments.

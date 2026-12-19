# Design

## Context

The summary already links the guide through `seizurecheck_report::reading_the_output_url()`.
The archive builder sets the release tag for that function and fills in `{tag}` in the README.

## Goals / Non-Goals

Help and the README should lead to the same guide as the summary. The guides and the wording
of the rule sets stay as they are.

## Decisions

Call the summary's URL function just before the final FFmpeg notice. Give the URL its own
line so readers can copy it. Use the README's existing tag placeholder for both links.

## Risks / Trade-offs

A development build links `main`, which changes over time. The archive smoke test checks the
unpacked README and the program's help for the release tag on each platform.

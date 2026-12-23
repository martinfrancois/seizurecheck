# Proposal

## Why

[Issue 465](https://github.com/martinfrancois/seizurecheck/issues/465): when the system starts no
threads, the message does not say why, so a process limit looks like any other cause. The errors of the
libraries give some causes twice in a chain, and one not at all. The analysis counts a refused frame from 0
in its messages, where the decoder counts from 1.

## What Changes

- The message for threads that did not start gives the operating system's reason.
- A refused frame is counted from 1 in the messages of the analysis, as in those of the decoder.
- An error of the libraries leaves its cause to `source()`, and the command writes the whole chain. The
  message for a decoded picture that the analysis can't take names the picture first and then the cause.
- No verdict and no report changes, so no analysis version rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: what the errors for refused input and for threads that did not start say.

## Impact

`AnalysisError` is no longer `Copy`, and `AnalysisError::ThreadsNotStarted` has the field `reason`. The
`Display` of `AnalysisError::Format`, `DecodeError::Frame` and `PresentationError::Frame` no longer
holds the cause.

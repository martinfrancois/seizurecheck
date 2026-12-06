# Proposal

## Why

[Issue 281](https://github.com/martinfrancois/seizurecheck/issues/281) reproduces four pattern Fail
verdicts becoming four Pass verdicts when duplicate frames are inserted into the same displayed
pictures. Following-frame expiry treats a long timestamp gap as extra motion lifetime.

## What Changes

- Complete current-frame motion observations before reading their marks for classification.
- Age turn evidence from its observation timestamp, retaining the existing durations.
- Qualify duplicate-frame, expiry-boundary, stopped-motion and finite-range behavior.
- Raise the four pattern analysis versions and preserve original reference expectations.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: current-frame observation consumption and timestamp-based turn expiry.

## Impact

Core motion reading and generated timing tests change. ADR 0274 narrows the following-frame
interpretation in ADRs 0167 and 0269. No public API, dependency, threshold or support geometry changes.

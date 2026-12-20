## Why

A reader who gets `nut: read_timestamp failed.` cannot tell what part of the recording to check.
Several other errors quote the decoder without explaining what it failed to read.

## What Changes

Explain the file or operation that failed, keep the original diagnostic and tell the reader
what to check. Do not infer how the file was made from an ambiguous error.

## Capabilities

### Modified Capabilities

- `decoding` explains refusals without losing the original diagnostic.

## Impact

Error messages change. The same files get verdicts and the command keeps its exit codes.

Library callers that handle errors while reading stream details, reading codec settings
or starting the decoder should match `DecodeError::OpenStep` alongside `DecodeError::Open`.

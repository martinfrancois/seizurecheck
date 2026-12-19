## Why

When the command hashes a file, Linux charges the pages it reads to the process's control
group. The command counts those cached pages against the analysis even when Linux can reuse
them. In #541, adding padding to a passing video causes a refusal.

## What changes

Read the system's memory allowance once before hashing the input. Reuse that figure when
decoding or analysis retries. Keep the explicit allowance from `--memory-mb`.

## Capabilities

### Modified Capabilities

- `command-line` measures the available memory before reading the video.

## Impact

A run that fits in a limited group starts even when the input fills the group's page cache.
The estimate and the rule sets do not change.

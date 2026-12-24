# Proposal

## Why

The library that checks a file told its caller to use options of the command, such as `--memory`, and its name said
command too. A front end has no such options. From version 1.0.0 the name is promised.

## What Changes

- The library is called `seizurecheck`. The package keeps its name.
- A reason for no verdict names the setting, and the command adds its options and its own name.
- The advice for a cut with ambiguous frame times names a time range and no option.
- No verdict changes, so no analysis version rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: who names an option in a reason for no verdict.
- `decoding`: the words of the advice for ambiguous frame times.

## Impact

The library, the messages of the command for ambiguous frame times and for a time range counted in frames, and the
records of the library.

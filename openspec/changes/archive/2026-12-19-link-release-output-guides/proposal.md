# Proposal

## Why

Someone with a release archive can look up the options before running a check, but has to find
the guide to reading the results elsewhere. [Issue 416](https://github.com/martinfrancois/seizurecheck/issues/416)
asks for links to the guides that match the downloaded program.

## What Changes

- Link the guide to reading the output from the end of the help and from the archive README.
- Link the list of what a pass does not cover from the same README.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line` adds the guide link to the help.
- `release-archive` requires both links in the archive README at the release tag.

## Impact

The change affects the command's help, the archive README and the release checks.

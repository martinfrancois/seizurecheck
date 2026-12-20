## Why

The command refuses the shortcuts people use to find help. A typo gives no way to find
the intended option and long lines break in the middle of words on a terminal.

## What changes

Accept `-h` and `-V` alone, wrap help on terminals, suggest similar options and point
argument errors to `--help`.

## Capabilities

### Modified capabilities

- `command-line` covers help, version output and argument errors.

## Impact

Enable clap's suggestions and help wrapping. Keep exit codes for invalid calls.

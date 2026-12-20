## Approach

Keep the explicit checks for a single flag. Register both short names with clap so
a flag next to a file still refuses the check. Use clap's suggestions and wrapping,
with wrapping disabled when standard output goes to a pipe or file. Keep a URL on one
line so a reader can copy the whole address even in a narrow terminal.

Use the same prefix and hint for both sources of argument errors. Escape control
characters in quoted arguments before adding the hint.

## Verification

Compare the short and long forms and capture terminal help at several widths.
Check argument errors, a redirected help listing and a normal file check.

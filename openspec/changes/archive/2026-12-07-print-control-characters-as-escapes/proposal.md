## Why

The command prints file names, arguments and FFmpeg's messages to standard error as it gets
them. Each can hold control characters: a file name may hold any byte but the slash and zero on
Linux and macOS, and FFmpeg formats its messages without removing control characters, some of
them with text read from the file. A terminal acts on such a character instead of showing it. It
can erase the line, move the cursor, set the window title or hide the text that follows, so what
the user reads can differ from what the command printed. The JSON report names the file, and
`serde_json` escapes only the control characters below U+0020, so `--json -` can print U+007F to
U+009F as they are.

## What Changes

- The reason for no verdict, a refusal of the arguments and the progress line show each control
  character as its escape, such as `\u{1b}` for the escape character and `\r` for the carriage
  return.
- When an argument holds a control character, clap's refusal is printed on one line with every
  control character escaped, so a line feed in an argument does not start a line of its own.
- The JSON report writes U+007F to U+009F as `\u` escapes too.
- The summary is unchanged: it quotes no file name and no FFmpeg message.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: two new requirements, that messages show control characters as escapes and
  that standard output holds no control character from the file.

## Impact

`crates/seizurecheck-cli/src/terminal.rs` (new), `arguments.rs`, `no_verdict.rs`, `progress.rs`,
`run.rs` and `main.rs`; `pretty_json` in `crates/seizurecheck-report/src/lib.rs`; tests in those
modules and in `crates/seizurecheck-cli/tests/cli.rs`; ADR 0335.

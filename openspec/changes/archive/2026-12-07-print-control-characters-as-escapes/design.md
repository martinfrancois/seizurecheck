## Context

The command writes text that can quote its input to standard error in three places: the reason
for no verdict
(`NoVerdict`'s text, written by `run::main`), a refusal of the arguments (text from clap or from
`arguments.rs`), and the progress line (`progress.rs`). The reason quotes the file name with
`Path::display` and the decoder's message as it is. The decoder's log callback formats FFmpeg's
lines with `av_log_format_line2`, which copies control characters; FFmpeg replaces them only in
its own default callback, which seizurecheck does not use. On standard output, the summary holds
only text the command writes, and the JSON report holds the file name, escaped by `serde_json`
below U+0020 only.

## Goals / Non-Goals

**Goals:** no control character from a file name, an argument or an FFmpeg message reaches the
terminal; the text stays readable.

**Non-Goals:** characters a terminal shows as text, such as right-to-left marks; the HTML report,
which a browser shows; the decoder library, whose messages are for callers that print them their
own way; the developer tools under `xtask` and the examples.

## Decisions

- `terminal::line` writes each `char::is_control` character with `char::escape_default`, the
  line feed too.
- `NoVerdict`'s `Display` applies `line` to the whole message, so a line feed inside a file name
  or a reason does not start a line either. The command builds the message, and it holds no line
  feed of its own.
- `arguments::refused` applies `line` to its message, which can quote an argument.
- clap quotes an argument in text of several lines. When an argument holds a control
  character, `clap_refusal` passes clap's refusal without its final line feed through `line`, so
  it prints on one line with the line feeds within it as `\n`. Parsing again with escaped arguments was tried and
  dropped: clap reads an escaped `-\t` as two short options and names the wrong one.
- The progress line goes through `line` in `Progress::show`. `Progress` takes its terminal as a
  writer, so a test reads what it writes.
- `pretty_json` in the report crate writes U+007F to U+009F as `\u` escapes, and returns the
  text as `serde_json` wrote it, with the final line feed, when it holds none. Outside strings JSON holds only ASCII, so each
  of these characters is in a string, where the escape stands for the same character.

## Risks / Trade-offs

A file name that holds a backslash followed by `u{1b}` prints the same as one that holds the
escape character. A name that is not UTF-8 is printed with U+FFFD in place of its invalid bytes,
as before.

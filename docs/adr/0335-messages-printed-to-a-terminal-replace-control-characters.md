---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Messages printed to a terminal replace control characters

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the line labelled "Report" gives the path of the HTML
report, escaped the same way, and keeps its spaces as they are.

Narrowed by [ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md): the summary's last line gives the path of the HTML report, with
each control character written as its escape by `terminal::line`.

## Context and Problem Statement

The command prints the reason for no verdict, the refusal of an argument and a progress line on
standard error. Three of their parts come from outside the command: the file name, the arguments,
and the messages of FFmpeg, which the decoder's log callback formats with
`av_log_format_line2`. That function copies control characters. FFmpeg replaces them only in its
own default callback (`sanitize` in `libavutil/log.c`), which seizurecheck replaces with its own.
Some FFmpeg messages quote text read from the file. A file name may hold any byte but the slash
and zero on Linux and macOS.

A terminal acts on a control character. An escape sequence can erase the line, move the cursor,
set the window title or hide the text that follows, so the user can read something other than
what the command printed. Where in the code, and in which form, does the command make such characters harmless?

## Decision Drivers

* Nothing from a file name, an argument or a file's contents reaches the terminal as a control
  character.
* The user can still read the text, and the file name in a message can still be matched with the
  file.
* One function decides which characters are escaped and how.
* The decoder library stays as it is: its messages are for callers that print them their own way.

## Considered Options

* Escape at the command, `char::escape_default` for each control character
* Replace control bytes in the decoder's log callback, as FFmpeg's `sanitize` does
* Render clap's refusal again from escaped arguments
* Replace each control character with a question mark at the command
* Escape only when standard error is a terminal

## Decision Outcome

Chosen option: "Escape at the command, `char::escape_default` for each control character",
because it covers the file name and the arguments as well as FFmpeg's text, at the three places
where the command writes text that can quote its input to standard error, and the escapes keep
every character readable. The other two messages on standard error, a failed write to standard
output and the note after a panic, quote no input.

`crates/seizurecheck-cli/src/terminal.rs` has `line`, which writes each character of Unicode's
category Cc (`char::is_control`, which includes U+007F and the C1 range U+0080 to U+009F) as its
escape, the line feed too. `NoVerdict`'s `Display`, the command's own refusals of arguments and
the progress line use it, so a line feed inside a file name does not start a line either. clap
quotes an argument in text of several lines, where a line feed of the argument could not be told
from clap's own. When an argument holds a control character, clap's refusal without its final
line feed goes through `line` and prints on one line; otherwise it prints as clap writes it.

The summary on standard output is left as it is. It holds only text the command writes, and its
colours are escape sequences of its own. The JSON report names the file. `serde_json` escapes the
control characters below U+0020, and the report crate's `pretty_json` writes U+007F to U+009F as
`\u` escapes too, so `--json -` on a terminal is covered as well. The HTML report is for a
browser and escapes markup.

### Consequences

* Good, because a file can no longer change what the terminal shows of a message.
* Good, because the decoder crate and its log callback stay unchanged.
* Bad, because a name that holds a backslash followed by `u{1b}` prints the same as one that
  holds the escape character.

### Confirmation

The tests `control_characters_print_as_their_escapes` (`terminal.rs`),
`a_reason_and_a_file_name_with_control_characters_print_as_escapes` (`no_verdict.rs`),
`a_file_name_with_control_characters_reaches_the_terminal_as_escapes` (`progress.rs`),
`every_control_character_in_a_string_is_written_as_an_escape` (report crate), and
`control_characters_in_a_file_name_print_as_escapes`,
`control_characters_in_a_refused_rule_set_print_as_escapes`,
`control_characters_in_an_unknown_option_print_as_escapes` and
`a_video_whose_name_holds_control_characters_is_checked_and_reported_without_them`
(`tests/cli.rs`). A new message that quotes a file name, an argument or a decoder message goes
through `terminal::line`.

## Pros and Cons of the Options

### Escape at the command, `char::escape_default` for each control character

The command passes the reason for no verdict, its own refusals, clap's refusals of arguments
that hold control characters, and the progress line through one function that writes each control character as `\u{..}`, or as `\t`, `\r` and `\n` for those
three.

* Good, because the file name and the arguments are covered too, not only FFmpeg's text.
* Good, because the escape shows which character was there.
* Neutral, because Rust's standard library gives the form, with no new dependency.

### Render clap's refusal again from escaped arguments

On a refusal of clap, parse the arguments again with each control character escaped, and print
the refusal of that second parse, so clap's own line breaks stay.

* Good, because clap's layout of several lines stays.
* Bad, because the second parse reads other arguments: clap reads an escaped `-\t` as the two
  short options `-\` and `-t` and names the wrong one, and an argument that is not UTF-8 turns
  into one that is. It was tried in this change and dropped for clap's text on one line.

### Replace control bytes in the decoder's log callback, as FFmpeg's `sanitize` does

The log callback replaces each byte below 0x20 but the tab, line feed, vertical tab, form feed,
carriage return and backspace with `?` before it keeps the message.

* Good, because it matches what FFmpeg's own tools print.
* Bad, because it keeps the carriage return, which returns to the start of the line and lets
  later text cover the start of the message.
* Bad, because the file name and the arguments are printed elsewhere and stay uncovered.
* Bad, because it changes what the library returns to every caller.

### Replace each control character with a question mark at the command

The same place as the chosen option, with `?` in place of each control character.

* Good, because the output is short.
* Bad, because a reader cannot tell which character was there, or a question mark in the name
  from a replaced character.

### Escape only when standard error is a terminal

The command escapes only when `is_terminal` says standard error is one.

* Good, because a log file keeps the bytes as they were.
* Bad, because a log file or a pipe is often shown on a terminal later, with `cat` or `less -R`,
  and the same characters act there.

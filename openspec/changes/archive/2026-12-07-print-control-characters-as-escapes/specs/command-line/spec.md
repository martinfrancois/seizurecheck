## ADDED Requirements

### Requirement: Messages show control characters as escapes

The reason for no verdict, a refusal of the arguments and the progress line on standard error
SHALL show each control character (Unicode category Cc) that a file name, an argument or a
decoder message holds as its escape, such as `\u{1b}`, `\r` or `\n`. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`.

#### Scenario: A missing file whose name holds control characters

- **WHEN** a user on Unix checks a file that does not exist, whose name holds a line feed at
  each end, the escape character, the bell, a carriage return, U+009B and U+007F
- **THEN** the exit code is 2
- **AND** standard error is the one line a missing file gets, with the name's control characters
  shown as `\n`, `\u{1b}`, `\u{7}`, `\r`, `\u{9b}` and `\u{7f}`

#### Scenario: A refused argument with control characters

- **WHEN** a user gives `--standard` an identifier that holds control characters, or an option
  of that name
- **THEN** the exit code is 2
- **AND** standard error quotes the argument with each control character shown as its escape
- **AND** a refusal of clap, which spans several lines, is printed on one line with the line
  feeds within it shown as `\n`

#### Scenario: A quoted FFmpeg message with control characters

- **WHEN** a run ends without a verdict for a reason that holds control characters
- **THEN** standard error shows each of them as its escape and the rest of the reason as it is

### Requirement: Standard output holds no control character from the file

The summary SHALL quote no file name. The JSON report SHALL write each control character inside a
string as a JSON escape, U+007F to U+009F included. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`.

#### Scenario: A video whose name holds control characters

- **WHEN** a user on Unix checks a video that fails a selected rule set, under a UTF-8 name
  that holds control characters
- **THEN** the exit code is 1
- **AND** the summary is the one the same video gets under a plain name
- **AND** the JSON report on standard output holds no control character but line feeds and
  gives the file's name

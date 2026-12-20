## ADDED Requirements

### Requirement: The video path must lead to a regular file

The command SHALL follow links to check the input file type. If the path leads to anything
other than a regular file, the command SHALL refuse it before opening it, exit with code 2,
print nothing to standard output and write no report. Standard error SHALL name the path,
explain why a pipe cannot supply the video and tell the user to save the video to a file.

#### Scenario: A pipe on standard input

- **WHEN** a user runs `cat video.mp4 | seizurecheck /dev/stdin` on Linux
- **THEN** the command refuses the pipe without reading any bytes, with exit code 2

#### Scenario: A named pipe without a writer

- **WHEN** a user checks a named pipe and no process has opened it for writing
- **THEN** the command refuses the pipe without waiting for a writer, with exit code 2

#### Scenario: A regular file on standard input

- **WHEN** a user runs `seizurecheck /dev/stdin < video.mp4` on Linux
- **THEN** the verdicts and exit code match those of `seizurecheck video.mp4`

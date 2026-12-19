# Tasks

## 1. Check the video path

- [x] 1.1 Test a pipe on standard input, a named pipe without a writer and a redirected regular file through the command. Reproduce the refusal failures.
- [x] 1.2 Check the file type before opening the video and explain how to check a video from a pipe.
- [x] 1.3 Document the regular file requirement with the other reasons for exit code 2.

## 2. Verify

- [x] 2.1 Run the affected command tests.
- [x] 2.2 Run `openspec validate require-regular-video-input --strict`.

## Workflow follow-up

Archive the change in this pull request, then run `ci/run`.

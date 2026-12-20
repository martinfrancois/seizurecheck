# Tasks

## 1. Explain the two refusals

- [x] 1.1 Test the message on the generated Matroska file with a repeated time and on
  frames out of order at an edit boundary. Confirm that the command omits the advice.
- [x] 1.2 Give both errors the same advice while keeping the reason and position.
- [x] 1.3 Explain both remedies in the guide to the output.

## 2. Verify the change

- [x] 2.1 Run the command and decoder tests for repeated times, times that step back and
  frames out of order at an edit.
- [x] 2.2 Run `openspec validate explain-stream-copy-frame-times --strict`.

## Workflow follow-up

After focused verification, archive the change in this pull request and run `ci/run` on
the archived tree.

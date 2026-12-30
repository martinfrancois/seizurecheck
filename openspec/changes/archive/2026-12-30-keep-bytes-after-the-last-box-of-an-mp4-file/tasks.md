# Tasks

## 1. Test and implement

- [x] 1.1 Generate a file with an edit list and zero bytes or text after its last box, a fragmented one with text
  there, and files cut before and in the last picture and in the sound, with and without an edit list.
- [x] 1.2 End the search for fragments at a malformed box when the movie box holds no `mvex` box.
- [x] 1.3 Refuse a file without fragments whose `mdat` box does not fit.
- [x] 1.4 Record the decision and update the limits page.

## 2. Verify

- [x] 2.1 Run the tests of the decoder and the command.
- [x] 2.2 Validate and archive the change.

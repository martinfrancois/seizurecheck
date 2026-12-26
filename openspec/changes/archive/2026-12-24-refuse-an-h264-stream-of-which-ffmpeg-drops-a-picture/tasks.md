# Tasks

## 1. Test and implement

- [x] 1.1 Write streams whose pictures are further out of order than before, with the right number, with one
  too small and with none, and streams whose order count starts again, and see their tests fail.
- [x] 1.2 Hold back what the level allows where the stream states no number.
- [x] 1.3 End the decoding where FFmpeg drops a picture, and where it can misplace one.
- [x] 1.4 Do the same for a picture that comes 16 or more places late and for frame numbers that skip the 0
  they start again from.
- [x] 1.5 Do the same where the second field of a frame starts the order count again, and where the slice header
  cannot be read.
- [x] 1.6 Take a second field with the number 0 only after a first one that starts the order count again.

## 2. Verify

- [x] 2.1 Compare the frames of random streams with the order they were written in.
- [x] 2.2 Record the decision, update the documentation, and validate and archive the change.

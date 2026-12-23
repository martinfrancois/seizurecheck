# Tasks

## 1. Test and implement

- [x] 1.1 Write fixtures of JPEG 2000 in MXF as Y'CbCr 4:2:2 and 4:4:4 and R'G'B' in both ranges, two
  that flash, one with two fields in a packet, and two composition playlists, and see the tests fail.
- [x] 1.2 Read the descriptors, and take the samples and the range from them.
- [x] 1.3 Refuse a picture for each field, pictures the file does not describe and samples of another
  scale than their format.
- [x] 1.4 Name a composition playlist and what to check instead.

## 2. Verify

- [x] 2.1 Check the start of a published IMF track and a published composition playlist by hand.
- [x] 2.2 Record the decisions, update the documentation, and validate and archive the change.

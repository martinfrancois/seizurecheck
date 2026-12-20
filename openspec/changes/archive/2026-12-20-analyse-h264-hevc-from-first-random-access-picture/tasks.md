## 1. Decoder

- [x] 1.1 Cut H.264 and HEVC streams with open and closed groups inside a group and at the start of
  the next, and check the frames FFmpeg's command line decodes from them.
- [x] 1.2 Leave out the packets before the first random access picture, and refuse a stream without
  one and one in a track whose edit list shows media from before it.
- [x] 1.3 Forgive the read-ahead errors about missing parameter sets at the opening and the H.264
  reference messages from before the start, on one thread only.
- [x] 1.5 Check the packets left out against an AVI index, take a new configuration in a packet's
  side data, and let the field pass expect no leading picture.
- [x] 1.6 Require the exact match flag of a recovery point, stop holding a set that a packet left
  out changes, read a configuration record in a packet, and keep an HEVC picture set number of 64
  or more an error.
- [x] 1.7 Doubt the sets that only a configuration with start codes carried and those the decoder
  took with another form of the set they name, refuse a picture after an inside start that names a
  set the decoder may hold in another form, and note the packets left out from the opening on.
- [x] 1.8 Forgive that a slice lists more references than there are pictures since the start.
- [x] 1.9 Stop forgiving once the stream can hold no picture from before the start or a field is
  missing, forgive the same messages while FFmpeg reads ahead, and count no leading picture that
  comes after a picture shown later.
- [x] 1.4 Count the packets and the leading pictures left out.

## 2. Reports

- [x] 2.1 List both as interpretations, and give the length of the start left out in the summary,
  the HTML report and the JSON report.
- [x] 2.2 Record the choice, the terms and the limits page row, and validate the specifications.
- [x] 2.3 Count the container's timecode on over the pictures left out.

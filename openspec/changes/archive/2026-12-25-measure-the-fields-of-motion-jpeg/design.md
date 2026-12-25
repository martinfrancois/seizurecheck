# Design

FFmpeg weaves the fields and does not mark the frame. The decoder of seizurecheck reads the rows of the first picture in
each packet and holds them against the rows of the frame that comes back. A frame that is
higher holds two fields. FFmpeg's rule for the rows of the field coded first gives the field order. A comment
in a picture can change that rule, so the packets are read for comments too.

The AVI and the MP4/MOV clocks of the field model stay as they are and admit the codec.

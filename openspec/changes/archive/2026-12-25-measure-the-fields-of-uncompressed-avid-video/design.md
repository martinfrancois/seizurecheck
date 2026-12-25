# Design

The configuration of the stream says whether a picture stores two fields and which rows the first one fills. It is the
same for the whole file, so it is read once, when the file opens, and by FFmpeg's rules. Each frame then gets the field
order that was read, as a Motion JPEG frame gets the one of its packet.

The AVI and the MP4/MOV clocks of the field model stay as they are and admit the codecs.

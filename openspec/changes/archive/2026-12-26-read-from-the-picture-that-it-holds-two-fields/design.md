# Design

The decoder of each of these codecs returns the frame of a packet before the next packet is sent. The header is
therefore read from the packet and kept until its frame comes, as for Motion JPEG.

A frame whose order nothing states is given the bottom field first inside the program, which is what FFmpeg's flags say
of it. A note goes with it, and the report turns the two into the scan `interlaced`. No measurement uses the order,
because the field model does not admit these codecs.

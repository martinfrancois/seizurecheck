# Design

seizurecheck reads the picture descriptors of every MXF file already, for the samples of JPEG 2000. The sample rate is one
more item of the same set. The check of one picture in each edit unit stays as it is and gets its frame rate from there
when FFmpeg has none.

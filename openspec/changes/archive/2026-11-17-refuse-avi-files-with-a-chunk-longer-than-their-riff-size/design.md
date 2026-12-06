# Design

## The walk against the size

`Reader::ffmpeg_header_and_movi` finds the first list `hdrl` and the first list `movi` as
`avi_read_header` does: it reads into every list but `INFO` and `ncdt`, whatever size the header
`RIFF` gives, so it finds a list `movi` inside another list. `Reader::read_otherwise_from_a_pipe`
then walks the chunks from the first in `movi` on with `Reader::step_in_order`, which
`stored_in_order` shares: into the lists `movi` and `rec ` and the `RIFF` chunks `AVIX`, past each
other chunk by its length. A chunk longer than the size plus 8 bytes, a list `movi` or `rec ` among
them, is read otherwise where FFmpeg takes it from the file: from a pipe FFmpeg holds a list against
the size before it looks at its name, and searches a longer one by rules that can leave out chunks
in it. A chunk `RIFF` FFmpeg searches byte by byte from the file and from a pipe, so the walk goes
into it whatever its length where `Reader::ffmpeg_acts_inside_the_header_of` finds no window of 8
bytes in its header that FFmpeg acts on in either reading, and stops there as at a search where it
finds one. At a chunk FFmpeg searches byte by byte, from the file and from a pipe alike, the walk
stops: the file counts as read otherwise where a chunk longer than the size still fits in the file
after that point, since seizurecheck does not follow the search. A chunk no longer than the size that
the file ends inside also stops the walk, and is left to the reading of a cut file.

## The order of the checks

`Indexes::check` fails on this last, after the checks of ADR 0221, so a file they refuse keeps
their message.

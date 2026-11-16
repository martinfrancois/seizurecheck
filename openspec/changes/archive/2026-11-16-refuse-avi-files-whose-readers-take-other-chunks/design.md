# Design

## Reading the indexes as VLC does

`avi_indexes::read` walks the chunks of the first `RIFF` chunk and takes the first list `hdrl`,
the first list `movi` and the first `idx1`. It reads the part `indx` in the header of the video
stream, and the parts it points at, with VLC's limits: the entries in use that fit in the part,
a stop at the first part it cannot read, and no chunk longer than VLC reads. It reads the
entries of `idx1` whose name gives the stream's number and is not that of audio, subtitles or a
palette, and counts their offsets from where VLC counts them.

## The checks at the opening

`Indexes::check` first compares the OpenDML index, cut to the chunks of the first `RIFF` chunk, with
`idx1`, entry by entry, with the lengths and the empty chunks. It then fails on what
`Reader::found_in_the_file` found in the stream headers and the stored chunks, in this order: a
stream before the video that VLC leaves out, which `Reader::vlc_kinds` reads as VLC sets up its
tracks; a chunk that stores another length than the index VLC goes by gives; that index listing
chunks of other streams and none of the stream; and a chunk of the stream that VLC finds as it reads
on once the index has run out, from the last chunk any index VLC loads lists for any of its tracks.
The index VLC goes by is the one with more entries, `idx1` when they have as many, and the OpenDML
index alone in a file with a second `RIFF` chunk `AVIX`, where VLC does not load `idx1`. Last the
check compares the starts of the chunks with data of that index, in the order and as often as it
lists them, with the copy of FFmpeg's index that `open_input` takes before FFmpeg reads ahead.
FFmpeg leaves out a chunk listed again right after itself, which VLC reads twice, so such an index
fails too. Last of all it fails on what `Reader::stored_in_order` found: the chunks of the stream in
the order they are stored, as FFmpeg and VLC read them from input they cannot seek in, are not the
chunks of the index VLC goes by in its order, or a chunk is stored that such a reader does not pass
over by its length. `Source::open` refuses the file unread where any check fails.

## The packets against the index

`Source::feed` checks each packet against FFmpeg's copy of the index for every codec in an AVI
file, where it did for MPEG-1 video alone, and the end of the stream for entries left.

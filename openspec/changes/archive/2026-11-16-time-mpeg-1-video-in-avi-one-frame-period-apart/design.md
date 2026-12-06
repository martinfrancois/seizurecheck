# Design

## Where the times come from

`Source::frame_duration_in_place_of_made_up_times` gives one period of the rate of the first
sequence header seizurecheck reads, in ticks of the stream, for MPEG-1 video in an AVI file as for an
MPEG-1 elementary stream (ADR 0203). `VideoFile::stored_time` then gives the clock no
presentation time, no best-effort time and that period as the frame's duration, and the clock
places the frames one period apart from 0.

## Where the decoding times step otherwise

FFmpeg's AVI reader steps the decoding times by the AVI file's frame duration, rounded to its
time base, and skips a step for each empty chunk. Before `Source::feed` sends a packet of MPEG-1
video in an AVI file, `DecodingTimes::follows` checks that its decoding time is one period after
the one before. A packet without a decoding time, a period that is not a whole number of ticks,
or a step of another length ends the decoding with a layout seizurecheck does not read. That covers
a frame left out, an AVI rate other than the sequence header's, and a time base that rounds the
period, where a player and a decoder that goes by the sequence header show the frames at
different times.

## Where the index lists other chunks

FFmpeg's reader reads the chunks in the order they are stored, and other readers go by the
index. While it reads, FFmpeg adds an entry for each chunk past the last one listed, or moves the
entry at the same time. So `open_input` copies the decoding time and the chunk of each entry of
each stream of an AVI file before FFmpeg reads ahead into the packets. For a file with an index,
`Index::lists_next` checks that each packet is the next entry, at its decoding time and at its
chunk, 8 bytes before its data, and `Source::feed` ends the decoding when it is not, and at the
end of the stream when entries are left.

## What stays

MPEG-2 video in AVI keeps FFmpeg's times, because FFmpeg's parser reads `low_delay` from the
sequence extension before it times the first packet.

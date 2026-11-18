# Design

Add a MOV reader to `stated_length`. Find `mvex` in `moov`. Walk top-level box headers by
their sizes, including 64-bit sizes and boxes that extend to EOF. Skip media payloads by seeking.
The decoder already turns a short statement into a damage error when the demuxer reaches EOF.

The optional `mfra` helps seek within the fragments. The optional `mehd` states the length
of the longest track in the movie, which can be audio or a different video track. FFmpeg's
duration from the fragments that remain measures only the media present. None of these
establishes the total duration of the selected video stream. Give the unstated-length note
under the existing JSON field and use wording about the selected stream in the summary and HTML.

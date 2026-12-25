# Design

A header is a sample entry when its type names the codec of the stream in FFmpeg's table for MOV files, which is how
FFmpeg's Matroska writer knows one. Its length says nothing, as a `jp2h` box alone starts with its length too. The
code that finds a profile in a sample entry of a MOV file then reads its boxes, so both follow one rule. FFmpeg's
Matroska writer puts four bytes of 0 between the fields of an entry and its boxes, which are left out.

In a MOV file the entry in the header stands beside the one of the track. The two may hold the same profile.

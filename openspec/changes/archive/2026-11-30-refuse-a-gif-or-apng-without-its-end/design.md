## Context

ADR 0222 refuses a file that falls short of what its container states, through a statement read
from the file and checked once FFmpeg has read every frame. A GIF ends with the trailer byte 0x3B
and a PNG with its `IEND` chunk; both specifications require the mark, and FFmpeg's writers
always write it, also to a pipe.

## Goals / Non-Goals

**Goals:** refuse a GIF or APNG file that lost its end, wherever the cut falls.

**Non-Goals:** comparing the frame count of the `acTL` chunk with the frames read; checking bytes
after the mark.

## Decisions

- The statement walks the GIF blocks with the reader that already finds the loop count and delays,
  and the APNG chunks with the reader that already finds the frame delays. Each reports whether it
  reached the mark.
- A missing mark is a `Short` statement, refused as damaged like an Ogg stream without its
  end-of-stream flag. A GIF that stops at a byte that starts no block, or a file that is no GIF or
  PNG, is `Unchecked`.

## Risks / Trade-offs

A writer that leaves out the mark would have its complete files refused. A survey of more than
10,000 GIF and PNG files found none outside test files that are invalid on purpose.
[ADR 0304](../../../../docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md)
has the numbers.

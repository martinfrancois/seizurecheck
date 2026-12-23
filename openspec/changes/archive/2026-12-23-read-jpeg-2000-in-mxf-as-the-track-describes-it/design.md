# Design

## Context

FFmpeg opens MXF and decodes JPEG 2000, and hands on neither the kind of the picture descriptor nor
the reference levels of R'G'B'. seizurecheck already reads the partition packs of an MXF file itself.

## Goals / Non-Goals

Give JPEG 2000 in MXF the verdict of the samples it holds. Reading a whole composition is out of
scope, and so are interlaced pictures in one packet.

## Decisions

Walk the items of the header up to the first picture and read the descriptors there. Take the matrix
from FFmpeg, since its own writer describes R'G'B' as Y'CbCr. Ask FFmpeg's decoder for the Y'CbCr format
of the coded depth before it opens, which it keeps where it fits, and compare the depth of each frame.
Refuse what stays unclear. Look for a second code stream in each packet, and for a label that says each
item holds one field. Recognise a composition playlist by its first element, only after FFmpeg could
not open the file.

## Risks / Trade-offs

A file whose descriptor is only in its footer is refused where the chroma is not subsampled. The three
decision records hold the other options.

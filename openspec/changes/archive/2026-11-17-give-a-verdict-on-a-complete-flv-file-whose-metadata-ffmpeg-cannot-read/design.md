# Design

## Approach

- `flv_metadata` reads the `onMetaData` tag of an FLV file as AMF0, to its end marker, and keeps
  the longest string value and the `filesize` at the top level.
- After FFmpeg has found the streams, the FFmpeg reader asks the sink to forgive "flv:
  AMF_DATA_TYPE_STRING parsing failed". The sink clears it only where it holds that message
  alone and the metadata shows the file whole; it reads the metadata only then.
- A file cut short keeps the error, as its `filesize` is larger than the file.

## Why not set the errors aside for every file of these writers

A file of each kind cut short logs the same errors. Only the FLV metadata of `flvmux` states a
length that shows the file whole. ADR 0234 has the reasons.

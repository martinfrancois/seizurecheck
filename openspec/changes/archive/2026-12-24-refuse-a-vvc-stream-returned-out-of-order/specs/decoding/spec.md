# decoding Specification Delta

## ADDED Requirements

### Requirement: The pictures of a VVC stream in the order they are shown in

The decoder SHALL end the decoding, as for a layout it does not read, at a frame of a VVC stream that FFmpeg
returns after one that is shown later or has the same picture order count, or whose own count FFmpeg does not
log, and where FFmpeg overlooks the end of a sequence. Why:
`docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.

#### Scenario: Too few pictures stated out of order

- **WHEN** a VVC stream states that 3 pictures can come before one that is shown earlier and 5 do, in a transport
  stream with a time for its first picture alone or in MP4
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures of a VVC stream in another
  order than they are shown in

#### Scenario: Right headers

- **WHEN** a VVC stream states that 5 pictures can come before one that is shown earlier and 5 do
- **THEN** every frame is yielded

#### Scenario: A new sequence

- **WHEN** the picture order counts of a VVC stream start again at an IDR picture
- **THEN** every frame is yielded

#### Scenario: An end of a sequence that FFmpeg overlooks

- **WHEN** a sequence of a VVC stream ends in the packet before a clean random access picture
- **THEN** decoding ends with an error that says that FFmpeg overlooks the end of the sequence

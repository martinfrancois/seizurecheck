# Decoding

## MODIFIED Requirements

### Requirement: A refusal for ambiguous frame times points to the original file

When a frame time does not rise and the decoding time cannot place the frame, or frames come
out of time order at the start or end of an edit, the error SHALL name stream copy
(`ffmpeg -c copy`) as a common cause without assuming how the file was made. It SHALL
suggest checking a time range of the original file or cutting it again with re-encoding.

#### Scenario: Two frames with the same time and no decoding time to place the second

- **WHEN** a Matroska file at 30,000/1,001 frames per second stores times of 0, 33 and 33 ms
- **THEN** the command exits with 2, writes nothing to standard output and gives no verdict
- **AND** standard error names frame 3, gives both times in ticks and offers both remedies

#### Scenario: Frames out of order at an edit boundary

- **WHEN** an edit from 0 to 80 ms covers two frames at 0 ms and the next starts at 100 ms
- **THEN** decoding ends with a not-read error that explains why the edit is ambiguous
- **AND** the error gives the same stream copy advice

#### Scenario: The next frame repeats a time assigned by the decoder

- **WHEN** frame 9 was placed at 28,800 ticks and frame 10 has the same time with no way to place it
- **THEN** the command gives no verdict, names frame 10 and offers both remedies

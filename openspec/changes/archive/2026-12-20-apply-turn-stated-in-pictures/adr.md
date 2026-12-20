# Decision review

## Does this change make a lasting decision?

Yes. It decides that the turn of the decoded pictures is applied as FFmpeg gives it, and that a
video whose container and pictures, or whose pictures among themselves, ask for different turns
gets no verdict.

## Decision records of this change

- Added `docs/adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md`, which narrows
  ADR 0365.

## Records in force that this change relies on

- ADR 0365 turns and mirrors the picture as the container's display matrix asks.
- ADR 0081 keeps the pixel shape reported and not applied.

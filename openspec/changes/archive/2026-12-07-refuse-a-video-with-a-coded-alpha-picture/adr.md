## Decision review

One lasting decision:
[ADR 0331](../../../../docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md).
A video is refused once a packet carries Matroska block addition 1, whatever the track says
about transparency, and a track that says `AlphaMode` 1 without such a packet keeps its verdict.
The record narrows
[ADR 0076](../../../../docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md), which
gets a note.

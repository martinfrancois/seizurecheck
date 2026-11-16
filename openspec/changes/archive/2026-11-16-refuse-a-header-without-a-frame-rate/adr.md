# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md: an
  H.264, HEVC or AV1 elementary stream gets no verdict once one of its headers states no frame
  rate, and an AV1 elementary stream has the rate its sequence headers state. It narrows ADR 0208.

## Records in force that this change relies on

- docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md
- docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md
- docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md
- docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md

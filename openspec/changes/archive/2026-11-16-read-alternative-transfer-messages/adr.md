# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md:
  an H.264 or HEVC stream with an alternative transfer characteristics message is read with its
  transfer function only where every packet or coded video sequence carries the same message.
  It narrows ADR 0075.

## Records in force that this change relies on

- docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md
- docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md

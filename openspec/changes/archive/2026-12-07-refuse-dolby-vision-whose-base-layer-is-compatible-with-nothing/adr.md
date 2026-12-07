# Decision review

## Does this change make a lasting decision?

Yes. It decides which Dolby Vision files get a verdict and on which pictures.

## Decision records of this change

- Added docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md:
  a base layer compatible with nothing gets no verdict, and any other is measured as it is.

## Records in force that this change relies on

- docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md: HDR metadata
  changes nothing, which this change narrows.
- docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md: a refusal
  says what is wrong with the file.

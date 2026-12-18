## Why

The decoder refused a raw DV file, a `.dv` or `.dif` file that holds DV frames without another
container, as a file in a container outside its list, although it read DV inside MOV and AVI
([issue 18](https://github.com/martinfrancois/seizurecheck/issues/18)). Camcorders and tape
captures write raw DV.

## What Changes

- FFmpeg's raw DV reader, `dv`, joins the list of containers the decoder opens.
- Fixtures and a test show that DV25 PAL in 4:2:0 is read from raw DV, MOV and AVI, and DVCPRO50
  in 4:2:2 and DVCPRO HD at 1280 by 1080 from MOV and AVI.
- A raw DV file states no length, so it gets the note that a file cut at a frame boundary looks
  complete, as an elementary stream does.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: raw DV is read, the DV formats are read from the containers the fixtures cover, and
  a raw DV file gets the note that it states no length.

## Impact

`crates/seizurecheck-decode/src/ffi/mod.rs`, `crates/seizurecheck-decode/src/info.rs`, the tests in
`crates/seizurecheck-decode/tests/decode/`, the fixtures and their digests, the README's "What it
reads", `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md` and
[ADR 0079](../../../../docs/adr/0079-only-listed-containers-are-opened.md). Files in other
containers decode as before.

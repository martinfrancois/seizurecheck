## Decisions

Add a `PngPipe` packet rule for PNG streams whose container is `png_pipe`, separate from the plain PNG packet rule. It counts packet bytes, and once a picture has been read it refuses a later packet that starts with a PNG or MNG signature, naming the counted byte. Animated PNG streams keep the `apng` packet rule, so bytes after the first `IEND` chunk change nothing there, as FFmpeg's APNG reader already ignores them.

## Verification

Run `a_png_file_that_holds_a_second_png_after_the_first_is_refused` in `crates/seizurecheck-decode/tests/decode/images.rs`, plus the single-PNG and APNG image tests in the same file, with `cargo test -p seizurecheck-decode --test decode`.

## Approach

`open_input` in `crates/seizurecheck-decode/src/ffi/mod.rs` reads the four colour tags of every
stream's parameters after `avformat_open_input` and before `avformat_find_stream_info`, which can
replace them with tags a decoder finds. The tags of the chosen stream go into `StreamFacts`.

After `colour::describe` has described the first frame, `colour::container_disagreement` holds
each property the container states against that description. It compares seizurecheck's
readings, so BT.709 and SMPTE 170M agree, and it skips the matrix of R'G'B'. For the transfer
function, a BT.2020 curve agrees with HLG frames where the parameter sets state that curve and
the alternative transfer characteristics messages HLG (`Source::hlg_over_bt2020`), the one MXF
label of both gammas agrees, and with the
constant-luminance matrix the container's curve must be one the matrix can be undone with. A
difference ends the opening with `DecodeError::NotRead`.

## Trade-off

Comparing against the description, not against the frame's tag, also refuses a container tag
where FFmpeg's decoder cleared the stream's, as its HEVC decoder does for a tag the parameter sets
do not state. seizurecheck then measures with its rule for missing tags, which need not be what
the container says.

FFmpeg's MP4 and MOV reader turns a `colr` code it has no name for into "unspecified" before the
decoder can read it, so such a code is not compared. FFmpeg writes one when given the number or
when it copies a stream that states one, and reading the box again would need a parser of its own
(ADR 0317).

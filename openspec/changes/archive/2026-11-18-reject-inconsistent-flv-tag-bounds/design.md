# Design

## Structural check

For FLV, the existing `stated_length::statement` path also calls `flv_metadata::tag_damage`.
Read the header's data offset and initial zero previous-tag size. Walk each eleven-byte
tag header, skipping the payload by its unsigned 24-bit length. Its trailing four-byte
previous-tag size must equal eleven plus that payload length. The next tag begins there.
Every header, payload and trailing size must fit within the file. A structural error becomes
`Statement::Short`; decoding yields its intact frames and reports damage at EOF.

Memory is bounded by one header and one size field, independent of payload size. Work is
linear in tag count. The reader does not interpret tag payloads, count coded pictures,
or infer an original duration. Existing behavior for a file that cannot be reopened is
unchanged: FFmpeg supplies the reading.

## Regression inputs

Keep PR 244's GStreamer fixture byte-identical. Its final tail uses the literal 236 bytes
recorded in issue 250, reproducing that damaged file's hash. Apply the same bytes, repeated
as needed, to the final frame tag of the existing FFmpeg `h264.flv` fixture. Locate each
third packet using the pinned fixture generator's packet-position helper.

Check both intact three-frame controls, the existing shortened controls, both damaged
files and CLI exit 2 with no fresh JSON. Pin the new refusals and verify every pre-existing
fixture's bytes and decoded digest after complete regeneration.

## Limits

Consistent tag headers do not prove that payloads contain every original picture. Bytes
rewritten into another structurally valid FLV, or lost pictures inside otherwise valid
payloads, remain outside this check. ADR 0251 and the coverage page state that limit.

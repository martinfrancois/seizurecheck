## Approach

Take the condition from `chunks` in `crates/seizurecheck-decode/src/apng.rs`: a length of 0 and the
bytes `AE 42 60 82` after the type. State it in the requirement, and keep the scenarios as they are.

## Verification

`the_chunks_of_a_png_end_at_its_iend_chunk_or_where_the_file_ends` covers a cut inside the CRC, a
chunk that states data and an empty chunk with another CRC.
`a_gif_or_animated_png_without_the_mark_that_ends_it_is_damaged` decodes a file of each kind.

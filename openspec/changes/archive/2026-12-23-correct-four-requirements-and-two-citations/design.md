## Approach

Correct each requirement from the code and the tests that cover it, not the other way round. The
MODIFIED blocks hold each requirement whole.

| Requirement | Taken from |
| --- | --- |
| Frames in presentation order with unchanged code values | `a_picture_size_that_changes_ends_the_decoding`, `colour_tags_that_change_end_the_decoding`, `Position` in `crates/seizurecheck-decode/src/error.rs` |
| A frame number an H.264 stream skips | `crates/seizurecheck-decode/src/h264.rs` and its differential test |
| A red transition is a change between a saturated red and a far colour | `under_the_proposal_a_red_transition_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not` |
| Stationary full-frame stripes with internal texture | the tests in `crates/seizurecheck-core/tests/pattern/textured.rs` |

## Tests

Three tests of the held textured stripes assert more: the onset, the start, the end and the area
of a failure whose hold starts inside it, and the area where the stripe period is in the band and
out of it. The values agree with ADR 0283: the time on screen runs from the first picture of the
pattern, and stripes in the band cover the whole frame. They pass on the unchanged code.

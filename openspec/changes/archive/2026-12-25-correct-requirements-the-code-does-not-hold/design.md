# Design

Each requirement is corrected from the code and the tests that hold it, never the other way round.

| Requirement | Taken from |
| --- | --- |
| A rule set gets the same result alone and together with others | `all6_wcag_counts_three_pixel_stripes_at_720p_by_default` |
| Input the analysis refuses | `cinema_white_p3_hlg_has_no_analysis_model` |
| Red flashes are counted apart from luminance flashes | `transitions_into_red_that_are_never_left_by_a_transition_are_one_run`, and for NHK/JBA `red_that_is_left_through_a_near_colour_counts_in_both_directions` |
| A transition reaches the critical difference within 66 ms | `below_15_frames_per_second_a_change_between_two_frames_still_counts`, `a_change_after_a_pause_longer_than_the_counting_window_still_counts` |
| HDR content uses the HDR critical difference of each rule set | `crates/seizurecheck-core/src/rule_set.rs`, which reads a PNG's stated gamma as SDR content |
| Zero bytes after a header, an extension or user data | `a_slice_overwritten_with_zeros_is_refused` |
| Still frames with the flash area outlined | `entry` in `crates/seizurecheck-cli/src/mapping.rs`, and ADR 0108 |

A requirement may have 500 characters. The rules for FCC and YCgCo content did not fit into the
requirements above them, so they are requirements of their own, with the scenarios that belonged to
them.

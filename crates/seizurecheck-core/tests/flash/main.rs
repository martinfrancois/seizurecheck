//! The flash analysis through its public interface: test definitions are
//! rendered to frames, the frames go through the `Analyzer`, and the verdict
//! per rule set is compared with a literal.
//!
//! Every limit of the six rule sets has a test on each side of it. Where
//! code values or pixel counts can reach a limit exactly, a test sits on the
//! limit itself. The luminances, red shares and chromaticity distances named
//! in the comments come from the formulas of
//! `docs/architecture/analysis-model.md`, evaluated outside this code base
//! with 60-digit decimal arithmetic.

mod analyzer;
mod area;
mod balanced_transitions;
mod count;
mod extended;
mod fast_flashes;
mod fine_patterns;
mod flash_map;
mod focus;
mod frame_rates;
mod generated_digest;
mod hdr;
mod highest_count;
mod large_in_view;
mod largest_area;
mod lenient_readings;
mod luminance;
mod marking;
mod motion_acceptance;
mod moving_flash_warning;
mod moving_flashes;
mod moving_red_flashes;
mod nhk_jba;
mod pacing;
mod red;
mod red_cohorts;
mod red_primaries;
mod red_video;
mod red_windows;
mod result_digest;
mod sdr_video;
mod shown_at;
mod slow_changes;
mod stated_viewing;
mod support;
mod synchrony;
mod time_range;
mod trace;
mod transitions;
mod windows;

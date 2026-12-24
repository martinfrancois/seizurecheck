//! The pattern check through its public interface: the tests of the pattern model are rendered
//! to frames, the frames go through the `Analyzer`, and the result per rule set is compared with
//! the expected verdict.
//!
//! The synthetic set of `docs/research/data/pattern-synthetic-set.json` is the one place the
//! expected verdicts of its tests live, and `synthetic.rs` reads them from there. The other
//! files hold the tests the pattern model asks the implementation to add, with their expected
//! values as literals.

mod coarse_stripes;
mod default_viewing;
mod diagonal;
mod distance_range;
mod fine_dots;
mod fine_gratings;
mod frame_rates;
mod lenient_readings;
mod motion;
mod oscillation;
mod other_content;
mod photometry;
mod pulse;
mod rule_sets;
mod shape;
mod support;
mod synthetic;
mod textured;
mod tile_edges;
mod time;
mod warnings;

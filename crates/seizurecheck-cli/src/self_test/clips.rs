//! The clips `--self-test` checks and the reference verdicts of each: from the Trace Center's lists
//! for its videos, and from seizurecheck's own pattern set for the patterns. A clip is checked only
//! under the rule sets its source gives a verdict for.
//!
//! `self-test/generate.sh` writes the clips. `self-test/README.md` says how they were chosen.

use super::Clip;

const ITU: &str = "itu-r-bt1702-3";
const OFCOM: &str = "ofcom-2017";
const ISO: &str = "iso-9241-391-2016";
const WCAG: &str = "wcag-2-2-sc-2-3-1";
const TRACE: &str = "trace-2024";
const NHK: &str = "nhk-jba-2020";

/// The rule sets of Trace's broadcast lists.
const BROADCAST: &[&str] = &[ITU, OFCOM, ISO];
/// The rule sets of the list Trace applies to all of its rule sets.
const TRACE_LISTS: &[&str] = &[ITU, OFCOM, ISO, WCAG, TRACE];
/// The rule sets with a limit on regular patterns.
const PATTERN: &[&str] = &[ITU, OFCOM, ISO, NHK];

macro_rules! clip {
    ($name:literal, pass: $pass:expr, fail: $fail:expr) => {
        Clip {
            name: $name,
            video: include_bytes!(concat!("../../self-test/", $name, ".mp4")),
            pass: $pass,
            fail: $fail,
        }
    };
}

/// Every clip, in the order it is checked.
pub const CLIPS: &[Clip] = &[
    // The number of flashes: three in a second pass, and more fail.
    clip!("30fps_alternating_01-f001c037", pass: TRACE_LISTS, fail: &[]),
    clip!("30fps_alternating_01-f001f037", pass: &[], fail: TRACE_LISTS),
    // The limits of the broadcast rule sets on the area, the change of the luminance and the
    // luminance of the darker image.
    clip!("broadcast_30fps_01-a001f008", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_01-f001f005", pass: &[], fail: BROADCAST),
    clip!("broadcast_30fps_01-f001l012", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_01-f003y012", pass: BROADCAST, fail: &[]),
    // Red flashes: the area, the saturation, the change of the chromaticity and the number.
    clip!("broadcast_30fps_red01-a004f013m", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_red01-f001f004m", pass: &[], fail: BROADCAST),
    clip!("broadcast_30fps_red01-f002s026m", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_red01-f005d002m", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_red01-f003c025m", pass: BROADCAST, fail: &[]),
    clip!("broadcast_30fps_red01-f001f017m", pass: &[], fail: BROADCAST),
    // The area in the window of WCAG, on both sides of the limit.
    clip!("wcagc_30fps_area01-a002f038", pass: &[WCAG], fail: &[]),
    clip!("wcagc_30fps_area01-f002f038", pass: &[], fail: &[WCAG]),
    // The Trace Center 2024 proposal: the area and the change of the luminance, then red.
    clip!("trace24_30fps_01-a001fr003", pass: &[TRACE], fail: &[]),
    clip!("trace24_30fps_01-f001f034", pass: &[], fail: &[TRACE]),
    clip!("trace24_30fps_01-f001l007", pass: &[TRACE], fail: &[]),
    clip!("trace24_30fps_red01-a003f001s", pass: &[TRACE], fail: &[]),
    clip!("trace24_30fps_red01-f001f014s", pass: &[], fail: &[TRACE]),
    clip!("trace24_30fps_red01-f010s012s", pass: &[TRACE], fail: &[]),
    // Regular patterns: the number of stripe pairs, the area and the contrast.
    clip!("pattern-pairs-5", pass: PATTERN, fail: &[]),
    clip!("pattern-pairs-6", pass: &[ISO], fail: &[ITU, OFCOM, NHK]),
    clip!("pattern-area-stationary-40.00", pass: PATTERN, fail: &[]),
    clip!("pattern-area-stationary-40.04", pass: &[], fail: PATTERN),
    clip!("pattern-contrast-19.998", pass: PATTERN, fail: &[]),
    clip!("pattern-contrast-20.002", pass: &[], fail: PATTERN),
];

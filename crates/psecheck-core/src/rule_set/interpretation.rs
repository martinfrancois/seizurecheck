//! The interpretations the rule sets rely on.
//!
//! An interpretation is a documented choice where a standard bans something
//! without saying how to measure it. Each one here names the decision record
//! that settles it. A verdict lists the ones it relied on.

/// When a verdict relies on an interpretation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReliedOn {
    /// For every video.
    Always,
    /// When the content has the sRGB transfer function.
    SrgbContent,
    /// When the content is SDR video.
    SdrVideoContent,
    /// When two consecutive frames were further apart than the lookback.
    FrameGapAboveLookback,
    /// When fast flashes merged at some pixel.
    FastFlashesMerged,
}

/// A documented choice of how to measure what a standard leaves open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interpretation {
    /// A short name that stays the same between releases.
    pub id: &'static str,
    /// What psecheck does, in one sentence.
    pub summary: &'static str,
    /// The decision record that settles it, as a path from the repository
    /// root.
    pub record: &'static str,
    /// When a verdict relies on it.
    pub relied_on: ReliedOn,
}

pub(super) const SRGB_CONTENT_ON_A_200_CD_M2_SCREEN: Interpretation = Interpretation {
    id: "srgb-content-on-a-200-cd-m2-screen",
    summary: "sRGB content is measured with the sRGB transfer function on a screen with white at 200 cd/m2.",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SrgbContent,
};

pub(super) const SDR_VIDEO_ON_A_BT1886_DISPLAY: Interpretation = Interpretation {
    id: "sdr-video-on-a-bt1886-display",
    summary: "SDR video is measured on the BT.1886 display of ITU-R BT.1702-3 Annex 2 Table 1, with white at 200 cd/m2 and black at 0.",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SdrVideoContent,
};

pub(super) const SDR_VIDEO_ON_THE_OFCOM_TABLE: Interpretation = Interpretation {
    id: "sdr-video-on-the-ofcom-table",
    summary: "SDR video is measured with a curve fitted to the voltage table of the Ofcom Guidance Notes, Section 2, Annex 1.",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SdrVideoContent,
};

pub(super) const TRANSITION_WITHIN_66_MS: Interpretation = Interpretation {
    id: "transition-within-66-ms",
    summary: "A transition is a new high or low of a pixel that reaches the critical difference within 66 ms.",
    record: "docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md",
    relied_on: ReliedOn::Always,
};

pub(super) const CONSECUTIVE_FRAMES_ARE_ALWAYS_COMPARED: Interpretation = Interpretation {
    id: "consecutive-frames-are-always-compared",
    summary: "A frame is compared with the frame before it however far apart the two are, so a change between two consecutive frames counts at any frame rate.",
    record: "docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md",
    relied_on: ReliedOn::FrameGapAboveLookback,
};

pub(super) const RUNS_IN_A_HALF_OPEN_SECOND: Interpretation = Interpretation {
    id: "runs-in-a-half-open-second",
    summary: "Consecutive transitions in one direction count once, at the time of the first, and a transition exactly one second after another is outside its second.",
    record: "docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md",
    relied_on: ReliedOn::Always,
};

pub(super) const PACING_FOLLOWS_FROM_THE_COUNT: Interpretation = Interpretation {
    id: "pacing-follows-from-the-count",
    summary: "The allowance for flashes whose leading edges are far enough apart has no test of its own, because such flashes never exceed the count on exact frame times.",
    record: "docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md",
    relied_on: ReliedOn::Always,
};

pub(super) const FLASH_AREA_IS_COUNTED_PER_PIXEL: Interpretation = Interpretation {
    id: "flash-area-is-counted-per-pixel",
    summary: "The flash area is the pixels that each saw more transitions within one second than the limit, whether or not they changed at the same time.",
    record: "docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md",
    relied_on: ReliedOn::Always,
};

pub(super) const THE_WHOLE_FRAME_IS_ANALYSED: Interpretation = Interpretation {
    id: "the-whole-frame-is-analysed",
    summary: "The displayed screen area is the whole frame, with no border trimmed for overscan.",
    record: "docs/adr/0036-analyse-the-whole-frame.md",
    relied_on: ReliedOn::Always,
};

pub(super) const FAST_FLASHES_MERGE: Interpretation = Interpretation {
    id: "fast-flashes-merge",
    summary: "Flashes at 65 per second or faster merge into two transitions and count together with slower flashes around them.",
    record: "docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md",
    relied_on: ReliedOn::FastFlashesMerged,
};

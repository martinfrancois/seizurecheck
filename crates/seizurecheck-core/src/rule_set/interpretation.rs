//! The interpretations the rule sets rely on.
//!
//! An interpretation is a documented choice where a standard bans something
//! without saying how to measure it. Each one here names the decision record
//! that settles it. A verdict lists the ones it relied on.

use super::{AreaLimit, Comparison, Interval, Region};

/// The time between successive leading edges that ITU-R BT.1702-3 (11/2023),
/// Annex 1, Guideline 1, accepts in a 60 Hz environment, 334 ms. Its 360 ms
/// for a 50 Hz environment is longer, so 334 ms is the most lenient reading
/// of the allowance at any frame rate, see
/// `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
const ITU_R_LEADING_EDGES_APART: Interval = Interval::milliseconds(334);

/// The time between successive leading edges that Ofcom's Guidance Notes,
/// Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1, accepts: its
/// 9 frames at the 25 frames per second of the United Kingdom, 360 ms, as
/// `nine-frames-are-360-ms` reads them.
const OFCOM_LEADING_EDGES_APART: Interval = Interval::milliseconds(360);

/// The fewest frames between successive leading edges that the same
/// paragraph accepts, taken as frames of the video in the lenient reading of
/// `nine-frames-are-360-ms`.
const OFCOM_LEADING_EDGES_FRAMES_APART: u32 = 9;

/// "Most of the screen" of rule 3 of the NHK/JBA guideline, revision of
/// 1 April 2020, read as more than half of the frame, the lenient reading
/// of `nhk-jba-pattern-numbers-from-itu-r` that ADR 0093 names.
const MORE_THAN_HALF_OF_THE_FRAME: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 2,
    comparison: Comparison::MoreThan,
};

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
    /// When the content states a display gamma of 2.2.
    Gamma22Content,
    /// When the content states a display gamma of 2.8.
    Gamma28Content,
    /// When the content is a PNG that states a gamma in its `gAMA` chunk.
    PngGammaContent,
    /// When the content is SDR: sRGB, SDR video, content that states a
    /// display gamma of 2.2 or 2.8, or a PNG that states a gamma.
    SdrContent,
    /// When the content has the PQ transfer function.
    PqContent,
    /// When the content has the HLG transfer function.
    HlgContent,
    /// When the content has the PQ or the HLG transfer function.
    HdrContent,
    /// When the red share is read in BT.709 primaries too: for every set of
    /// primaries but BT.709 and those of 525-line systems.
    RedShareInBt709Primaries,
    /// When the verdict is measured with the rule set's numbers for SDR
    /// content: on SDR content, and on PQ or HLG content that stays at or
    /// below the rule set's level for its other numbers.
    SdrNumbers,
    /// When the verdict is measured with the rule set's numbers for HDR
    /// content.
    HdrNumbers,
    /// When fast flashes merged at some pixel.
    FastFlashesMerged,
    /// When some pixel changed between a saturated red and black.
    RedAgainstBlack,
    /// When no viewing condition was stated.
    DefaultViewingCondition,
    /// When the caller stated a viewing condition.
    StatedViewingCondition,
    /// When the caller stated the screen by its diagonal.
    ScreenDiagonal,
    /// When the caller stated a range of viewing distances.
    DistanceRange,
    /// When the caller stated the size in CSS pixels at which a web page
    /// shows the video.
    ShownAt,
    /// When a transition was dropped as part of a fine, balanced pattern.
    FinePatternDropped,
    /// A reported mature pattern gained changing pixels from bounded stripe turns.
    BoundedStripeTurn,
    /// A reported stationary observation used the full ranges of held stripes.
    HeldStripes,
    /// A reported stationary failure used a verified dot rectangle.
    HeldDots,
    /// When more than the area limit had more flashes within one second than
    /// the flash limit, so that a relaxed tier decided.
    RelaxedTier,
    /// When a pixel had more transitions than the analysis keeps for it in
    /// the second in which flashing first went to a relaxed tier.
    RelaxedDurationFromTheStartOfTheSecond,
    /// When enough of the transitions of a luminance flash failure are
    /// balanced, as `BalancedTransitions::name_the_interpretation` decides.
    ManyTransitionsBalanced,
    /// When a failure was found by linking the changes of the whole frame.
    MovingFlashFound,
}

/// A documented choice of how to measure what a standard leaves open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interpretation {
    /// A short name that stays the same between releases.
    pub id: &'static str,
    /// What seizurecheck does, in one sentence or a few. A report prints the
    /// words as they are.
    pub summary: &'static str,
    /// The reading seizurecheck applies, in a few words that fit into a
    /// sentence, as the column "Applied reading" of the table of
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`
    /// gives it. A report names the interpretation by these words in a
    /// sentence, see
    /// `docs/adr/0166-report-sentences-name-an-interpretation-by-its-reading.md`.
    /// [`RuleSet::applied_reading_of`](super::RuleSet::applied_reading_of)
    /// gives the words under one rule set.
    pub applied_reading: &'static str,
    /// The decision record that settles it, as a path from the repository
    /// root.
    pub record: &'static str,
    /// When a verdict relies on it.
    pub relied_on: ReliedOn,
    /// What seizurecheck knows of its lenient reading. The table of
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`
    /// lists every interpretation with this class, and a test holds the two
    /// together.
    pub lenient: Lenient,
    /// The findings it can decide.
    pub applies_to: Findings,
}

/// What seizurecheck knows of the lenient reading of an interpretation: the
/// other reading of the gap under which fewer videos fail. Decided in
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lenient {
    /// seizurecheck evaluates the lenient reading exactly, on the same frames,
    /// and each failure says whether it rests on it.
    Evaluated(LenientReading),
    /// The reading seizurecheck applies is already the more lenient one, as the
    /// interpretation's record decided, so no failure rests on it.
    AppliedIsLenient,
    /// Evaluating the lenient reading would run a stage of the analysis a
    /// second time, so seizurecheck does not.
    NeedsASecondStage(Stage),
    /// No reading can be tested that fails fewer videos: the readings weighed
    /// fail more on some videos and less on others, or there is none.
    NoLenientReading,
}

/// A stage of the analysis that a lenient reading would run a second time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The light of each pixel, from its code values.
    Photometry,
    /// The transitions of each pixel.
    TransitionDetection,
    /// The runs of each pixel and the flash area they add up to.
    Counting,
    /// The search for the densest window of the flash area, or for the
    /// windows a synchrony gate admits through.
    WindowSearch,
    /// The pattern check: the scan for stripes, the tiles, the time on
    /// screen and the motion classes.
    PatternCheck,
}

/// A lenient reading seizurecheck evaluates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LenientReading {
    /// A pixel whose successive runs in one direction, its leading edges,
    /// are each at least `apart` apart within the counting window is
    /// acceptable, however many runs it has. Either direction can lead.
    LeadingEdgesApart {
        /// The shortest time between two leading edges.
        apart: Interval,
    },
    /// The same allowance weighed in frames of the video: a pixel whose
    /// successive runs in both directions are each at least `frames` frames
    /// apart within the counting window is acceptable, however many runs it
    /// has.
    LeadingEdgesFramesApart {
        /// The fewest frames between two leading edges.
        frames: u32,
    },
    /// A pixel's last direction never expires: a transition in the direction
    /// of the pixel's last one continues its run however long ago that was.
    DirectionNeverExpires,
    /// The rule set has no red flash rule.
    NoRedRule,
    /// The rule set has no pattern rule unless its text states the pattern
    /// limits in the rule itself.
    PatternRuleLeftOut,
    /// A pattern fails only over `area`, of the frame, whether it changes or
    /// stands still.
    PatternOverMostOfTheFrame {
        /// The area a pattern must be over.
        area: AreaLimit,
    },
    /// A pattern over the limits of a recommendation is a warning, not a
    /// failure.
    PatternBreachIsAWarning,
    /// The changing tiles of a pattern do not count toward the limit of a
    /// stationary pattern.
    ChangingTilesApart,
    /// Each mature pixel keeps the motion class of its tile.
    TileMotionAlone,
    /// Only patterns found by the native scan chains count.
    ScanChainsAlone,
    /// Dot rows are projected only when the whole image verifies.
    WholeFrameDotProjection,
    /// A relaxed tier whose ring of a pixel was full of runs of the second
    /// in which flashing first needed the tier dates the flashing from the
    /// oldest of those runs, not from the first frame of the second.
    DurationFromTheOldestRun,
    /// The red share is read in the content's own primaries alone, so the
    /// second red test finds nothing.
    RedShareInOwnPrimariesAlone,
    /// Only the count of each pixel decides, wherever the object that
    /// flashes goes.
    EachPixelAlone,
    /// An inversion counts only when it is made within the time a scene
    /// change has.
    SlowInversionsLeftOut,
}

impl LenientReading {
    /// Whether the applied reading, the one this lenient reading stands
    /// against, is the stricter side of a point the standard's text is
    /// silent on. The verdict line names such a reading when every failure
    /// rests on it. The applied reading of a measurement choice, or of a rule
    /// the text states and the lenient reading leaves out, is no such side.
    /// Why: `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
    #[must_use]
    pub const fn takes_the_stricter_side(self) -> bool {
        match self {
            Self::LeadingEdgesApart { .. }
            | Self::LeadingEdgesFramesApart { .. }
            | Self::DirectionNeverExpires
            | Self::PatternOverMostOfTheFrame { .. }
            | Self::PatternBreachIsAWarning
            | Self::ChangingTilesApart
            | Self::DurationFromTheOldestRun
            | Self::EachPixelAlone
            | Self::SlowInversionsLeftOut => true,
            Self::NoRedRule
            | Self::PatternRuleLeftOut
            | Self::TileMotionAlone
            | Self::ScanChainsAlone
            | Self::WholeFrameDotProjection
            | Self::RedShareInOwnPrimariesAlone => false,
        }
    }

    /// Its place in a [`Readings`].
    const fn bit(self) -> u16 {
        1 << match self {
            Self::LeadingEdgesApart { .. } => 0,
            Self::DirectionNeverExpires => 1,
            Self::NoRedRule => 2,
            Self::PatternRuleLeftOut => 3,
            Self::PatternOverMostOfTheFrame { .. } => 4,
            Self::PatternBreachIsAWarning => 5,
            Self::ChangingTilesApart => 6,
            Self::DurationFromTheOldestRun => 7,
            Self::TileMotionAlone => 8,
            Self::ScanChainsAlone => 9,
            Self::WholeFrameDotProjection => 10,
            Self::RedShareInOwnPrimariesAlone => 11,
            Self::EachPixelAlone => 12,
            Self::LeadingEdgesFramesApart { .. } => 13,
            Self::SlowInversionsLeftOut => 14,
        }
    }
}

/// A set of lenient readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Readings(u16);

impl Readings {
    /// No reading.
    pub const NONE: Self = Self(0);

    /// Whether the set holds `reading`.
    #[must_use]
    pub const fn contains(self, reading: LenientReading) -> bool {
        self.0 & reading.bit() != 0
    }

    /// The set with `reading` added.
    #[must_use]
    pub const fn with(self, reading: LenientReading) -> Self {
        Self(self.0 | reading.bit())
    }

    /// The readings of both sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The readings both sets hold.
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

/// The kinds of finding an interpretation can decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Findings(u8);

impl Findings {
    /// Failures for luminance flashes.
    pub const LUMINANCE_FLASHES: Self = Self(1);
    /// Failures for red flashes.
    pub const RED_FLASHES: Self = Self(2);
    /// Failures for scene changes.
    pub const SCENE_CHANGES: Self = Self(4);
    /// Failures for regular patterns.
    pub const PATTERNS: Self = Self(8);
    /// Every kind of flash failure.
    pub const FLASHES: Self = Self::LUMINANCE_FLASHES.union(Self::RED_FLASHES);
    /// Every kind of failure.
    pub const EVERY_FAILURE: Self = Self::FLASHES
        .union(Self::SCENE_CHANGES)
        .union(Self::PATTERNS);

    /// The kinds of both.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether this holds every kind of `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// What is known about a limit whose number has little published evidence
/// behind it. A report prints it wherever a verdict rests on that limit, see
/// `docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceNote {
    /// A short name that stays the same between releases.
    pub id: &'static str,
    /// What a report says, in one sentence.
    pub summary: &'static str,
    /// The decision record with the sources, as a path from the repository
    /// root.
    pub record: &'static str,
}

/// The note on the chromaticity distance of a red flash. The number is the
/// same under every rule set, and so is what is known about it.
pub(super) const RED_DISTANCE_HAS_THIN_EVIDENCE: EvidenceNote = EvidenceNote {
    id: "red-distance-has-thin-evidence",
    summary: "The distance of 0.2 on the CIE 1976 u'v' diagram rests on thin evidence: Jordan and Vanderheiden, who reviewed the red flash definitions in 2024, write of limited information for picking a colour difference threshold.",
    record: "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md",
};

pub(super) const SRGB_CONTENT_ON_A_200_CD_M2_SCREEN: Interpretation = Interpretation {
    id: "srgb-content-on-a-200-cd-m2-screen",
    summary: "sRGB content is measured with the sRGB transfer function on a screen with white at 200 cd/m2.",
    applied_reading: "sRGB curve on a screen with white at 200 cd/m2",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SrgbContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const SDR_VIDEO_ON_A_BT1886_DISPLAY: Interpretation = Interpretation {
    id: "sdr-video-on-a-bt1886-display",
    summary: "SDR video is measured on the BT.1886 display of ITU-R BT.1702-3 Annex 2 Table 1, with white at 200 cd/m2 and black at 0.",
    applied_reading: "BT.1886 display, white at 200 cd/m2, black at 0",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SdrVideoContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

/// The Trace proposal names the BT.1886 display for SDR television itself. What it leaves open
/// is whether a file with a television transfer function is SDR television or content for a
/// computer, which its sRGB reference covers. The sRGB curve finds more of the dark flashes and
/// fewer of those near white, so neither reading fails fewer videos, see
/// `docs/adr/0452-trace-names-its-reading-of-sdr-video-as-television.md`.
pub(super) const SDR_VIDEO_IS_TELEVISION_ON_A_BT1886_DISPLAY: Interpretation = Interpretation {
    id: "sdr-video-is-television-on-a-bt1886-display",
    summary: "The proposal gives sRGB content and SDR television a reference luminance each and does not say which applies to a file that may play on a computer or on a television. SDR video, whose transfer function is that of BT.709, BT.601 or BT.2020, is read as SDR television and measured on the BT.1886 display the proposal names for it, with white at 200 cd/m2 and black at 0. On the sRGB curve the same file would fail more flashes between dark greys and fewer near white.",
    applied_reading: "SDR video is SDR television, on the BT.1886 display",
    record: "docs/adr/0452-trace-names-its-reading-of-sdr-video-as-television.md",
    relied_on: ReliedOn::SdrVideoContent,
    lenient: Lenient::NoLenientReading,
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const SDR_VIDEO_ON_THE_OFCOM_TABLE: Interpretation = Interpretation {
    id: "sdr-video-on-the-ofcom-table",
    summary: "SDR video is measured with a curve fitted to the voltage table of the Ofcom Guidance Notes, Section 2, Annex 1.",
    applied_reading: "curve fitted to the voltage table of the Ofcom Guidance Notes",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::SdrVideoContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY: Interpretation = Interpretation {
    id: "gamma-2-2-content-on-a-gamma-2-2-display",
    summary: "Content that states a display gamma of 2.2 is measured with a power of 2.2, with white at 200 cd/m2 and black at 0.",
    applied_reading: "2.2 power, white at 200 cd/m2, black at 0",
    record: "docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md",
    relied_on: ReliedOn::Gamma22Content,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const GAMMA_2_2_CONTENT_ON_THE_OFCOM_TABLE: Interpretation = Interpretation {
    id: "gamma-2-2-content-on-the-ofcom-table",
    summary: "Content that states a display gamma of 2.2 is measured with a curve fitted to the voltage table of the Ofcom Guidance Notes, Section 2, Annex 1, which assumes that gamma.",
    applied_reading: "curve fitted to the voltage table of the Ofcom Guidance Notes",
    record: "docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md",
    relied_on: ReliedOn::Gamma22Content,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY: Interpretation = Interpretation {
    id: "gamma-2-8-content-on-a-gamma-2-8-display",
    summary: "Content that states a display gamma of 2.8 is measured with a power of 2.8, with white at 200 cd/m2 and black at 0.",
    applied_reading: "2.8 power, white at 200 cd/m2, black at 0",
    record: "docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md",
    relied_on: ReliedOn::Gamma28Content,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const GAMMA_2_8_CONTENT_ON_THE_OFCOM_TABLE: Interpretation = Interpretation {
    id: "gamma-2-8-content-on-the-ofcom-table",
    summary: "Content that states a display gamma of 2.8 is measured with a curve fitted to the voltage table of the Ofcom Guidance Notes, Section 2, Annex 1, as SDR video is.",
    applied_reading: "curve fitted to the voltage table of the Ofcom Guidance Notes",
    record: "docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md",
    relied_on: ReliedOn::Gamma28Content,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA: Interpretation = Interpretation {
    id: "png-gamma-content-on-a-power-of-its-gamma",
    summary: "A PNG that states a gamma in its gAMA chunk is measured with a power of 1 / gamma, with white at 200 cd/m2 and black at 0.",
    applied_reading: "power of 1 / gamma, white at 200 cd/m2, black at 0",
    record: "docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md",
    relied_on: ReliedOn::PngGammaContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const PQ_AT_ITS_ABSOLUTE_LUMINANCE: Interpretation = Interpretation {
    id: "pq-at-its-absolute-luminance",
    summary: "PQ content is measured at the luminance the PQ curve of ITU-R BT.2100 codes, up to 10,000 cd/m2, with no tone mapping and with its HDR metadata ignored.",
    applied_reading: "the luminance the PQ curve codes, with no tone mapping",
    record: "docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md",
    relied_on: ReliedOn::PqContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const HLG_ON_A_1000_CD_M2_DISPLAY: Interpretation = Interpretation {
    id: "hlg-on-a-1000-cd-m2-display",
    summary: "HLG content is measured on the ITU-R BT.2100 reference display with its peak at 1,000 cd/m2, black at 0 and a system gamma of 1.2 on the luminance of each pixel.",
    applied_reading: "the BT.2100 reference display with its peak at 1,000 cd/m2",
    record: "docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md",
    relied_on: ReliedOn::HlgContent,
    lenient: Lenient::NeedsASecondStage(Stage::Photometry),
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const HDR_LIMITS_FROM_ITU_R: Interpretation = Interpretation {
    id: "hdr-limits-from-itu-r",
    summary: "The text has no rule for HDR content and states its limits for a screen of 200 cd/m2, so PQ and HLG content gets the limits ITU-R BT.1702-3 Annex 1 Guideline 1 gives HDR programmes: a change of 20 cd/m2 or more with the darker state below 160 cd/m2, and from 160 cd/m2 on a Michelson contrast of more than 1/17.",
    applied_reading: "the HDR limits of ITU-R BT.1702-3: from 160 cd/m2 on, a Michelson contrast of more than 1/17",
    record: "docs/adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md",
    relied_on: ReliedOn::HdrContent,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::LUMINANCE_FLASHES.union(Findings::PATTERNS),
};

pub(super) const HDR_LIMITS_OF_THE_UNDERSTANDING_PAGE: Interpretation = Interpretation {
    id: "hdr-limits-of-the-understanding-page",
    summary: "HDR content gets the limits the Understanding page for 2.3.1 takes from ITU-R BT.1702: a change of 20 cd/m2 or more with the darker state below 160 cd/m2, and above that a Michelson contrast of 1/17 or greater, as the page words it.",
    applied_reading: "from 160 cd/m2 on, a Michelson contrast of 1/17 or greater",
    record: "docs/adr/0042-photometric-model-per-standard-and-content-type.md",
    relied_on: ReliedOn::HdrContent,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::LUMINANCE_FLASHES,
};

pub(super) const TRANSITION_WITHIN_66_MS: Interpretation = Interpretation {
    id: "transition-within-66-ms",
    summary: "A transition is a new high or low of a pixel that reaches the critical difference at most 66 ms after the first frame that shows the change.",
    applied_reading: "a new high or low that reaches the critical difference within 66 ms of the first frame that shows the change",
    record: "docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::FLASHES.union(Findings::SCENE_CHANGES),
};

/// WCAG's explicit adjacent-extrema definition governs luminance. The
/// borrowed duration remains an interpretation for red only, see ADR 0235.
pub(super) const QUALIFIED_LUMINANCE_EXTREMA: Interpretation = Interpretation {
    id: "luminance-extrema-ignore-subcritical-reversals",
    summary: "WCAG luminance changes have no duration cutoff. A reversal changes the tracked direction only when it reaches the critical difference from the current extreme; smaller reversals preserve the larger excursion.",
    applied_reading: "turning points are separated by the critical difference, without a duration cutoff",
    record: "docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::LUMINANCE_FLASHES,
};

pub(super) const RED_TRANSITION_WITHIN_66_MS: Interpretation = Interpretation {
    id: "red-transition-within-66-ms",
    summary: "WCAG red detection uses a borrowed 66 ms limit for sampled comparisons. Two more readings follow synchronized coarse areas without a limit of time: one through successive extrema of one linear-light RGB component, one between successive turning points of the red share R/(R+G+B). All three require exactly one saturated-red endpoint and use entering or leaving saturated red as direction, and each counts alone. The reading of the red share measures a change from the colour at a turning point. Colours passed on the way to that turning point are not compared, even where one lies farther from the new colour. This reading keeps two counts. In one, a reversal of the share that is no red transition starts the sequence again. In the other, it changes nothing. The larger count decides.",
    applied_reading: "independent counts from sampled colour changes, synchronized single-channel excursions and synchronized excursions between turning points of the red share",
    record: "docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md",
    applies_to: Findings::RED_FLASHES,
    ..TRANSITION_WITHIN_66_MS
};

/// The four broadcast texts name no time for a transition, see ADR 0325.
pub(super) const TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS: Interpretation =
    Interpretation {
        id: "transitions-within-66-ms-or-between-turning-points",
        summary: "The text names no time for a transition. Luminance transitions are counted in two ways, apart: a new high or low that reaches the critical difference at most 66 ms after the first frame that shows the change, and a change that reaches the critical difference from the pixel's last turning point, however long it takes, where a reversal smaller than the critical difference keeps the turning point. A frame fails when either count breaks the limit. The two counts are not added.",
        applied_reading: "transitions within 66 ms and transitions between turning points counted apart, the count that breaks the limit deciding",
        record: "docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md",
        relied_on: ReliedOn::Always,
        lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
        applies_to: Findings::LUMINANCE_FLASHES,
    };

/// Red under the four broadcast texts, see ADR 0325.
pub(super) const RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS: Interpretation = Interpretation {
    id: "red-transitions-run-between-turning-points",
    summary: "The text names no time for a red transition. Three readings count apart: sampled colour changes within 66 ms of the first frame that shows the change, excursions along one linear-light RGB component, and excursions between turning points of the red share R/(R+G+B). The last two have no limit of time, and a pixel counts in them only together with the pixels whose last seven transitions have the same origins and dates. All three require exactly one saturated-red endpoint and use entering or leaving saturated red as direction. The reading of the red share keeps two counts. In one, a reversal of the share that is no red transition starts the sequence again. In the other, it changes nothing. The larger count decides.",
    applied_reading: "independent counts from sampled colour changes, synchronized single-channel excursions and synchronized excursions between turning points of the red share",
    record: "docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::RED_FLASHES,
};

/// The NHK/JBA guideline's scene changes keep the 66 ms, see ADR 0325, and
/// its inversions don't, see ADR 0530.
pub(super) const SCENE_CHANGE_WITHIN_66_MS: Interpretation = Interpretation {
    id: "scene-change-within-66-ms",
    summary: "A pixel takes part in a scene change with a change that reaches the strength at most 66 ms after the first frame that shows it. A change made in steps further apart is no scene change, even where the flash rule counts it as one transition between turning points, unless it is an inversion.",
    applied_reading: "a change that reaches the strength within 66 ms of the first frame that shows it",
    record: "docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::SCENE_CHANGES,
};

/// The guideline asks for an abrupt change of a scene change alone, see ADR 0530.
pub(super) const AN_INVERSION_COUNTS_HOWEVER_LONG_IT_TAKES: Interpretation = Interpretation {
    id: "an-inversion-counts-however-long-it-takes",
    summary: "The guideline limits inversions of the picture with strong contrast and abrupt scene changes, and asks for an abrupt change of the scene changes alone. A change between turning points in which at least 80% of the pixels pass the strength at one frame, and in which neither direction is 80% of the pixels, is an inversion when at least 80% of the pixels go the other way than in the change of the picture before it. It counts with the scene changes however long it takes, and so does the change it undoes. A slow change in one direction and a slow change to a new picture don't count.",
    applied_reading: "an inversion that undoes the change before it counts however long it takes",
    record: "docs/adr/0530-an-inversion-counts-however-long-it-takes.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::SlowInversionsLeftOut),
    applies_to: Findings::SCENE_CHANGES,
};

// Disclose the stricter reading without claiming a comparison we did not run.
// See docs/adr/0263-disclose-first-member-run-dating.md.
pub(super) const RUNS_IN_A_HALF_OPEN_SECOND: Interpretation = Interpretation {
    id: "runs-in-a-half-open-second",
    summary: "Consecutive transitions in one direction, each less than one second after the one before, count once, at the time of the first, and a transition exactly one second after another is outside its second. When the first change of a burst continues a run dated before the counting second, that change adds no run within the second. Counting each second from its own transitions is a stricter reading that is not evaluated. The evaluated lenient reading instead lets a direction persist without expiring. The analysis does not determine whether a pass depends on that earlier transition.",
    applied_reading: "a transition in the direction of the last one, a second or more later, starts a run",
    record: "docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::DirectionNeverExpires),
    applies_to: Findings::FLASHES.union(Findings::SCENE_CHANGES),
};

/// ITU-R's allowance for flashes whose leading edges are far enough apart,
/// see `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
pub(super) const PACING_FOLLOWS_FROM_THE_COUNT: Interpretation = Interpretation {
    id: "pacing-follows-from-the-count",
    summary: "The allowance for flashes whose leading edges are 360 ms apart at 50 Hz or 334 ms apart at 60 Hz has no test of its own, so a pixel fails on its count alone. That follows from the count when the rises and the falls are both that far apart. When only one direction is, seven transitions can fall within one second. Read leniently, a pixel whose runs in either direction are each at least 334 ms apart within the counting window is acceptable.",
    applied_reading: "the allowance applies only when the rises and the falls are both far enough apart",
    record: "docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::LeadingEdgesApart {
        apart: ITU_R_LEADING_EDGES_APART,
    }),
    applies_to: Findings::FLASHES,
};

/// Ofcom's allowance for flashes whose leading edges are 9 frames apart,
/// see `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
pub(super) const OFCOM_PACING_FOLLOWS_FROM_THE_COUNT: Interpretation = Interpretation {
    id: "ofcom-pacing-follows-from-the-count",
    summary: "The allowance for flashes whose leading edges are 9 frames apart has no test of its own, so a pixel fails on its count alone. That follows from the count when the rises and the falls are both 360 ms or more apart. When only one direction is, seven transitions can fall within one second. Read leniently, a pixel whose runs in either direction are each at least 360 ms apart within the counting window is acceptable.",
    applied_reading: "the allowance applies only when the rises and the falls are both far enough apart",
    record: "docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::LeadingEdgesApart {
        apart: OFCOM_LEADING_EDGES_APART,
    }),
    applies_to: Findings::FLASHES,
};

pub(super) const NINE_FRAMES_ARE_360_MS: Interpretation = Interpretation {
    id: "nine-frames-are-360-ms",
    summary: "Ofcom's allowance for flashes whose leading edges are 9 frames apart is read as 360 ms, 9 frames at 25 frames per second. At 30 frames per second, flashes whose rises and falls are both 9 frames (300 ms) apart fail once seven runs fall within one second. Read leniently, as 9 frames of the video, the allowance accepts them.",
    applied_reading: "the 9 frames are 360 ms, 9 frames at 25 frames per second",
    record: "docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::LeadingEdgesFramesApart {
        frames: OFCOM_LEADING_EDGES_FRAMES_APART,
    }),
    applies_to: Findings::FLASHES,
};

pub(super) const GUIDELINE_1_DECIDES_THE_BRIGHT_IMAGE_BOUNDARY: Interpretation = Interpretation {
    id: "guideline-1-decides-the-bright-image-boundary",
    summary: "From a darker image of 160 cd/m2 on, a transition of PQ or HLG content needs a Michelson contrast of more than 1/17, as Annex 1 Guideline 1 says, not the 1/17 or more of the note under Figure 3 of Annex 2, and SDR content has no transition there.",
    applied_reading: "from 160 cd/m2 on, a Michelson contrast of more than 1/17",
    record: "docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::LUMINANCE_FLASHES.union(Findings::PATTERNS),
};

/// The reading the analysis adds to a synchronized red failure under a rule
/// set whose leading-edge allowance has an evaluated lenient reading, see
/// `docs/adr/0280-count-synchronized-single-channel-red-excursions.md`.
pub const SYNCHRONIZED_RED_PACING: Interpretation = Interpretation {
    id: "leading-edge-spacing-on-synchronized-red",
    summary: "The configured leading-edge allowance is evaluated on sampled flashes. Applying it to the same pixels through a synchronized red sequence needs a separate count.",
    applied_reading: "the synchronized red sequence exceeds the transition limit in one second",
    record: "docs/adr/0280-count-synchronized-single-channel-red-excursions.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::Counting),
    applies_to: Findings::RED_FLASHES,
};

pub(super) const FLASH_AREA_IS_COUNTED_PER_PIXEL: Interpretation = Interpretation {
    id: "flash-area-is-counted-per-pixel",
    summary: "The flash area is the pixels that each saw more transitions within one second than the limit, whether or not they changed at the same time.",
    applied_reading: "the pixels that each saw too many transitions within one second, at any time in it",
    record: "docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::Counting),
    applies_to: Findings::FLASHES,
};

impl Interpretation {
    pub(crate) fn is_sampled_flash_area(&self) -> bool {
        self.id == FLASH_AREA_IS_COUNTED_PER_PIXEL.id
            || self.id == WCAG_FLASH_AREA_IS_COUNTED_PER_PIXEL.id
    }
}

pub(super) const WCAG_FLASH_AREA_IS_COUNTED_PER_PIXEL: Interpretation = Interpretation {
    id: "wcag-concurrent-flash-area",
    summary: "Each pixel must exceed the transition count within one second. The area check covers that whole second and any earlier pictures needed for the lookback of admitted sampled transitions of the same kind. Regions flashing out of step add up unless every RGB change anywhere in the picture during that interval fits in two successive rectangles at or below the field area limit. A gradual luminance transition measured from an earlier extreme keeps the per-pixel count.",
    applied_reading: "per-pixel counts with a bound on the area of successive bursts",
    record: "docs/adr/0282-bound-wcag-area-for-sequential-bursts.md",
    ..FLASH_AREA_IS_COUNTED_PER_PIXEL
};

/// The note of step 4 of the four-step procedure on a failure that can come
/// from motion. seizurecheck cannot tell which failures do. The wording says what
/// balances, that all of it counts, that a failure from motion alone may be
/// a false alarm, and that flashing is real where an area lights up and goes
/// dark in place. It never says that a failure is motion, see
/// `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`
/// and
/// `docs/adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md`.
pub(crate) const MOTION_COUNTS_AS_FLASHING: Interpretation = Interpretation {
    id: "motion-counts-as-flashing",
    summary: "Transitions are balanced where about as many pixels turned brighter as darker in the same frame. Motion makes such transitions: a pan, scrolling text or a moving object. So do areas that flash in opposite directions, such as words that turn from black to white while their background turns from white to black, or lights that are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts all of them as flashing, so the verdict is a fail either way. Where motion alone made them, the failure may be a false alarm. Where an area lights up and goes dark in place, the flashing is real. The still frames of the HTML report show which it is.",
    applied_reading: "motion counts as flashing",
    record: "docs/adr/0140-motion-stays-in-the-flash-count.md",
    relied_on: ReliedOn::ManyTransitionsBalanced,
    lenient: Lenient::NoLenientReading,
    applies_to: Findings::LUMINANCE_FLASHES,
};

/// The reading under which a flash on an object that moves fails, although too
/// few pixels see enough of it.
pub(super) const A_FLASH_THAT_MOVES_COUNTS: Interpretation = Interpretation {
    id: "a-flash-that-moves-counts",
    summary: "Changes that brighten and darken the picture in turn, or that turn it to a saturated red and away from it in turn, count as one row of transitions when more than half of each lies in the place of the one before, or in the place the object has moved to since. Each of them must be over the area limit on its own. So a flash on an object that moves across the picture fails, although too few pixels see enough of it. The texts limit how much of the picture changes at once and how often. They do not say whether each change must be in the same place.",
    applied_reading: "a flash that moves across the picture counts as one flash",
    record: "docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md",
    relied_on: ReliedOn::MovingFlashFound,
    lenient: Lenient::Evaluated(LenientReading::EachPixelAlone),
    applies_to: Findings::FLASHES,
};

pub(super) const THE_WHOLE_FRAME_IS_ANALYSED: Interpretation = Interpretation {
    id: "the-whole-frame-is-analysed",
    summary: "The displayed screen area is the whole frame, with no border trimmed for overscan.",
    applied_reading: "the whole frame, with no border trimmed for overscan",
    record: "docs/adr/0036-analyse-the-whole-frame.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NoLenientReading,
    applies_to: Findings::EVERY_FAILURE,
};

pub(super) const FAST_FLASHES_MERGE: Interpretation = Interpretation {
    id: "fast-flashes-merge",
    summary: "A second can fail with 7 to 129 runs per pixel or with at least 7 after merging nearby runs in the same direction. Each count must exceed the area limit on its own.",
    applied_reading: "either the plain count or the count after merging fast flashes can fail",
    record: "docs/adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md",
    relied_on: ReliedOn::FastFlashesMerged,
    lenient: Lenient::NeedsASecondStage(Stage::Counting),
    applies_to: Findings::FLASHES,
};

pub(super) const RED_FLASH_BY_THE_ISO_DEFINITION: Interpretation = Interpretation {
    id: "red-flash-by-the-iso-definition",
    summary: "A transition to or from a saturated red is measured as ISO 9241-391 defines it: a red share of at least 0.8 against a colour more than 0.2 away on the CIE 1976 u'v' diagram, within the count and area limits of luminance flashes.",
    applied_reading: "ISO's red flash definition, within the limits of luminance flashes",
    record: "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::NoRedRule),
    applies_to: Findings::RED_FLASHES,
};

pub(super) const RED_ON_LINEAR_LIGHT_COUNTED_APART: Interpretation = Interpretation {
    id: "red-on-linear-light-counted-apart",
    summary: "The red share and the chromaticity come from linear light in the content's own primaries, and red flashes are counted apart from luminance flashes.",
    applied_reading: "red share and chromaticity from linear light, red flashes counted apart",
    record: "docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::RED_FLASHES,
};

pub(super) const RED_SHARE_IN_BT709_PRIMARIES: Interpretation = Interpretation {
    id: "red-share-in-bt709-primaries",
    summary: "The red rule is read a second time with the red share of the same light in BT.709 primaries, converted with a matrix in units of 1/65,536, so that light that is a saturated red in a BT.709 file is one in this content too, up to the rounding of the light and of that matrix. The two readings are counted apart, each with one saturated red and one colour that is none in a red transition, and a frame fails when it fails under either. Two colours that are saturated reds in BT.709 primaries only make no red transition between them.",
    applied_reading: "red share read in BT.709 primaries too",
    record: "docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md",
    relied_on: ReliedOn::RedShareInBt709Primaries,
    lenient: Lenient::Evaluated(LenientReading::RedShareInOwnPrimariesAlone),
    applies_to: Findings::RED_FLASHES,
};

pub(super) const RED_AGAINST_BLACK_COUNTS: Interpretation = Interpretation {
    id: "red-against-black-counts",
    summary: "Black has no chromaticity, so a change between a saturated red and black is a red transition whatever the colours.",
    applied_reading: "a change between saturated red and black is a red transition",
    record: "docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md",
    relied_on: ReliedOn::RedAgainstBlack,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::RED_FLASHES,
};

pub(super) const FAST_FLASHES_WITHIN_15_MS_MERGE: Interpretation = Interpretation {
    id: "fast-flashes-within-15-ms-merge",
    summary: "A transition 15 ms or less after the newest counted one in the same direction adds no transition and takes that one's place, so fast flashes count as two transitions together with slower flashes around them.",
    applied_reading: "a transition 15 ms or less after the last counted one takes its place",
    record: "docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md",
    relied_on: ReliedOn::FastFlashesMerged,
    lenient: Lenient::NeedsASecondStage(Stage::Counting),
    applies_to: Findings::FLASHES,
};

pub(super) const TRANSITIONS_PASS_A_SYNCHRONY_GATE: Interpretation = Interpretation {
    id: "transitions-pass-a-synchrony-gate",
    summary: "A transition counts at its pixel when the pixels that change in the same direction within 20 ms of it reach the area threshold in some window around that pixel, and the video fails when any pixel then counts more transitions within one second than the limit.",
    applied_reading: "a transition counts when changes in its direction within 20 ms fill the area in a window",
    record: "docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const WINDOW_SCALES_WITH_THE_FRAME: Interpretation = Interpretation {
    id: "window-scales-with-the-frame",
    summary: "Without a stated viewing condition the video is taken to fill a display of 1920 by 1080 CSS pixels: the 10 degree field of the area limit is scaled to the frame, its window is the field rounded up to whole pixels, and every position of the window is measured against the field's share.",
    applied_reading: "the window scaled to a display of 1920 by 1080 CSS pixels",
    record: "docs/adr/0049-flash-area-windows-scale-with-the-frame.md",
    relied_on: ReliedOn::DefaultViewingCondition,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const WINDOW_SCALES_WITH_THE_SIZE_SHOWN_AT: Interpretation = Interpretation {
    id: "window-scales-with-the-size-shown-at",
    summary: "With a size shown at, the video is taken to fill that many CSS pixels on a page: the rule set's 10 degree field in CSS pixels is scaled from that size to the frame, its window is the field rounded up to whole pixels, and every position of the window is measured against the field's share.",
    applied_reading: "the window scaled to the size the page shows the video at",
    record: "docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md",
    relied_on: ReliedOn::ShownAt,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const TEN_DEGREE_FIELD_AS_THE_KNOWN_DISPLAY_RECTANGLE: Interpretation = Interpretation {
    id: "ten-degree-field-as-the-known-display-rectangle",
    summary: "With a stated viewing condition the window of the area limit is the rectangle that WCAG technique G176 gives for a display of known size and distance: 0.1745 times the viewing distance wide and 0.1309 times it high, 10 by 7.5 degrees, on the stated screen, which the video fills as far as its shape allows.",
    applied_reading: "the 10 by 7.5 degree rectangle of technique G176",
    record: "docs/adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md",
    relied_on: ReliedOn::StatedViewingCondition,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const TEN_DEGREE_FIELD_AS_A_SQUARE: Interpretation = Interpretation {
    id: "ten-degree-field-as-a-square",
    summary: "With a stated viewing condition the window of the area limit is a square with the pixel area of a circle of 10 degrees, seen head-on at the stated distance on the stated screen, which the video fills as far as its shape allows.",
    applied_reading: "a square with the area of a circle of 10 degrees",
    record: "docs/adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md",
    relied_on: ReliedOn::StatedViewingCondition,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const TEN_DEGREE_FIELD_ALSO_AS_TALL_AS_THE_CIRCLE: Interpretation = Interpretation {
    id: "ten-degree-field-also-as-tall-as-the-circle",
    summary: "With a stated viewing condition the area limit also holds in a rectangle as high as a circle of 10 degrees and of its area, 0.1374 by 0.1750 times the viewing distance, standing up and, for the Trace Center 2024 proposal, lying down: a narrow column or band through the middle of the round field fills a quarter of it before it fills a quarter of the rule set's own window.",
    applied_reading: "also a rectangle as high as the 10 degree circle, with its area",
    record: "docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md",
    relied_on: ReliedOn::StatedViewingCondition,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const FLASH_WINDOWS_FROM_BOTH_ENDS_OF_A_RANGE: Interpretation = Interpretation {
    id: "flash-windows-from-both-ends-of-a-range",
    summary: "With a stated range of viewing distances the area limit holds in the windows of a 10 degree field seen from the nearest distance and in those seen from the farthest, and a frame fails when it fails in any of them. Each window takes an angle, such as the 0.1 degree of WCAG's fine patterns, from its own distance. No window is measured from a distance between the two.",
    applied_reading: "the windows from the nearest and from the farthest distance",
    record: "docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md",
    relied_on: ReliedOn::DistanceRange,
    lenient: Lenient::NeedsASecondStage(Stage::WindowSearch),
    applies_to: Findings::FLASHES,
};

pub(super) const FINE_BALANCED_PATTERNS_DO_NOT_COUNT: Interpretation = Interpretation {
    id: "fine-balanced-patterns-do-not-count",
    summary: "A transition did not count because it lies in no square of 0.1 degree that changes in one direction and the rising and falling transitions within 0.2 degree around it differ by a quarter of their number or less. The limit of a quarter has no published source: with every transition counted the verdict could be a fail.",
    applied_reading: "a transition in a fine balanced pattern does not count",
    record: "docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md",
    relied_on: ReliedOn::FinePatternDropped,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::LUMINANCE_FLASHES,
};

pub(super) const PERCENTAGES_ARE_SHARES_OF_THE_SDR_PEAK: Interpretation = Interpretation {
    id: "percentages-are-shares-of-the-sdr-peak",
    summary: "On SDR content, and on PQ and HLG content whose every pixel in the frames analysed stays at or below 200 cd/m2, the 10 and 20 percent of the guideline are 20 and 40 cd/m2, shares of the 200 cd/m2 peak of its note 1 and the numbers of its own reading for HDR content, with no condition on the darker state.",
    applied_reading: "10 and 20 percent are 20 and 40 cd/m2",
    record: "docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md",
    relied_on: ReliedOn::SdrNumbers,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::LUMINANCE_FLASHES
        .union(Findings::SCENE_CHANGES)
        .union(Findings::PATTERNS),
};

pub(super) const HDR_READING_FOR_PQ_AND_HLG_CONTENT: Interpretation = Interpretation {
    id: "hdr-reading-for-pq-and-hlg-content",
    summary: "PQ and HLG content with a pixel above 200 cd/m2 in any frame analysed gets the guideline's reading for HDR content: with a darker state below 160 cd/m2 a transition is a change of 20 cd/m2 or more and a strong change is one above 40 cd/m2, and from 160 cd/m2 on they are changes above 1/8 and above 1/4 of the darker state. One pixel is enough: content that stays at or below 200 cd/m2 gets the numbers for SDR content.",
    applied_reading: "the guideline's HDR reading once one pixel goes above 200 cd/m2",
    record: "docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md",
    relied_on: ReliedOn::HdrNumbers,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::LUMINANCE_FLASHES
        .union(Findings::SCENE_CHANGES)
        .union(Findings::PATTERNS),
};

pub(super) const RELAXED_TIER_ABOVE_THREE_FLASHES: Interpretation = Interpretation {
    id: "relaxed-tier-above-three-flashes",
    summary: "The relaxed tier allows more than 3 luminance flashes within one second on more than a quarter of the frame. A single red transition under either red test at any pixel in that flash area during the same second rules out the relaxed tier (ADR 0407). The 3-flash limit then applies even if the red flashes alone stay within their limits. The tier limits the area with more than 5 flashes within one second to a quarter of the frame. The same area limit applies separately to runs of transitions above 40 cd/m2. On HDR content with a darker state of 160 cd/m2 or more, a quarter of the darker state replaces 40 cd/m2. The flashing must last no more than 2 seconds from the first transition of its first second to its latest.",
    applied_reading: "more than 3 flashes pass within the relaxed tier",
    record: "docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md",
    relied_on: ReliedOn::RelaxedTier,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::LUMINANCE_FLASHES,
};

pub(super) const RELAXED_DURATION_FROM_THE_START_OF_THE_SECOND: Interpretation = Interpretation {
    id: "relaxed-duration-from-the-start-of-the-second",
    summary: "Where a pixel had more than 11 transitions within the second in which flashing first exceeded 3 flashes on more than a quarter of the frame, the 2 seconds of the relaxed tier run from the first frame of that second.",
    applied_reading: "a full ring dates the flashing from the first frame of its second",
    record: "docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md",
    relied_on: ReliedOn::RelaxedDurationFromTheStartOfTheSecond,
    lenient: Lenient::Evaluated(LenientReading::DurationFromTheOldestRun),
    applies_to: Findings::LUMINANCE_FLASHES,
};

pub(super) const SCENE_CHANGE_ON_MOST_OF_THE_FRAME: Interpretation = Interpretation {
    id: "scene-change-on-most-of-the-frame",
    summary: "A scene change is a frame in which at least 80% of the pixels have a transition above 40 cd/m2 or, on HDR content with a darker state of 160 cd/m2 or more, above a quarter of the darker state, and scene changes are counted like the transitions of one pixel: consecutive ones in which at least 80% of the pixels go in the same direction count once. An inversion, in which parts of the picture go opposite ways and neither is 80% of the pixels, counts every time.",
    applied_reading: "80% of the pixels with a strong transition, counted like one pixel, and every inversion",
    record: "docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::TransitionDetection),
    applies_to: Findings::SCENE_CHANGES,
};

pub(super) const RED_HAS_NO_RELAXED_TIER: Interpretation = Interpretation {
    id: "red-has-no-relaxed-tier",
    summary: "Red flashes fail above 3 within one second on more than a quarter of the frame, with no relaxed tier, because the guideline asks for particular care with red.",
    applied_reading: "red flashes fail above 3 within one second",
    record: "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md",
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::Counting),
    applies_to: Findings::RED_FLASHES,
};
// The interpretations of the pattern check, in the order of the table "Interpretations and what
// decided them" in docs/architecture/pattern-model.md.

const ADR_0093: &str =
    "docs/adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md";
const ADR_0094: &str =
    "docs/adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md";
const ADR_0095: &str = "docs/adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md";
const ADR_0096: &str = "docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md";
const ADR_0097: &str = "docs/adr/0097-checkerboards-are-not-counted.md";
const ADR_0098: &str =
    "docs/adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md";
const ADR_0099: &str = "docs/adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md";
const ADR_0100: &str = "docs/adr/0100-pattern-motion-classes-from-polarity-flips.md";
const ADR_0167: &str =
    "docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md";
const ADR_0175: &str =
    "docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md";
const ADR_0176: &str = "docs/adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md";
const ADR_0177: &str =
    "docs/adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md";
const ADR_0179: &str = "docs/adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md";

/// The reading of `four-rule-sets-judge-patterns` under a rule set whose
/// text gives the pattern rule without its numbers, the rule sets where
/// leaving the rule out is a lenient reading.
pub(super) const PATTERN_RULE_WITH_NUMBERS_FROM_OUTSIDE: &str =
    "the pattern rule applies with numbers from outside its text";

pub(super) const FOUR_RULE_SETS_JUDGE_PATTERNS: Interpretation = Interpretation {
    id: "four-rule-sets-judge-patterns",
    summary: "ITU-R, Ofcom, ISO and NHK/JBA judge regular patterns: their texts have a pattern rule.",
    applied_reading: "the pattern rule applies",
    record: ADR_0093,
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::PatternRuleLeftOut),
    applies_to: Findings::PATTERNS,
};

pub(super) const NHK_JBA_PATTERN_NUMBERS_FROM_ITU_R: Interpretation = Interpretation {
    id: "nhk-jba-pattern-numbers-from-itu-r",
    summary: "Rule 3 asks that regular patterns not take up most of the screen and gives no numbers, so ITU-R's apply: more than 5 stripe pairs over more than 40% of the frame for a stationary pattern and more than 25% for a changing one.",
    applied_reading: "ITU-R's 40% and 25% of the frame",
    record: ADR_0093,
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::PatternOverMostOfTheFrame {
        area: MORE_THAN_HALF_OF_THE_FRAME,
    }),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_RECOMMENDATION_IS_A_FAILURE: Interpretation = Interpretation {
    id: "pattern-recommendation-is-a-failure",
    summary: "A pattern over the limits of 5.3, which is a recommendation, is a failure, and the failure says that the clause is a recommendation.",
    applied_reading: "a breach of 5.3 is a failure",
    record: ADR_0093,
    relied_on: ReliedOn::Always,
    lenient: Lenient::Evaluated(LenientReading::PatternBreachIsAWarning),
    applies_to: Findings::PATTERNS,
};

pub(super) const STRIPES_DIFFER_BY_THE_FLASH_CRITICAL_DIFFERENCE: Interpretation = Interpretation {
    id: "stripes-differ-by-the-flash-critical-difference",
    summary: "Two neighbouring stripes count when their luminances differ by the rule set's critical difference for a flash.",
    applied_reading: "stripes differ by the flash critical difference",
    record: ADR_0094,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const EVERY_EDGE_NEEDS_THE_CRITICAL_DIFFERENCE: Interpretation = Interpretation {
    id: "every-edge-needs-the-critical-difference",
    summary: "Every edge of a pattern must reach the critical difference on its own, and the stripes of one pattern need not have equal luminance.",
    applied_reading: "every edge reaches the critical difference on its own",
    record: ADR_0094,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const CLEARLY_DISCERNIBLE_IS_DIFFERENCE_AND_BAND: Interpretation = Interpretation {
    id: "clearly-discernible-is-difference-and-band",
    summary: "A stripe is clearly discernible when it differs critically from its neighbours and its width lies in the band of 0.41 to 18.5 cycles per degree.",
    applied_reading: "critical difference and the band",
    record: ADR_0094,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_BAND_0_41_TO_18_5_CYCLES_PER_DEGREE: Interpretation = Interpretation {
    id: "pattern-band-0-41-to-18-5-cycles-per-degree",
    summary: "Stripe pairs count between 0.41 and 18.5 cycles per degree of the viewer's vision, where the risk curve of Wilkins, Emmett and Harding (2005) is above zero, all with the same weight.",
    applied_reading: "0.41 to 18.5 cycles per degree",
    record: ADR_0095,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_DEFAULT_VIEWING_DISTANCE: Interpretation = Interpretation {
    id: "pattern-default-viewing-distance",
    summary: "Without a stated viewing condition the video fills a 1920 x 1080 display seen from 3 to 9 picture heights. The fine end of the pattern band is taken from 3 picture heights and the coarse end from 9, so a stripe pair counts when it lies in the band from any distance between the two.",
    applied_reading: "3 to 9 picture heights",
    record: "docs/adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md",
    relied_on: ReliedOn::DefaultViewingCondition,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_DISTANCE_AT_A_SIZE_SHOWN_AT: Interpretation = Interpretation {
    id: "pattern-distance-at-a-size-shown-at",
    summary: "With a size shown at, the page is taken to be on a 1920 x 1080 display seen from 3 to 9 of its heights, 3,240 to 9,720 CSS pixels, and the video fills the size shown at. The fine end of the pattern band is taken from the nearest distance and the coarse end from the farthest.",
    applied_reading: "3,240 to 9,720 CSS pixels",
    record: "docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md",
    relied_on: ReliedOn::ShownAt,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_COARSE_END_ON_A_16_9_SCREEN: Interpretation = Interpretation {
    id: "pattern-coarse-end-on-a-16-9-screen",
    summary: "A screen stated by its diagonal can have another shape than the video. The fine end of the pattern band is taken from the picture of the video's own shape at that diagonal, the largest any screen of the diagonal shows, and the coarse end from the video on a 16:9 screen of that diagonal turned the other way, standing upright for a landscape video and lying for a vertical one, where the picture is smaller and its stripes look finer.",
    applied_reading: "coarse end on a 16:9 screen turned the other way",
    record: "docs/adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md",
    relied_on: ReliedOn::ScreenDiagonal,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_BAND_OVER_A_RANGE_OF_DISTANCES: Interpretation = Interpretation {
    id: "pattern-band-over-a-range-of-distances",
    summary: "With a stated range of viewing distances the fine end of the pattern band is taken from the nearest distance and the coarse end from the farthest, so a stripe pair counts when it lies in the band from any distance between the two.",
    applied_reading: "every distance of the stated range",
    record: "docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md",
    relied_on: ReliedOn::DistanceRange,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_BAND_ENDS_WIDENED: Interpretation = Interpretation {
    id: "pattern-band-ends-widened",
    summary: "The ends of the band are widened for stripes at an angle to the scan lines and for the rounding of the period, so no stripe inside the band is missed.",
    applied_reading: "band ends widened for the scan angle and the rounding",
    record: ADR_0095,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERNS_ARE_CHAINS_OF_EDGES: Interpretation = Interpretation {
    id: "patterns-are-chains-of-edges",
    summary: "A pattern is a chain of edges of similar spacing along rows, columns or a diagonal, and its pairs are the edges of the chain counted in twos.",
    applied_reading: "chains of edges of similar spacing",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NoLenientReading,
    applies_to: Findings::PATTERNS,
};

pub(super) const PERIODS_MAY_DIFFER_BY_3_8: Interpretation = Interpretation {
    id: "periods-may-differ-by-3-8",
    summary: "Neighbouring periods of one chain may differ by one sample or by 3/8 of the longer one.",
    applied_reading: "neighbouring periods differ by one sample or 3/8",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const ANY_STRIPES_COUNT: Interpretation = Interpretation {
    id: "any-stripes-count",
    summary: "k stripes on a plain surround are k pairs, curved stripes count along a straight line, and every duty cycle and profile counts.",
    applied_reading: "any stripes count, k stripes on a plain surround are k pairs",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const STRIPES_CONTINUE_ON_THE_NEXT_LINE: Interpretation = Interpretation {
    id: "stripes-continue-on-the-next-line",
    summary: "Stripes count in a tile where 7/10 of the pixels with a chain have a neighbour across the stripe with a chain of the same polarity, which noise does not have.",
    applied_reading: "7/10 of the pixels with a chain continue on the next line",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const A_STRIPE_THE_FRAME_EDGE_CUTS_COUNTS: Interpretation = Interpretation {
    id: "a-stripe-the-frame-edge-cuts-counts",
    summary: "A stripe that the frame's edge cuts counts as a stripe when it is no wider than the next stripe of its sense and its period is similar to the next one.",
    applied_reading: "a stripe the frame edge cuts counts",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const NO_KIND_OF_PICTURE_IS_EXEMPT: Interpretation = Interpretation {
    id: "no-kind-of-picture-is-exempt",
    summary: "Fences, blinds, brick and striped cloth count like any other pattern when they meet the limits, because the texts name no exception.",
    applied_reading: "fences, blinds, brick and cloth count",
    record: ADR_0096,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NoLenientReading,
    applies_to: Findings::PATTERNS,
};

pub(super) const CHECKERBOARDS_ARE_NOT_COUNTED: Interpretation = Interpretation {
    id: "checkerboards-are-not-counted",
    summary: "Checkerboards are not counted, as ISO 9241-391 says in note 2 to 5.3.",
    applied_reading: "checkerboards are not counted",
    record: ADR_0097,
    relied_on: ReliedOn::Always,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::PATTERNS,
};

pub(super) const A_CHECKERBOARD_HAS_CROSSING_CHAINS: Interpretation = Interpretation {
    id: "a-checkerboard-has-crossing-chains",
    summary: "A tile is a checkerboard when half of its pixels with a chain have chains of close period along rows and columns, and half along both diagonals.",
    applied_reading: "half the chains along rows and columns, half along both diagonals",
    record: ADR_0097,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const A_PATTERN_COUNTS_AFTER_HALF_A_SECOND: Interpretation = Interpretation {
    id: "a-pattern-counts-after-half-a-second",
    summary: "A pattern counts once it has been on screen for 0.5 s, the time ISO 9241-391 states in 5.3 d).",
    applied_reading: "a pattern counts after 0.5 s on screen",
    record: ADR_0098,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const A_SHORT_ABSENCE_MAKES_A_FLASHING_PATTERN: Interpretation = Interpretation {
    id: "a-short-absence-makes-a-flashing-pattern",
    summary: "A pattern that is gone for less than 0.5 s keeps its time on screen, and its return makes it a flashing pattern, which is a changing one, unless the sums of grey code values around its edges show its stripes unchanged.",
    applied_reading: "a gap under 0.5 s keeps the time on screen",
    record: ADR_0098,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERN_AREA_IS_ONE_CONNECTED_PATTERN: Interpretation = Interpretation {
    id: "pattern-area-is-one-connected-pattern",
    summary: "The area limit applies to the pixels of each connected pattern as a share of the whole frame, and separate patterns are not added up.",
    applied_reading: "each connected pattern on its own",
    record: ADR_0099,
    relied_on: ReliedOn::Always,
    lenient: Lenient::AppliedIsLenient,
    applies_to: Findings::PATTERNS,
};

pub(super) const PATTERNS_ARE_ONE_WHEN_TILES_TOUCH: Interpretation = Interpretation {
    id: "patterns-are-one-when-tiles-touch",
    summary: "Pattern pixels belong to one pattern when their tiles, 16 pixels a side at 1920 x 1080, share a side.",
    applied_reading: "one pattern where tiles share a side",
    record: ADR_0099,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const MOTION_CLASSES_FROM_POLARITY_FLIPS: Interpretation = Interpretation {
    id: "motion-classes-from-polarity-flips",
    summary: "A tile is changing, flowing or stationary by the light-dark flips of its pattern pixels within 0.5 s, and a drift slower than about half a period per second is stationary.",
    applied_reading: "tile classes by light-dark flips within 0.5 s",
    record: ADR_0100,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const CHANGING_TILES_COUNT_TOWARD_THE_STATIONARY_LIMIT: Interpretation =
    Interpretation {
        id: "changing-tiles-count-toward-the-stationary-limit",
        summary: "The pixels of a pattern's changing tiles count toward the 40% limit of a stationary pattern together with its stationary tiles.",
        applied_reading: "changing tiles count toward the stationary limit",
        record: ADR_0100,
        relied_on: ReliedOn::Always,
        lenient: Lenient::Evaluated(LenientReading::ChangingTilesApart),
        applies_to: Findings::PATTERNS,
    };

pub(super) const AN_EDGE_TILE_COUNTS_TOWARD_THE_PATTERN_NEXT_TO_IT: Interpretation =
    Interpretation {
        id: "an-edge-tile-counts-toward-the-pattern-next-to-it",
        summary: "A tile that holds a pattern's last lines and fails the coherence test counts toward the pattern next to it when it passes the test together with one kept tile of that pattern.",
        applied_reading: "a tile that holds a pattern's last lines counts toward the pattern next to it when it passes the coherence test together with one kept tile",
        record: ADR_0175,
        relied_on: ReliedOn::Always,
        lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
        applies_to: Findings::PATTERNS,
    };

pub(super) const A_FLIP_THAT_KEEPS_BOTH_STRIPE_ENDS_IS_DEEP: Interpretation = Interpretation {
    id: "a-flip-that-keeps-both-stripe-ends-is-deep",
    summary: "A pixel that flips while its stripe keeps both its ends, as in a reversal of contrast, counts as a flip in the middle of its stripe, so the end tiles of a reversing pattern are changing.",
    applied_reading: "a flip whose stripe keeps both its ends is deep",
    record: ADR_0176,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const AN_END_TILE_IS_JUDGED_WITH_THE_TILE_AHEAD: Interpretation = Interpretation {
    id: "an-end-tile-is-judged-with-the-tile-ahead",
    summary: "A tile that is flowing by its own flips is changing when its flips and those of the next tile its stripes continue into go against its direction by more than a quarter.",
    applied_reading: "a flowing tile is judged with the tile its stripes continue into",
    record: ADR_0177,
    relied_on: ReliedOn::Always,
    lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
    applies_to: Findings::PATTERNS,
};

pub(super) const A_TILE_WHOSE_STRIPES_MOVE_TO_AND_FRO_IS_CHANGING: Interpretation =
    Interpretation {
        id: "a-tile-whose-stripes-move-to-and-fro-is-changing",
        summary: "A tile is changing when, counting a stripe as moved once both its ends moved the same way or its one end inside the pattern moved, at least half of its pattern pixels flipped or moved within 0.5 s, those flips and moves go against their main direction by more than a quarter, and its stripes changed width at most a quarter as often as both ends moved.",
        applied_reading: "a tile whose stripes move to and fro is changing",
        record: ADR_0179,
        relied_on: ReliedOn::Always,
        lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
        applies_to: Findings::PATTERNS,
    };

pub(super) const A_TILE_IS_CHANGING_WHEN_THE_EDGES_OF_ITS_NEIGHBOURHOOD_TURN: Interpretation =
    Interpretation {
        id: "a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn",
        summary: "A tile is changing when the edges of its stripes moved one way and later the other, each time together with the edges around them, when its stripes have no end nearer than 65,535 samples, or when its flips have a side and no edges moved with them. A turn does not count where the sums of grey code values around the edges show the stripes in place.",
        applied_reading: "a tile is changing when the edges of its neighbourhood turn, when its stripes have no end in reach, or when its flips have a side and no edges moved with them",
        record: ADR_0167,
        relied_on: ReliedOn::Always,
        lenient: Lenient::NeedsASecondStage(Stage::PatternCheck),
        applies_to: Findings::PATTERNS,
    };

pub(super) const HELD_TEXTURED_STRIPES: Interpretation = Interpretation {
    id: "held-textured-stripes",
    summary: "A repeated picture of equal-width upright or level stripes counts as a full-frame stationary pattern when every dark sample meets the contrast rule against the dimmest sample in each neighbouring light stripe.",
    applied_reading: "held full-frame stripes count when every dark sample meets the contrast rule",
    record: "docs/adr/0283-measure-full-frame-textured-stripes-in-held-pictures.md",
    relied_on: ReliedOn::HeldStripes,
    lenient: Lenient::Evaluated(LenientReading::ScanChainsAlone),
    applies_to: Findings::PATTERNS,
};

pub(super) const HELD_DOT_RECTANGLE: Interpretation = Interpretation {
    id: "held-dot-rectangle",
    summary: "A rectangle in a repeated picture contributes stationary pattern pixels when every sample agrees with one square lattice of disks and the scan finds connected dot rows within it.",
    applied_reading: "verified rows of held dots count inside their measured rectangle",
    record: "docs/adr/0285-measure-rows-inside-a-held-dot-rectangle.md",
    relied_on: ReliedOn::HeldDots,
    lenient: Lenient::Evaluated(LenientReading::WholeFrameDotProjection),
    applies_to: Findings::PATTERNS,
};

pub(super) const BOUNDED_FLAT_STRIPE_TURNS: Interpretation = Interpretation {
    id: "bounded-flat-stripe-turns",
    summary: "A mature pixel counts as changing where both its row and column place it between moving edges of a flat stripe on a run that reversed less than one second ago.",
    applied_reading: "bounded stripe turns on both axes count as changing",
    record: "docs/adr/0281-count-observed-turns-of-bounded-flat-stripes.md",
    relied_on: ReliedOn::BoundedStripeTurn,
    lenient: Lenient::Evaluated(LenientReading::TileMotionAlone),
    applies_to: Findings::PATTERNS,
};

/// The interpretations of a pattern rule whose text states neither the time on screen nor the
/// exemption of checkerboards: ITU-R and Ofcom.
pub(super) const PATTERN_INTERPRETATIONS: &[Interpretation] = &[
    FOUR_RULE_SETS_JUDGE_PATTERNS,
    STRIPES_DIFFER_BY_THE_FLASH_CRITICAL_DIFFERENCE,
    EVERY_EDGE_NEEDS_THE_CRITICAL_DIFFERENCE,
    CLEARLY_DISCERNIBLE_IS_DIFFERENCE_AND_BAND,
    PATTERN_BAND_0_41_TO_18_5_CYCLES_PER_DEGREE,
    PATTERN_DEFAULT_VIEWING_DISTANCE,
    PATTERN_DISTANCE_AT_A_SIZE_SHOWN_AT,
    PATTERN_COARSE_END_ON_A_16_9_SCREEN,
    PATTERN_BAND_OVER_A_RANGE_OF_DISTANCES,
    PATTERN_BAND_ENDS_WIDENED,
    PATTERNS_ARE_CHAINS_OF_EDGES,
    PERIODS_MAY_DIFFER_BY_3_8,
    ANY_STRIPES_COUNT,
    STRIPES_CONTINUE_ON_THE_NEXT_LINE,
    A_STRIPE_THE_FRAME_EDGE_CUTS_COUNTS,
    NO_KIND_OF_PICTURE_IS_EXEMPT,
    CHECKERBOARDS_ARE_NOT_COUNTED,
    A_CHECKERBOARD_HAS_CROSSING_CHAINS,
    A_PATTERN_COUNTS_AFTER_HALF_A_SECOND,
    A_SHORT_ABSENCE_MAKES_A_FLASHING_PATTERN,
    PATTERN_AREA_IS_ONE_CONNECTED_PATTERN,
    PATTERNS_ARE_ONE_WHEN_TILES_TOUCH,
    MOTION_CLASSES_FROM_POLARITY_FLIPS,
    CHANGING_TILES_COUNT_TOWARD_THE_STATIONARY_LIMIT,
    AN_EDGE_TILE_COUNTS_TOWARD_THE_PATTERN_NEXT_TO_IT,
    A_FLIP_THAT_KEEPS_BOTH_STRIPE_ENDS_IS_DEEP,
    AN_END_TILE_IS_JUDGED_WITH_THE_TILE_AHEAD,
    A_TILE_WHOSE_STRIPES_MOVE_TO_AND_FRO_IS_CHANGING,
    A_TILE_IS_CHANGING_WHEN_THE_EDGES_OF_ITS_NEIGHBOURHOOD_TURN,
    BOUNDED_FLAT_STRIPE_TURNS,
    HELD_TEXTURED_STRIPES,
    HELD_DOT_RECTANGLE,
];

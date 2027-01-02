//! The strong runs of the lines of a plane, without the lists of their edges.

/// Which lines of its groups a sift reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::pattern) enum Reads {
    EveryLine,
    /// The even rows and columns, and two of three diagonals: the lines of
    /// [`SampledPass`](super::SampledPass).
    Sampled,
    /// The lines that [`Sampled`](Self::Sampled) leaves out.
    Rest,
}

/// A strong run of a line, as [`in_band_fine_q`](super::in_band_fine_q) accepts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::pattern) struct Run {
    /// The [slot](crate::pattern::scan::Direction::slot) of the line.
    pub(in crate::pattern) slot: u16,
    /// The places of its first and its last edge, counted along the line. A stripe at an end that
    /// the side of the pattern cuts belongs to the run.
    pub(in crate::pattern) from: u16,
    pub(in crate::pattern) to: u16,
    /// Some of [`WIDE`](Self::WIDE), [`NARROW`](Self::NARROW) and [`FINE`](Self::FINE).
    pub(in crate::pattern) flags: u16,
}

impl Run {
    /// The line holds the run under the higher dark limit, or under the only one.
    pub(in crate::pattern) const WIDE: u16 = 1;
    /// The line holds the run under the lower dark limit.
    pub(in crate::pattern) const NARROW: u16 = 2;
    /// The period is fine enough for a pattern.
    pub(in crate::pattern) const FINE: u16 = 4;
}

/// The strong runs of a plane.
#[derive(Debug, Default)]
pub(in crate::pattern) struct Sifted {
    /// By [`Direction::index`](crate::pattern::scan::Direction::index). Those of one line and one
    /// dark limit come in their order along the line, the lines in any order.
    pub(in crate::pattern) runs: [Vec<Run>; 4],
    /// The rows that may hold a plateau under the higher dark limit: they have more than five
    /// edges, and four stripes after one another with the extremes `a`, `b`, `a`, `b`. Ascending.
    pub(in crate::pattern) plateau_rows: Vec<u16>,
}

#[cfg(target_arch = "x86_64")]
impl Sifted {
    /// Empties the lists, and keeps their memory.
    pub(super) fn clear(&mut self) {
        self.runs.iter_mut().for_each(Vec::clear);
        self.plateau_rows.clear();
    }
}

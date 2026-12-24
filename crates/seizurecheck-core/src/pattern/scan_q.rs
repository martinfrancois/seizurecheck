//! L1D-tiled biased-`i16` (`lum >> 8`) row-major pattern pre-scanner using native baseline SSE2
//! `PMINSW`/`PMAXSW` (8 lanes per XMM register) and 8-byte `EdgeQ` records.
//!
//! # Exactness Proof (SDR, `max_lum < 255 * 2^16`, `change = CHANGE_Q * 256`, `dark & 255 == 255`)
//! For every pixel `v < 255 * 2^16`, `u(v) = v >> 8` lies in `0..=65279`, and the biased mapping
//! `to_q(v) = (u(v) as i32 - 32767) as i16` is strictly order-preserving onto `-32767..=+32512`,
//! leaving `i16::MIN` (`-32768`) and `i16::MAX` (`+32767`) as disjoint sentinels for zero-overhead
//! 3-state directional SSE2 tracking:
//! - Unsampled lane: `(i16::MIN, i16::MAX)` (fixed point under `PMINSW`/`PMAXSW`).
//! - State 0 (no edge yet): `(running_min, running_max)`.
//! - State 1 (light stripe, last edge rising): `(i16::MAX, running_peak)`.
//! - State 2 (dark stripe, last edge falling): `(running_trough, i16::MIN)`.
//!
//! Therefore:
//! - `to_q(min(a, b)) == min(to_q(a), to_q(b))` and `to_q(max(a, b)) == max(to_q(a), to_q(b))`
//!   using single-cycle SSE2 `PMINSW`/`PMAXSW`.
//! - `lo <= dark` (when `dark & 255 == 255` or `dark == i32::MAX`) is **100% bit-exact** as
//!   `to_q(lo) <= dark_q`.
//! - Let `d = hi_q.wrapping_sub(lo_q) as u16 = u(hi) - u(lo)`.
//!   - `d <= CHANGE_Q - 1` proves `hi - lo <= CHANGE_Q * 256 - 1 < change` (no crossing).
//!   - `d >= CHANGE_Q + 1` proves `hi - lo >= CHANGE_Q * 256 + 1 > change` (exact crossing at `at`).
//!   - `d == CHANGE_Q` marks `lane.ambig = true`; that single line falls back to exact `u32`
//!     rescanning so zero crossings can ever be missed or fabricated.
//! - In `probe_q`, for `S = u(ext_q[k-1]) + u(ext_q[k])`, `2*u(s) >= S + 2` proves `2*s > before+after`
//!   and `2*u(s) + 2 <= S` proves `2*s < before+after`; any `2*u(s) in {S, S+1}` tie or candidate
//!   run returns `ProbeQ::NeedExact` to run exact `u32` refinement on that single line.

use std::sync::Arc;

use super::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::scan::{ChainLimits, SHORTEST_PERIOD_STEPS, within};
use super::scan_fast::{FastEdge, FastLaneLimits};
use crate::bands::{BAND_ROWS, Bands};
use crate::frame::Frame;
use crate::photometry::Photometer;

/// Exact `u32` luminance oracle for rare `< 0.5%` quantized ties, ambiguous rescans,
/// plateau verification, and dot-lattice projection without allocating an 8.3 MiB `u32` plane.
#[derive(Clone, Copy)]
pub(crate) enum ExactLuminance<'a> {
    Plane(&'a [u32]),
    Frame {
        frame: &'a Frame,
        photometer: &'a Photometer,
        width: usize,
        height: usize,
    },
}

impl<'a> ExactLuminance<'a> {
    #[inline]
    pub(crate) fn len(self) -> usize {
        match self {
            Self::Plane(p) => p.len(),
            Self::Frame { width, height, .. } => width * height,
        }
    }

    #[inline]
    pub(crate) fn plane_ptr(self) -> usize {
        match self {
            Self::Plane(p) => p.as_ptr() as usize,
            Self::Frame { frame, .. } => std::ptr::from_ref(frame) as usize,
        }
    }

    #[inline]
    pub(crate) fn get(self, idx: usize) -> u32 {
        match self {
            Self::Plane(p) => p[idx],
            Self::Frame {
                frame,
                photometer,
                width,
                ..
            } => Self::get_frame_pixel(frame, photometer, width, idx),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_frame_pixel(frame: &Frame, photometer: &Photometer, width: usize, idx: usize) -> u32 {
        let y = idx / width;
        let x = idx % width;
        if let Some(rgb8) = crate::conversion::rgb_pixel_8(frame, x, y) {
            photometer.luminance_u8(rgb8)
        } else {
            photometer.luminance(crate::conversion::rgb_pixel(frame, x, y))
        }
    }

    #[inline]
    pub(crate) fn row_slice<'b>(
        self,
        y: usize,
        width: usize,
        buf: &'b mut Vec<u32>,
        rgb_buf: &mut Vec<[u8; 3]>,
    ) -> &'b [u32]
    where
        'a: 'b,
    {
        match self {
            Self::Plane(p) => &p[y * width..(y + 1) * width],
            Self::Frame {
                frame, photometer, ..
            } => {
                buf.resize(width, 0);
                if frame.format().bit_depth.bits() == 8 && photometer.has_fast_own_8() {
                    rgb_buf.resize(width, [0; 3]);
                    crate::conversion::rgb_row_into(frame, y, rgb_buf);
                    photometer.replay_row(rgb_buf, buf);
                } else {
                    let mut rgb16 = vec![[0_u16; 3]; width];
                    crate::conversion::rgb_row_into(frame, y, &mut rgb16);
                    for (dst, &rgb) in buf.iter_mut().zip(&rgb16) {
                        *dst = photometer.luminance(rgb);
                    }
                }
                buf.as_slice()
            }
        }
    }

    #[inline]
    pub(crate) fn materialize_into<'b>(self, buf: &'b mut Vec<u32>) -> &'b [u32]
    where
        'a: 'b,
    {
        match self {
            Self::Plane(p) => p,
            Self::Frame {
                frame,
                photometer,
                width,
                height,
            } => {
                let pixels = width * height;
                buf.resize(pixels, 0);
                let mut rgb8 = Vec::new();
                if frame.format().bit_depth.bits() == 8 && photometer.has_fast_own_8() {
                    rgb8.resize(width, [0_u8; 3]);
                    for y in 0..height {
                        crate::conversion::rgb_row_into(frame, y, &mut rgb8);
                        photometer.replay_row(&rgb8, &mut buf[y * width..(y + 1) * width]);
                    }
                } else {
                    let mut rgb16 = vec![[0_u16; 3]; width];
                    for y in 0..height {
                        crate::conversion::rgb_row_into(frame, y, &mut rgb16);
                        let dst = &mut buf[y * width..(y + 1) * width];
                        for (out, &rgb) in dst.iter_mut().zip(&rgb16) {
                            *out = photometer.luminance(rgb);
                        }
                    }
                }
                buf.as_slice()
            }
        }
    }

    #[inline]
    pub(crate) fn line_slice<'b>(
        self,
        base: usize,
        stride: usize,
        len: usize,
        buf: &'b mut Vec<u32>,
        rgb_buf: &mut Vec<[u8; 3]>,
    ) -> (&'b [u32], usize, usize)
    where
        'a: 'b,
    {
        match self {
            Self::Plane(p) => (p, base, stride),
            Self::Frame { width, .. } => {
                if stride == 1 && base.is_multiple_of(width) && len == width {
                    let s = self.row_slice(base / width, width, buf, rgb_buf);
                    return (s, 0, 1);
                }
                buf.clear();
                buf.reserve(len);
                let mut idx = base;
                for _ in 0..len {
                    buf.push(self.get(idx));
                    idx += stride;
                }
                (buf.as_slice(), 0, 1)
            }
        }
    }
}

/// Borrowed view of a frame plane for `scan_q`, pairing an optional zero-copy pre-quantized
/// `i16` plane with its exact `u32` tie oracle.
#[derive(Clone, Copy)]
pub(crate) struct PlaneView<'a> {
    pub(crate) oracle: ExactLuminance<'a>,
    pub(crate) plane_q: Option<&'a [i16]>,
}

impl<'a> PlaneView<'a> {
    #[inline]
    pub(crate) const fn exact(plane: &'a [u32]) -> Self {
        Self {
            oracle: ExactLuminance::Plane(plane),
            plane_q: None,
        }
    }

    #[inline]
    pub(crate) fn len(self) -> usize {
        self.plane_q.map_or_else(|| self.oracle.len(), <[i16]>::len)
    }

    #[inline]
    pub(crate) fn cache_key(self) -> (usize, bool) {
        if let Some(pq) = self.plane_q {
            (pq.as_ptr() as usize, true)
        } else {
            (self.oracle.plane_ptr(), false)
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot 1-load quantized pixel accessor")]
    pub(crate) fn get_q(self, idx: usize) -> i16 {
        if let Some(pq) = self.plane_q {
            pq[idx]
        } else {
            to_q(self.oracle.get(idx))
        }
    }
}

/// Owned shared luminance handle for pattern-bound evaluation: either an exact `u32` plane or
/// a half-size pre-quantized `i16` plane paired with `(Frame, Photometer)` as its exact oracle.
#[derive(Clone, Debug)]
pub(crate) enum BoundPlane {
    Exact(Arc<Vec<u32>>),
    Quantized {
        q: Arc<Vec<i16>>,
        frame: Arc<Frame>,
        photometer: Arc<Photometer>,
        width: usize,
        height: usize,
    },
}

impl BoundPlane {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Exact(p) => p.len(),
            Self::Quantized { q, .. } => q.len(),
        }
    }

    #[inline]
    pub(crate) fn arc_id(&self) -> (usize, bool) {
        match self {
            Self::Exact(p) => (Arc::as_ptr(p) as usize, false),
            Self::Quantized { q, .. } => (Arc::as_ptr(q) as usize, true),
        }
    }

    #[inline]
    pub(crate) fn as_view(&self) -> PlaneView<'_> {
        match self {
            Self::Exact(p) => PlaneView::exact(p.as_slice()),
            Self::Quantized {
                q,
                frame,
                photometer,
                width,
                height,
            } => PlaneView {
                oracle: ExactLuminance::Frame {
                    frame: frame.as_ref(),
                    photometer: photometer.as_ref(),
                    width: *width,
                    height: *height,
                },
                plane_q: Some(q.as_slice()),
            },
        }
    }

    #[inline]
    pub(crate) fn materialize_u32(&self, bands: &Bands) -> Arc<Vec<u32>> {
        match self {
            Self::Exact(p) => Arc::clone(p),
            Self::Quantized {
                frame, photometer, ..
            } => Arc::new(super::detector::witness_frame(frame, photometer, bands)),
        }
    }

    #[inline]
    pub(crate) fn materialize_u32_into<'a>(
        &'a self,
        bands: &Bands,
        scratch: &'a mut Vec<u32>,
    ) -> &'a [u32] {
        match self {
            Self::Exact(p) => p.as_slice(),
            Self::Quantized {
                frame, photometer, ..
            } => {
                *scratch = super::detector::witness_frame(frame, photometer, bands);
                scratch.as_slice()
            }
        }
    }
}

const RISING_BIT_Q: u16 = 0x8000;
const REFINED_BIT_Q: u16 = 0x4000;
const AT_MASK_Q: u16 = 0x3FFF;
const MAX_Q_DIM: usize = 16383;
const REGULARITY_TOLERANCE: (usize, usize) = (3, 8);

#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 8-row strip quantization")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "caller guarantees v < 255 << 16 so (v >> 8) - 32767 lies in -32767..=+32512"
)]
pub(crate) const fn to_q(v: u32) -> i16 {
    ((v >> 8).cast_signed() - 32767) as i16
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "tiny i16->u32 unbias helper")]
const fn from_q_u32(q: i16) -> u32 {
    (q as i32 + 32767).cast_unsigned()
}

/// Quantizes `src` into `dst` in 8-pixel chunks so LLVM emits `psrld 8; psubd 32768; packssdw`
/// on baseline SSE2. Caller guarantees every `v in src` satisfies `v < 255 << 16`.
#[inline]
pub(crate) fn quantize_row(src: &[u32], dst: &mut [i16]) {
    let n = src.len();
    let mut i = 0_usize;
    while i + 8 <= n {
        let s: &[u32; 8] = src[i..i + 8].try_into().unwrap();
        let d: &mut [i16; 8] = (&mut dst[i..i + 8]).try_into().unwrap();
        for k in 0..8 {
            d[k] = to_q(s[k]);
        }
        i += 8;
    }
    while i < n {
        dst[i] = to_q(src[i]);
        i += 1;
    }
}

/// 8-byte quantized edge record (half the size of `FastEdge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EdgeQ {
    at_and_flags: u16,
    extreme: i16,
    cur: i16,
    prev: i16,
}

impl EdgeQ {
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    const fn sentinel_start() -> Self {
        Self {
            at_and_flags: REFINED_BIT_Q,
            extreme: i16::MIN,
            cur: i16::MIN,
            prev: i16::MIN,
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "caller guarantees scan line length <= 16383 (14 bits)"
    )]
    const fn new(at: usize, rising: bool, cur: i16, prev: i16) -> Self {
        Self {
            at_and_flags: ((at as u16) & AT_MASK_Q) | if rising { RISING_BIT_Q } else { 0 },
            extreme: i16::MIN,
            cur,
            prev,
        }
    }

    #[cfg(test)]
    pub(super) const fn for_test(at: usize, rising: bool) -> Self {
        Self::new(at, rising, 0, 0)
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn at(self) -> usize {
        (self.at_and_flags & AT_MASK_Q) as usize
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn rising(self) -> bool {
        (self.at_and_flags & RISING_BIT_Q) != 0
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn extreme_q(self) -> i16 {
        self.extreme
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    const fn is_refined(self) -> bool {
        (self.at_and_flags & REFINED_BIT_Q) != 0
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    fn mark_refined(&mut self) {
        self.at_and_flags |= REFINED_BIT_Q;
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "caller guarantees scan line length <= 16383 (14 bits)"
    )]
    fn set_at_refined(&mut self, at: usize) {
        self.at_and_flags =
            (self.at_and_flags & RISING_BIT_Q) | REFINED_BIT_Q | ((at as u16) & AT_MASK_Q);
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "commits bounded early-stop walk progress"
    )]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "caller guarantees scan line length <= 16383 (14 bits)"
    )]
    fn set_at_unrefined(&mut self, at: usize) {
        self.at_and_flags = (self.at_and_flags & RISING_BIT_Q) | ((at as u16) & AT_MASK_Q);
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    fn set_rising(&mut self, rising: bool) {
        self.at_and_flags =
            (self.at_and_flags & !RISING_BIT_Q) | if rising { RISING_BIT_Q } else { 0 };
    }
}

#[derive(Clone, Copy)]
pub(super) struct FastLaneLimitsQ {
    pub(super) raw: FastLaneLimits,
    pub(super) change_q: u16,
    /// `change_q - 1` as `i16` for exact baseline-SSE2 `psubsw`/`paddsw` + `pcmpgtw` tests.
    pub(super) change_m1_i16: i16,
    pub(super) dark_q: i16,
    pub(super) peer_q: i16,
    /// Conservative wake threshold (`peer_q + change_q`, saturated to `i16::MAX`).
    peer_plus_change_q: i16,
}

impl FastLaneLimitsQ {
    /// Returns `Some` iff the frame dimensions, SDR luminance range (`< 2^24`), and exact
    /// bit-aligned `(change, dark, peer)` thresholds permit the lossless `i16` strip pre-scanner.
    pub(super) fn try_new(
        raw: FastLaneLimits,
        width: usize,
        height: usize,
        sdr_lum: bool,
    ) -> Option<Self> {
        if !sdr_lum || width > MAX_Q_DIM || height > MAX_Q_DIM {
            return None;
        }
        let change_u = raw.change.cast_unsigned();
        if raw.change < 512 || (change_u & 255) != 0 || (change_u >> 8) > (i16::MAX as u32) {
            return None;
        }
        let dark_ok = raw.dark == i32::MAX
            || (raw.dark >= 0 && raw.dark < (255 << 16) && (raw.dark.cast_unsigned() & 255) == 255);
        let peer_ok = raw.peer == i32::MAX
            || (raw.peer >= 0 && raw.peer < (255 << 16) && (raw.peer.cast_unsigned() & 255) == 255);
        if !dark_ok || !peer_ok {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "checked (change_u >> 8) <= i16::MAX above"
        )]
        let change_q = (change_u >> 8) as u16;
        #[expect(
            clippy::cast_possible_wrap,
            reason = "change_q <= i16::MAX so change_q - 1 fits positive i16"
        )]
        let change_m1_i16 = (change_q - 1) as i16;
        let dark_q = if raw.dark == i32::MAX {
            i16::MAX
        } else {
            to_q(raw.dark.cast_unsigned())
        };
        let peer_q = if raw.peer == i32::MAX {
            i16::MAX
        } else {
            to_q(raw.peer.cast_unsigned())
        };
        let peer_plus_change_q = if raw.peer == i32::MAX {
            i16::MAX
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "clamped to i16::MAX")]
            let sum = (i32::from(peer_q) + i32::from(change_q)).min(i32::from(i16::MAX)) as i16;
            sum
        };
        Some(Self {
            raw,
            change_q,
            change_m1_i16,
            dark_q,
            peer_q,
            peer_plus_change_q,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct PeerLaneQ {
    pub(super) edges: Vec<EdgeQ>,
    peer_lo: i16,
    peer_hi: i16,
}

const STATE_SYNCED: u8 = 0;
const STATE_DORMANT_PEER: u8 = 1;
const STATE_DIVERGED: u8 = 2;

#[derive(Debug, Default)]
pub(super) struct HotLaneQ {
    pub(super) edges: Vec<EdgeQ>,
    pub(super) peer_idx: u32,
    pub(super) ambig: bool,
    /// `0` = synced, `1` = dormant peer, `2` = active diverged peer.
    state: u8,
    /// Bits `0..2` = `wide_probed` (`0..=2`), bits `2..4` = `peer_probed` (`0..=2`).
    probed: u8,
}

const _: () = assert!(core::mem::size_of::<HotLaneQ>() == 32);

impl HotLaneQ {
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "single-byte state predicate")]
    fn is_synced(&self) -> bool {
        self.state == STATE_SYNCED
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "single-byte state predicate")]
    fn is_dormant_peer(&self) -> bool {
        self.state == STATE_DORMANT_PEER
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "2-bit packed probe state getter")]
    pub(super) fn wide_probed(&self) -> u8 {
        self.probed & 3
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "2-bit packed probe state getter")]
    pub(super) fn peer_probed(&self) -> u8 {
        (self.probed >> 2) & 3
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "2-bit packed probe state setter")]
    pub(super) fn set_wide_probed(&mut self, v: u8) {
        self.probed = (self.probed & !3) | (v & 3);
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "2-bit packed probe state setter")]
    pub(super) fn set_peer_probed(&mut self, v: u8) {
        self.probed = (self.probed & !(3 << 2)) | ((v & 3) << 2);
    }

    #[inline]
    fn reset(&mut self) {
        if let Some(first) = self.edges.first_mut() {
            *first = EdgeQ::sentinel_start();
            self.edges.truncate(1);
        } else {
            self.edges.push(EdgeQ::sentinel_start());
        }
        self.peer_idx = u32::MAX;
        self.ambig = false;
        self.state = STATE_SYNCED;
        self.probed = 0;
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "skips heap edges touch for already-clean quiet lanes"
    )]
    fn reset_if_dirty(&mut self) {
        if self.edges.len() != 1 || self.peer_idx != u32::MAX || self.ambig || self.probed != 0 {
            self.reset();
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "hot 3-state directional edge push"
    )]
    fn push_edge_3state(
        edges: &mut Vec<EdgeQ>,
        at: usize,
        value: i16,
        prev: i16,
        rising: bool,
        extreme: i16,
        lo: &mut i16,
        hi: &mut i16,
    ) {
        edges.last_mut().expect("stripe").extreme = extreme;
        edges.push(EdgeQ::new(at, rising, value, prev));
        if rising {
            *lo = i16::MAX;
            *hi = value;
        } else {
            *lo = value;
            *hi = i16::MIN;
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "3-state directional single-lane sample step"
    )]
    fn step_lane_3state(
        edges: &mut Vec<EdgeQ>,
        lo: &mut i16,
        hi: &mut i16,
        at: usize,
        value: i16,
        prev_or_sentinel: i16,
        view: PlaneView<'_>,
        plane_cur: usize,
        plane_stride: usize,
        change_q: u16,
        change_u32: u32,
        dark_limit_q: i16,
    ) {
        let l = *lo;
        let h = *hi;
        if l == i16::MAX {
            if value > h {
                *hi = value;
            } else {
                let d = h.wrapping_sub(value).cast_unsigned();
                if d >= change_q && value <= dark_limit_q {
                    if d == change_q {
                        let last_at = edges.last().expect("stripe").at();
                        if !resolve_d_eq_change_q(
                            view,
                            plane_cur,
                            plane_stride,
                            at - last_at,
                            false,
                            change_u32,
                        ) {
                            return;
                        }
                    }
                    let prev = if prev_or_sentinel == i16::MIN {
                        if at > 0 {
                            view.get_q(plane_cur - plane_stride)
                        } else {
                            value
                        }
                    } else {
                        prev_or_sentinel
                    };
                    Self::push_edge_3state(edges, at, value, prev, false, h, lo, hi);
                }
            }
        } else if h == i16::MIN {
            if value < l {
                *lo = value;
            } else {
                let d = value.wrapping_sub(l).cast_unsigned();
                if d >= change_q && l <= dark_limit_q {
                    if d == change_q {
                        let last_at = edges.last().expect("stripe").at();
                        if !resolve_d_eq_change_q(
                            view,
                            plane_cur,
                            plane_stride,
                            at - last_at,
                            true,
                            change_u32,
                        ) {
                            return;
                        }
                    }
                    let prev = if prev_or_sentinel == i16::MIN {
                        if at > 0 {
                            view.get_q(plane_cur - plane_stride)
                        } else {
                            value
                        }
                    } else {
                        prev_or_sentinel
                    };
                    Self::push_edge_3state(edges, at, value, prev, true, l, lo, hi);
                }
            }
        } else {
            let nl = l.min(value);
            let nh = h.max(value);
            let d = nh.wrapping_sub(nl).cast_unsigned();
            if d >= change_q && nl <= dark_limit_q {
                let rising = value == nh;
                if d == change_q {
                    let last_at = edges.last().expect("stripe").at();
                    if !resolve_d_eq_change_q(
                        view,
                        plane_cur,
                        plane_stride,
                        at - last_at,
                        rising,
                        change_u32,
                    ) {
                        *lo = nl;
                        *hi = nh;
                        return;
                    }
                }
                let prev = if prev_or_sentinel == i16::MIN {
                    if at > 0 {
                        view.get_q(plane_cur - plane_stride)
                    } else {
                        value
                    }
                } else {
                    prev_or_sentinel
                };
                let extreme = if rising { nl } else { nh };
                Self::push_edge_3state(edges, at, value, prev, rising, extreme, lo, hi);
            } else {
                *lo = nl;
                *hi = nh;
            }
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hot confirmed single-rule 3-state step"
    )]
    #[expect(clippy::too_many_arguments, reason = "3-state single-rule sample step")]
    fn take_single(
        &mut self,
        at: usize,
        value: i16,
        prev: i16,
        lo: &mut i16,
        hi: &mut i16,
        view: PlaneView<'_>,
        plane_cur: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        if self.ambig {
            return;
        }
        Self::step_lane_3state(
            &mut self.edges,
            lo,
            hi,
            at,
            value,
            prev,
            view,
            plane_cur,
            plane_stride,
            limits.change_q,
            limits.raw.change.cast_unsigned(),
            limits.dark_q,
        );
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "updates 3-state diverged bounds and watch state"
    )]
    fn store_diverged_peer(
        &mut self,
        wlo: i16,
        whi: i16,
        plo: i16,
        phi: i16,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer: &mut PeerLaneQ,
        limits: FastLaneLimitsQ,
    ) {
        *lo = wlo;
        *hi = whi;
        if wlo == plo && whi == phi {
            self.state = STATE_SYNCED;
            *watch = 0;
        } else {
            let can_dormant = if plo > limits.peer_q && wlo > limits.peer_q {
                if whi == i16::MIN {
                    wlo <= limits.dark_q
                        && phi >= wlo
                        && phi.wrapping_sub(wlo).cast_unsigned() >= limits.change_q
                } else {
                    phi >= whi
                }
            } else {
                false
            };
            if can_dormant {
                self.state = STATE_DORMANT_PEER;
                peer.peer_lo = plo;
                peer.peer_hi = phi;
                *watch = u8::from(whi <= limits.peer_plus_change_q);
            } else {
                self.state = STATE_DIVERGED;
                peer.peer_lo = plo;
                peer.peer_hi = phi;
                *watch = 2;
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold 3-state divergence allocates or reuses peer lane"
    )]
    fn diverge_at_3state(
        &mut self,
        at: usize,
        value: i16,
        prev: i16,
        rising: bool,
        extreme: i16,
        peer_stay_lo: i16,
        peer_stay_hi: i16,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut Vec<PeerLaneQ>,
        peer_used: &mut usize,
        limits: FastLaneLimitsQ,
    ) {
        let idx = if self.peer_idx == u32::MAX {
            let idx = *peer_used;
            *peer_used = idx + 1;
            if idx == peer_pool.len() {
                peer_pool.push(PeerLaneQ::default());
            }
            let peer = &mut peer_pool[idx];
            peer.edges.clear();
            peer.edges.extend_from_slice(&self.edges);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "number of diverged lanes is bounded by frame perimeter"
            )]
            {
                self.peer_idx = idx as u32;
            }
            idx
        } else {
            self.peer_idx as usize
        };
        let mut wlo = *lo;
        let mut whi = *hi;
        Self::push_edge_3state(
            &mut self.edges,
            at,
            value,
            prev,
            rising,
            extreme,
            &mut wlo,
            &mut whi,
        );
        let peer = &mut peer_pool[idx];
        self.store_diverged_peer(
            wlo,
            whi,
            peer_stay_lo,
            peer_stay_hi,
            lo,
            hi,
            watch,
            peer,
            limits,
        );
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold divergence plus remaining 8-row strip tail"
    )]
    fn diverge_and_finish_step8(
        &mut self,
        vals: [i16; 8],
        t_cross: usize,
        at0: usize,
        prev: i16,
        rising: bool,
        extreme: i16,
        peer_stay_lo: i16,
        peer_stay_hi: i16,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut Vec<PeerLaneQ>,
        peer_used: &mut usize,
        view: PlaneView<'_>,
        plane_base_lane: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        self.diverge_at_3state(
            at0 + t_cross,
            vals[t_cross],
            prev,
            rising,
            extreme,
            peer_stay_lo,
            peer_stay_hi,
            lo,
            hi,
            watch,
            peer_pool,
            peer_used,
            limits,
        );
        if t_cross + 1 < 8 {
            self.take_diverged_tail_step8(
                vals,
                t_cross + 1,
                at0,
                lo,
                hi,
                watch,
                peer_pool,
                view,
                plane_base_lane,
                plane_stride,
                limits,
            );
        }
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold exact d==change_q resolution for re-synced peer lane in 8-row strip"
    )]
    fn finish_synced_ambig_step8(
        &mut self,
        vals: [i16; 8],
        t_start: usize,
        at0: usize,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut [PeerLaneQ],
        view: PlaneView<'_>,
        plane_base_lane: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        let peer = &mut peer_pool[self.peer_idx as usize];
        peer.peer_lo = *lo;
        peer.peer_hi = *hi;
        self.state = STATE_DIVERGED;
        self.take_diverged_tail_step8(
            vals,
            t_start,
            at0,
            lo,
            hi,
            watch,
            peer_pool,
            view,
            plane_base_lane,
            plane_stride,
            limits,
        );
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "3-state agreeing and synced-diverged sample step; outlines unsynced/dormant"
    )]
    fn take_pair(
        &mut self,
        at: usize,
        value: i16,
        prev: i16,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut Vec<PeerLaneQ>,
        peer_used: &mut usize,
        view: PlaneView<'_>,
        plane_cur: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        if self.ambig {
            return;
        }
        if self.is_synced() {
            let l = *lo;
            let h = *hi;
            let has_peer = self.peer_idx != u32::MAX;
            if l == i16::MAX {
                let nh = h.max(value);
                *hi = nh;
                let d = nh.wrapping_sub(value).cast_unsigned();
                if d >= limits.change_q && value <= limits.dark_q {
                    if d == limits.change_q {
                        if has_peer {
                            let peer = &mut peer_pool[self.peer_idx as usize];
                            peer.peer_lo = l;
                            peer.peer_hi = nh;
                            self.state = STATE_DIVERGED;
                            self.take_diverged_one(
                                at,
                                value,
                                prev,
                                lo,
                                hi,
                                watch,
                                peer_pool,
                                view,
                                plane_cur,
                                plane_stride,
                                limits,
                            );
                            return;
                        }
                        let last_at = self.edges.last().expect("stripe").at();
                        if !resolve_d_eq_change_q(
                            view,
                            plane_cur,
                            plane_stride,
                            at - last_at,
                            false,
                            limits.raw.change.cast_unsigned(),
                        ) {
                            return;
                        }
                    }
                    if value <= limits.peer_q {
                        Self::push_edge_3state(&mut self.edges, at, value, prev, false, nh, lo, hi);
                        if has_peer {
                            let peer = &mut peer_pool[self.peer_idx as usize];
                            peer.edges.last_mut().expect("stripe").extreme = nh;
                            peer.edges.push(EdgeQ::new(at, false, value, prev));
                        }
                    } else {
                        self.diverge_at_3state(
                            at,
                            value,
                            prev,
                            false,
                            nh,
                            i16::MAX,
                            nh,
                            lo,
                            hi,
                            watch,
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    }
                }
            } else if h == i16::MIN {
                let nl = l.min(value);
                *lo = nl;
                let d = value.wrapping_sub(nl).cast_unsigned();
                if d >= limits.change_q && nl <= limits.dark_q {
                    if d == limits.change_q {
                        if has_peer {
                            let peer = &mut peer_pool[self.peer_idx as usize];
                            peer.peer_lo = nl;
                            peer.peer_hi = h;
                            self.state = STATE_DIVERGED;
                            self.take_diverged_one(
                                at,
                                value,
                                prev,
                                lo,
                                hi,
                                watch,
                                peer_pool,
                                view,
                                plane_cur,
                                plane_stride,
                                limits,
                            );
                            return;
                        }
                        let last_at = self.edges.last().expect("stripe").at();
                        if !resolve_d_eq_change_q(
                            view,
                            plane_cur,
                            plane_stride,
                            at - last_at,
                            true,
                            limits.raw.change.cast_unsigned(),
                        ) {
                            return;
                        }
                    }
                    if nl <= limits.peer_q {
                        Self::push_edge_3state(&mut self.edges, at, value, prev, true, nl, lo, hi);
                        if has_peer {
                            let peer = &mut peer_pool[self.peer_idx as usize];
                            peer.edges.last_mut().expect("stripe").extreme = nl;
                            peer.edges.push(EdgeQ::new(at, true, value, prev));
                        }
                    } else {
                        self.diverge_at_3state(
                            at,
                            value,
                            prev,
                            true,
                            nl,
                            nl,
                            i16::MIN,
                            lo,
                            hi,
                            watch,
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    }
                }
            } else {
                let nl = l.min(value);
                let nh = h.max(value);
                let d = nh.wrapping_sub(nl).cast_unsigned();
                if d >= limits.change_q && nl <= limits.dark_q {
                    let rising = value == nh;
                    if d == limits.change_q {
                        let last_at = self.edges.last().expect("stripe").at();
                        if !resolve_d_eq_change_q(
                            view,
                            plane_cur,
                            plane_stride,
                            at - last_at,
                            rising,
                            limits.raw.change.cast_unsigned(),
                        ) {
                            *lo = nl;
                            *hi = nh;
                            return;
                        }
                    }
                    let extreme = if rising { nl } else { nh };
                    if nl <= limits.peer_q {
                        Self::push_edge_3state(
                            &mut self.edges,
                            at,
                            value,
                            prev,
                            rising,
                            extreme,
                            lo,
                            hi,
                        );
                    } else {
                        self.diverge_at_3state(
                            at, value, prev, rising, extreme, nl, nh, lo, hi, watch, peer_pool,
                            peer_used, limits,
                        );
                    }
                } else {
                    *lo = nl;
                    *hi = nh;
                }
            }
            return;
        }
        self.take_diverged_one(
            at,
            value,
            prev,
            lo,
            hi,
            watch,
            peer_pool,
            view,
            plane_cur,
            plane_stride,
            limits,
        );
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold unsynced/dormant 3-state single-sample step"
    )]
    fn take_diverged_one(
        &mut self,
        at: usize,
        value: i16,
        prev: i16,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut [PeerLaneQ],
        view: PlaneView<'_>,
        plane_cur: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        let peer = &mut peer_pool[self.peer_idx as usize];
        let mut wlo = *lo;
        let mut whi = *hi;
        let (mut plo, mut phi) = if self.is_dormant_peer() {
            (peer.peer_lo, peer.peer_hi.max(whi))
        } else {
            (peer.peer_lo, peer.peer_hi)
        };
        let change_u32 = limits.raw.change.cast_unsigned();
        Self::step_lane_3state(
            &mut self.edges,
            &mut wlo,
            &mut whi,
            at,
            value,
            prev,
            view,
            plane_cur,
            plane_stride,
            limits.change_q,
            change_u32,
            limits.dark_q,
        );
        Self::step_lane_3state(
            &mut peer.edges,
            &mut plo,
            &mut phi,
            at,
            value,
            prev,
            view,
            plane_cur,
            plane_stride,
            limits.change_q,
            change_u32,
            limits.peer_q,
        );
        self.store_diverged_peer(wlo, whi, plo, phi, lo, hi, watch, peer, limits);
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold 8-sample unsynced/dormant 3-state diverged step"
    )]
    fn take_diverged_tail_step8(
        &mut self,
        vals: [i16; 8],
        t_start: usize,
        at0: usize,
        lo: &mut i16,
        hi: &mut i16,
        watch: &mut u8,
        peer_pool: &mut [PeerLaneQ],
        view: PlaneView<'_>,
        plane_base_lane: usize,
        plane_stride: usize,
        limits: FastLaneLimitsQ,
    ) {
        let peer = &mut peer_pool[self.peer_idx as usize];
        let mut wlo = *lo;
        let mut whi = *hi;
        let (mut plo, mut phi) = if self.is_dormant_peer() {
            (peer.peer_lo, peer.peer_hi.max(whi))
        } else {
            (peer.peer_lo, peer.peer_hi)
        };
        let change_u32 = limits.raw.change.cast_unsigned();
        for t in t_start..8 {
            let v = vals[t];
            let at = at0 + t;
            let plane_cur = plane_base_lane + t * plane_stride;
            let prev_or_sentinel = if t == 0 { i16::MIN } else { vals[t - 1] };
            Self::step_lane_3state(
                &mut self.edges,
                &mut wlo,
                &mut whi,
                at,
                v,
                prev_or_sentinel,
                view,
                plane_cur,
                plane_stride,
                limits.change_q,
                change_u32,
                limits.dark_q,
            );
            Self::step_lane_3state(
                &mut peer.edges,
                &mut plo,
                &mut phi,
                at,
                v,
                prev_or_sentinel,
                view,
                plane_cur,
                plane_stride,
                limits.change_q,
                change_u32,
                limits.peer_q,
            );
        }
        self.store_diverged_peer(wlo, whi, plo, phi, lo, hi, watch, peer, limits);
    }

    #[inline]
    pub(super) fn final_bounds(
        &self,
        lo: i16,
        hi: i16,
        peer_pool: &[PeerLaneQ],
    ) -> (i16, i16, i16, i16) {
        if self.peer_idx == u32::MAX || self.is_synced() {
            (lo, hi, lo, hi)
        } else {
            let peer = &peer_pool[self.peer_idx as usize];
            if self.is_dormant_peer() {
                (lo, hi, peer.peer_lo, peer.peer_hi.max(hi))
            } else {
                (lo, hi, peer.peer_lo, peer.peer_hi)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OddPlatState {
    last_q: i16,
    other_q: i16,
    streak: u8,
    pub(super) max_streak: u8,
}

#[derive(Debug, Default)]
pub(super) struct FastRowMajorQ {
    /// Prologue/tail quantization scratch (`max(8, 2) * width`), used only when `plane_q` is `None`.
    strip_q: Vec<i16>,
    /// 4 KiB L1D horizontal tile scratch (`8 * 256`), used only when `plane_q` is `None`.
    tile_q: Vec<i16>,
    pub(super) row_lo: Vec<i16>,
    pub(super) row_hi: Vec<i16>,
    row_watch: Vec<u8>,
    pub(super) row_lanes: Vec<HotLaneQ>,
    pub(super) col_lo: Vec<i16>,
    pub(super) col_hi: Vec<i16>,
    col_watch: Vec<u8>,
    pub(super) col_lanes: Vec<HotLaneQ>,
    pub(super) dr_lo: Vec<i16>,
    pub(super) dr_hi: Vec<i16>,
    dr_watch: Vec<u8>,
    pub(super) dr_lanes: Vec<HotLaneQ>,
    pub(super) dl_lo: Vec<i16>,
    pub(super) dl_hi: Vec<i16>,
    dl_watch: Vec<u8>,
    pub(super) dl_lanes: Vec<HotLaneQ>,
    /// Lazy scratch bounds for complement-only pass so Pass-1 sampled `(lo, hi)` stay intact.
    comp_col_lo: Vec<i16>,
    comp_col_hi: Vec<i16>,
    comp_col_watch: Vec<u8>,
    comp_dr_lo: Vec<i16>,
    comp_dr_hi: Vec<i16>,
    comp_dr_watch: Vec<u8>,
    comp_dl_lo: Vec<i16>,
    comp_dl_hi: Vec<i16>,
    comp_dl_watch: Vec<u8>,
    /// Compacted stride-3 complement diagonal bounds/watch (`n_diag / 3` entries, 1/3 L1D
    /// footprint) used by `DIAG_SAMPLE = 4` (`d % 3 == 2` in `COV_COMP`) for 100% live SIMD lanes.
    comp_dr_lo_3: Vec<i16>,
    comp_dr_hi_3: Vec<i16>,
    comp_dr_watch_3: Vec<u8>,
    comp_dl_lo_3: Vec<i16>,
    comp_dl_hi_3: Vec<i16>,
    comp_dl_watch_3: Vec<u8>,
    dr_prefix: Vec<u32>,
    dl_prefix: Vec<u32>,
    pub(super) rb_q: Vec<(i16, i16)>,
    pub(super) rb_hot: Vec<u64>,
    pub(super) peer_pool: Vec<PeerLaneQ>,
    pub(super) peer_used: usize,
    pub(super) exact_pool: Vec<Vec<FastEdge>>,
    exact_used: usize,
    /// Sparse side-table `(dir_idx, slot_idx, is_wide, exact_pool_idx)` for the `< 0.001%`
    /// ambiguous lanes with stored exact `u32` edges, keeping `HotLaneQ` at 32 bytes.
    exact_index: Vec<(u8, u32, bool, u32)>,
    pub(super) row_lane: HotLaneQ,
    pub(super) row_peer_pool: Vec<PeerLaneQ>,
    /// Per-odd-row 2-level flat-plateau streak tracker (`max_streak >= 11` or `255` = needs exact
    /// check) populated directly from L1D-hot `tile_q` during `ROW_MODE == 2` sampled passes.
    pub(super) odd_row_plat: Vec<OddPlatState>,
    /// Validity metadata for `rm_q` reuse between `covered_union` and `compact_planes`.
    pub(super) valid_plane_ptr: usize,
    pub(super) valid_plane_is_q: bool,
    pub(super) valid_plane_len: usize,
    pub(super) valid_width: usize,
    pub(super) valid_change: u32,
    pub(super) valid_wide_dark: u32,
    pub(super) valid_peer_dark: u32,
    pub(super) valid_has_peer: bool,
    pub(super) valid_least: u8,
    pub(super) valid_groups: [Vec<bool>; 4],
    /// Groups of columns and diagonals of which the last scan read only the lines between the
    /// sampled ones, because the sampled lines were known to hold no whole pattern. Only for a
    /// group that is not in `valid_groups`: an entry can stay after the group was read whole.
    pub(super) half_read_groups: [Vec<bool>; 4],
}

impl FastRowMajorQ {
    #[inline]
    pub(super) fn prequant_band_plateau(
        &mut self,
        band_ranges: &[(u32, u32)],
        change_q: u16,
        dark_q: i16,
    ) {
        let block_cols = band_ranges.len();
        self.rb_q.resize(block_cols, (0, 0));
        let hot_words = block_cols.div_ceil(64);
        self.rb_hot.resize(hot_words, 0);
        self.rb_hot[..hot_words].fill(0);
        for (bx, &(lo_u, hi_u)) in band_ranges.iter().enumerate() {
            let lo_q = to_q(lo_u);
            let hi_q = to_q(hi_u);
            self.rb_q[bx] = (lo_q, hi_q);
            if hi_q.wrapping_sub(lo_q).cast_unsigned() >= change_q && lo_q <= dark_q {
                self.rb_hot[bx >> 6] |= 1_u64 << (bx & 63);
            }
        }
    }

    #[inline]
    pub(super) fn alloc_exact(&mut self) -> u32 {
        let idx = self.exact_used;
        self.exact_used = idx + 1;
        if idx == self.exact_pool.len() {
            self.exact_pool.push(Vec::new());
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "exact_pool size is bounded by frame perimeter"
        )]
        {
            idx as u32
        }
    }

    #[inline]
    pub(super) fn set_exact_idx(&mut self, dir: u8, slot: u32, is_wide: bool, exact_idx: u32) {
        if exact_idx == u32::MAX {
            return;
        }
        for entry in &mut self.exact_index {
            if entry.0 == dir && entry.1 == slot && entry.2 == is_wide {
                entry.3 = exact_idx;
                return;
            }
        }
        self.exact_index.push((dir, slot, is_wide, exact_idx));
    }

    #[inline]
    pub(super) fn get_exact_idx(&self, dir: u8, slot: u32, is_wide: bool) -> u32 {
        if self.exact_index.is_empty() {
            return u32::MAX;
        }
        for &(d, s, w, e) in &self.exact_index {
            if d == dir && s == slot && w == is_wide {
                return e;
            }
        }
        u32::MAX
    }
}

/// Zero-load sound bracket `[lo_at, hi_at]` for `edges[k]` using quantized `(ext, cur, prev)`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "on-demand 4-edge Boyer-Moore bracket check"
)]
fn fast_edge_bracket_q(edges: &mut [EdgeQ], k: usize) -> (usize, usize) {
    let edge = edges[k];
    let at = edge.at();
    if edge.is_refined() {
        return (at, at);
    }
    let s = i32::from(edges[k - 1].extreme) + i32::from(edge.extreme);
    let c2 = 2 * i32::from(edge.cur);
    let p2 = 2 * i32::from(edge.prev);
    let (dc, dp) = if edge.rising() {
        (c2 - s, p2 - s)
    } else {
        (s - c2, s - p2)
    };
    if dc >= 2 && dp <= -2 {
        edges[k].mark_refined();
        return (at, at);
    }
    let lo = if dc <= -2 {
        at + 1
    } else if dp <= -2 {
        at
    } else {
        edges[k - 1].at() + 1
    };
    let hi = if dc >= 2 {
        at - usize::from(dp >= 2)
    } else {
        edges[k + 1].at() - 1
    };
    (lo, hi)
}

#[inline]
fn stripe_extreme_u32(
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    start: usize,
    end: usize,
    is_light: bool,
) -> u32 {
    if let Some(pq) = view.plane_q {
        let mut idx = base + start * stride;
        let mut best_q = pq[idx];
        let mut first_idx = idx;
        let mut last_idx = idx;
        if is_light {
            for _ in (start + 1)..end {
                idx += stride;
                let q = pq[idx];
                if q > best_q {
                    best_q = q;
                    first_idx = idx;
                    last_idx = idx;
                } else if q == best_q {
                    last_idx = idx;
                }
            }
            let mut ext = view.oracle.get(first_idx);
            let mut cur = first_idx;
            while cur < last_idx {
                cur += stride;
                if pq[cur] == best_q {
                    ext = ext.max(view.oracle.get(cur));
                }
            }
            return ext;
        }
        for _ in (start + 1)..end {
            idx += stride;
            let q = pq[idx];
            if q < best_q {
                best_q = q;
                first_idx = idx;
                last_idx = idx;
            } else if q == best_q {
                last_idx = idx;
            }
        }
        let mut ext = view.oracle.get(first_idx);
        let mut cur = first_idx;
        while cur < last_idx {
            cur += stride;
            if pq[cur] == best_q {
                ext = ext.min(view.oracle.get(cur));
            }
        }
        return ext;
    }
    let mut idx = base + start * stride;
    let mut ext = view.oracle.get(idx);
    if is_light {
        for _ in (start + 1)..end {
            idx += stride;
            ext = ext.max(view.oracle.get(idx));
        }
    } else {
        for _ in (start + 1)..end {
            idx += stride;
            ext = ext.min(view.oracle.get(idx));
        }
    }
    ext
}

/// Cold exact `u32` midpoint tie-breaker for `edges[k]` when `classify_q` lands in `2*q in {S, S+1}`.
/// Because `!lane.ambig`, `edges[k - 1].at() < raw_k < edges[k + 1].at()` and both stripe extremes
/// over `[edges[k - 1].at(), raw_k)` and `[raw_k, edges[k + 1].at())` are 100% bit-exact even if
/// `k - 1` or `k + 1` has already been refined.
#[cold]
#[inline(never)]
fn refine_single_edge_q_tie(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
) {
    let edge = edges[k];
    let raw_at = edge.at();
    let rising = edge.rising();
    let before = stripe_extreme_u32(view, base, stride, edges[k - 1].at(), raw_at, !rising);
    let after = stripe_extreme_u32(view, base, stride, raw_at, edges[k + 1].at(), rising);
    let flip = u32::from(rising).wrapping_sub(1);
    let high = after ^ flip;
    let low = before ^ flip;
    let middle = high - ((high - low) / 2);
    let mut at = raw_at;
    let mut idx = base + at * stride;
    if let Some(pq) = view.plane_q {
        let mid_q = to_q(middle ^ flip);
        let ge_mid = |p_idx: usize| -> bool {
            let q = pq[p_idx];
            if q == mid_q {
                (view.oracle.get(p_idx) ^ flip) >= middle
            } else if rising {
                q > mid_q
            } else {
                q < mid_q
            }
        };
        if ge_mid(idx) {
            while ge_mid(idx - stride) {
                at -= 1;
                idx -= stride;
            }
            edges[k].set_at_refined(at);
        } else {
            at += 1;
            idx += stride;
            while !ge_mid(idx) {
                at += 1;
                idx += stride;
            }
            edges[k].set_at_refined(at);
        }
    } else if (view.oracle.get(idx) ^ flip) >= middle {
        while (view.oracle.get(idx - stride) ^ flip) >= middle {
            at -= 1;
            idx -= stride;
        }
        edges[k].set_at_refined(at);
    } else {
        at += 1;
        idx += stride;
        while (view.oracle.get(idx) ^ flip) < middle {
            at += 1;
            idx += stride;
        }
        edges[k].set_at_refined(at);
    }
}

/// Inline fast check avoiding out-of-line calls to [`refine_single_edge_q`] on already-refined edges.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "guards out-of-line ramp walk with 1-bit test"
)]
fn ensure_refined_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
) {
    if !edges[k].is_refined() {
        refine_single_edge_q(edges, view, base, stride, k);
    }
}

#[inline(never)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "s in -65534..=+65024 so below_q and above_q lie strictly in -32767..=+32513"
)]
fn refine_single_edge_q_i16(
    edges: &mut [EdgeQ],
    pq: &[i16],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
) {
    let edge = edges[k];
    let s = i32::from(edges[k - 1].extreme) + i32::from(edge.extreme);
    let below_q = (s >> 1) as i16;
    let above_q = ((s + 3) >> 1) as i16;
    let rising = edge.rising();
    let flip: i16 = if rising { 0 } else { -1 };
    let hi_t: i16 = if rising { above_q } else { -below_q };
    let lo_t: i16 = if rising { below_q } else { -above_q };
    let mut at = edge.at();
    let cur_f = edge.cur ^ flip;
    let prev_f = edge.prev ^ flip;
    if cur_f >= hi_t {
        if prev_f < lo_t {
            edges[k].mark_refined();
            return;
        }
        if prev_f < hi_t {
            refine_single_edge_q_tie(edges, view, base, stride, k);
            return;
        }
        at -= 1;
        let mut idx = base + at * stride;
        loop {
            let p = pq[idx - stride] ^ flip;
            if p < lo_t {
                edges[k].set_at_refined(at);
                return;
            }
            if p < hi_t {
                refine_single_edge_q_tie(edges, view, base, stride, k);
                return;
            }
            at -= 1;
            idx -= stride;
        }
    }
    if cur_f < lo_t {
        at += 1;
        let mut idx = base + at * stride;
        loop {
            let p = pq[idx] ^ flip;
            if p >= hi_t {
                edges[k].set_at_refined(at);
                return;
            }
            if p >= lo_t {
                refine_single_edge_q_tie(edges, view, base, stride, k);
                return;
            }
            at += 1;
            idx += stride;
        }
    }
    refine_single_edge_q_tie(edges, view, base, stride, k);
}

/// Refines `edges[k]` **exactly** in-place on `EdgeQ` using threshold-hoisted rising/falling
/// ramp walks (no per-step shifts, multiplies, or direction branches), falling back to the cold
/// local-stripe `u32` tie-breaker ONLY on the `< 0.5%` of edges hitting `2*q in {S, S+1}`.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    reason = "threshold-hoisted rising/falling u32 ramp walk for single-edge refinement"
)]
fn refine_single_edge_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
) {
    let edge = edges[k];
    if edge.is_refined() {
        return;
    }
    if let Some(pq) = view.plane_q {
        refine_single_edge_q_i16(edges, pq, view, base, stride, k);
        return;
    }
    let ExactLuminance::Plane(plane) = view.oracle else {
        unreachable!("PlaneView without plane_q always wraps ExactLuminance::Plane");
    };
    let s = from_q_u32(edges[k - 1].extreme) + from_q_u32(edge.extreme);
    let below_thresh = (s >> 1) << 8;
    let above_thresh = u32::midpoint(s, 3) << 8;
    let rising = edge.rising();
    let mut at = edge.at();
    let cur = from_q_u32(edge.cur) << 8;
    let prev = from_q_u32(edge.prev) << 8;
    if rising {
        if cur >= above_thresh {
            if prev < below_thresh {
                edges[k].mark_refined();
                return;
            }
            if prev < above_thresh {
                refine_single_edge_q_tie(edges, view, base, stride, k);
                return;
            }
            at -= 1;
            let mut idx = base + at * stride;
            loop {
                let p = plane[idx - stride];
                if p < below_thresh {
                    edges[k].set_at_refined(at);
                    return;
                }
                if p < above_thresh {
                    refine_single_edge_q_tie(edges, view, base, stride, k);
                    return;
                }
                at -= 1;
                idx -= stride;
            }
        }
        if cur < below_thresh {
            at += 1;
            let mut idx = base + at * stride;
            loop {
                let p = plane[idx];
                if p >= above_thresh {
                    edges[k].set_at_refined(at);
                    return;
                }
                if p >= below_thresh {
                    refine_single_edge_q_tie(edges, view, base, stride, k);
                    return;
                }
                at += 1;
                idx += stride;
            }
        }
        refine_single_edge_q_tie(edges, view, base, stride, k);
    } else if cur < below_thresh {
        if prev >= above_thresh {
            edges[k].mark_refined();
            return;
        }
        if prev >= below_thresh {
            refine_single_edge_q_tie(edges, view, base, stride, k);
            return;
        }
        at -= 1;
        let mut idx = base + at * stride;
        loop {
            let p = plane[idx - stride];
            if p >= above_thresh {
                edges[k].set_at_refined(at);
                return;
            }
            if p >= below_thresh {
                refine_single_edge_q_tie(edges, view, base, stride, k);
                return;
            }
            at -= 1;
            idx -= stride;
        }
    } else if cur >= above_thresh {
        at += 1;
        let mut idx = base + at * stride;
        loop {
            let p = plane[idx];
            if p < below_thresh {
                edges[k].set_at_refined(at);
                return;
            }
            if p < above_thresh {
                refine_single_edge_q_tie(edges, view, base, stride, k);
                return;
            }
            at += 1;
            idx += stride;
        }
    } else {
        refine_single_edge_q_tie(edges, view, base, stride, k);
    }
}

/// Bounded probe-time refinement directly over 2 B/px `plane_q: &[i16]` (half the cache lines
/// and TLB misses of walking `plane: &[u32]`), mathematically identical to the `u32` walk.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "bounded 4-wide MLP strided i16 ramp walk for probe_step_q"
)]
fn refine_for_probe_q_walk_i16(
    edges: &mut [EdgeQ],
    pq: &[i16],
    base: usize,
    stride: usize,
    k: usize,
    need_lo: usize,
    need_hi: usize,
) -> (usize, usize) {
    let edge = edges[k];
    let raw_at = edge.at();
    let s = i32::from(edges[k - 1].extreme) + i32::from(edge.extreme);
    let below_q = (s >> 1) as i16;
    let above_q = ((s + 3) >> 1) as i16;
    let rising = edge.rising();
    let min_at = edges[k - 1].at();
    let max_at = edges[k + 1].at();
    if stride == 0 || stride > (isize::MAX as usize) / 4 {
        return (min_at, max_at);
    }
    let s2 = 2 * stride;
    let s3 = 3 * stride;
    let s4 = 4 * stride;
    // For `rising == true`:  `flip = 0`,  `v ^ flip >= above_q` <=> `v >= above_q`,
    //                                     `v ^ flip < below_q`  <=> `v < below_q`.
    // For `rising == false`: `flip = -1`, `!v = -v - 1 >= -below_q` <=> `v < below_q`,
    //                                     `!v = -v - 1 < -above_q`  <=> `v >= above_q`.
    let flip: i16 = if rising { 0 } else { -1 };
    let hi_t: i16 = if rising { above_q } else { -below_q };
    let lo_t: i16 = if rising { below_q } else { -above_q };
    let cur_f = edge.cur ^ flip;
    let prev_f = edge.prev ^ flip;
    if cur_f >= hi_t {
        if prev_f < lo_t {
            edges[k].mark_refined();
            return (raw_at, raw_at);
        }
        let mut at = raw_at;
        if prev_f >= hi_t {
            at -= 1;
            let mut idx = base + at * stride;
            if at < need_lo {
                return (min_at, at);
            }
            let p0 = pq[idx - stride] ^ flip;
            if p0 < lo_t {
                edges[k].set_at_refined(at);
                return (at, at);
            }
            if p0 >= hi_t {
                at -= 1;
                idx -= stride;
                let lo_stop = need_lo.max(min_at);
                let steps4 = at.saturating_sub(lo_stop) >> 2;
                if steps4 > 0
                    && let Some(span) = steps4.checked_mul(s4)
                    && let Some(start_idx) = idx.checked_sub(span)
                    && let Some(mut win) = pq.get(start_idx..idx)
                {
                    for _ in 0..steps4 {
                        let (rest, chunk) = win.split_at(win.len() - s4);
                        let a = chunk[s3] ^ flip;
                        let b = chunk[s2] ^ flip;
                        let c = chunk[stride] ^ flip;
                        let d = chunk[0] ^ flip;
                        if a.min(b).min(c.min(d)) < hi_t {
                            break;
                        }
                        at -= 4;
                        idx -= s4;
                        win = rest;
                    }
                }
                loop {
                    if at < need_lo {
                        edges[k].set_at_unrefined(at + 1);
                        return (min_at, at);
                    }
                    let p = pq[idx - stride] ^ flip;
                    if p < lo_t {
                        edges[k].set_at_refined(at);
                        return (at, at);
                    }
                    if p < hi_t {
                        break;
                    }
                    at -= 1;
                    idx -= stride;
                }
            }
        }
        let hi_at = at;
        if hi_at < need_lo {
            if hi_at < raw_at {
                edges[k].set_at_unrefined(hi_at + 1);
            }
            return (min_at, hi_at);
        }
        let mut lo_at = at - 1;
        let mut idx = base + lo_at * stride;
        while lo_at > min_at && (pq[idx - stride] ^ flip) >= lo_t {
            lo_at -= 1;
            idx -= stride;
        }
        (lo_at, hi_at)
    } else if cur_f < lo_t {
        let mut at = raw_at + 1;
        let mut idx = base + at * stride;
        if at > need_hi {
            return (at, max_at);
        }
        let p0 = pq[idx] ^ flip;
        if p0 >= hi_t {
            edges[k].set_at_refined(at);
            return (at, at);
        }
        if p0 < lo_t {
            at += 1;
            idx += stride;
            let hi_stop = need_hi.min(max_at);
            let steps4 = hi_stop.saturating_sub(at) >> 2;
            if steps4 > 0
                && let Some(span) = steps4.checked_mul(s4)
                && let Some(end_idx) = idx.checked_add(span)
                && let Some(mut win) = pq.get(idx..end_idx)
            {
                for _ in 0..steps4 {
                    let (chunk, rest) = win.split_at(s4);
                    let a = chunk[0] ^ flip;
                    let b = chunk[stride] ^ flip;
                    let c = chunk[s2] ^ flip;
                    let d = chunk[s3] ^ flip;
                    if a.max(b).max(c.max(d)) >= lo_t {
                        break;
                    }
                    at += 4;
                    idx += s4;
                    win = rest;
                }
            }
            loop {
                if at > need_hi {
                    edges[k].set_at_unrefined(at - 1);
                    return (at, max_at);
                }
                let p = pq[idx] ^ flip;
                if p >= hi_t {
                    edges[k].set_at_refined(at);
                    return (at, at);
                }
                if p >= lo_t {
                    break;
                }
                at += 1;
                idx += stride;
            }
        }
        let lo_at = at;
        if lo_at > need_hi {
            if lo_at > raw_at + 1 {
                edges[k].set_at_unrefined(lo_at - 1);
            }
            return (lo_at, max_at);
        }
        let mut hi_at = at + 1;
        let mut hidx = base + hi_at * stride;
        while hi_at < max_at && (pq[hidx] ^ flip) < hi_t {
            hi_at += 1;
            hidx += stride;
        }
        (lo_at, hi_at)
    } else {
        let mut lo_at = raw_at;
        let mut lidx = base + lo_at * stride;
        while lo_at > min_at && (pq[lidx - stride] ^ flip) >= lo_t {
            lo_at -= 1;
            lidx -= stride;
        }
        if lo_at > need_hi {
            return (lo_at, max_at);
        }
        let mut hi_at = raw_at + 1;
        let mut hidx = base + hi_at * stride;
        while hi_at < max_at && (pq[hidx] ^ flip) < hi_t {
            hi_at += 1;
            hidx += stride;
        }
        (lo_at, hi_at)
    }
}

/// Bounded probe-time refinement for `edges[k]` with 1-px sharp-edge fast check, 4-wide MLP
/// unrolling for strided ramps, and in-place early-stop progress commits so subsequent probes on
/// `k+1, k+2, k+3` never re-walk already-checked strided pixels.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "bounded 4-wide MLP strided ramp walk for probe_step_q"
)]
fn refine_for_probe_q_walk(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
    need_lo: usize,
    need_hi: usize,
) -> (usize, usize) {
    if let Some(pq) = view.plane_q {
        return refine_for_probe_q_walk_i16(edges, pq, base, stride, k, need_lo, need_hi);
    }
    let ExactLuminance::Plane(plane) = view.oracle else {
        unreachable!("PlaneView without plane_q always wraps ExactLuminance::Plane");
    };
    let edge = edges[k];
    let raw_at = edge.at();
    let s = from_q_u32(edges[k - 1].extreme) + from_q_u32(edge.extreme);
    let below_thresh = (s >> 1) << 8;
    let above_thresh = u32::midpoint(s, 3) << 8;
    let rising = edge.rising();
    let cur = from_q_u32(edge.cur) << 8;
    let prev = from_q_u32(edge.prev) << 8;
    let min_at = edges[k - 1].at();
    let max_at = edges[k + 1].at();
    if stride == 0 || stride > (isize::MAX as usize) / 4 {
        return (min_at, max_at);
    }
    let s2 = 2 * stride;
    let s3 = 3 * stride;
    let s4 = 4 * stride;
    // Unified branchless XOR-flip walk: cuts E-core L1I footprint in half and removes the
    // 50/50 alternating `if rising` branch.
    // For `rising == true`:  `flip = 0`, `hi_t = above_thresh`, `lo_t = below_thresh`.
    // For `rising == false`: `flip = !0`, `v ^ flip >= hi_t <=> v < below_thresh`,
    //                        `v ^ flip < lo_t <=> v >= above_thresh`.
    let flip = u32::from(rising).wrapping_sub(1);
    let hi_t = if rising {
        above_thresh
    } else {
        !(below_thresh - 1)
    };
    let lo_t = if rising {
        below_thresh
    } else {
        !above_thresh + 1
    };
    let cur_f = cur ^ flip;
    let prev_f = prev ^ flip;
    if cur_f >= hi_t {
        if prev_f < lo_t {
            edges[k].mark_refined();
            return (raw_at, raw_at);
        }
        let mut at = raw_at;
        if prev_f >= hi_t {
            at -= 1;
            let mut idx = base + at * stride;
            if at < need_lo {
                return (min_at, at);
            }
            let p0 = plane[idx - stride] ^ flip;
            if p0 < lo_t {
                edges[k].set_at_refined(at);
                return (at, at);
            }
            if p0 >= hi_t {
                at -= 1;
                idx -= stride;
                let lo_stop = need_lo.max(min_at);
                let steps4 = at.saturating_sub(lo_stop) >> 2;
                if steps4 > 0
                    && let Some(span) = steps4.checked_mul(s4)
                    && let Some(start_idx) = idx.checked_sub(span)
                    && let Some(mut win) = plane.get(start_idx..idx)
                {
                    for _ in 0..steps4 {
                        let (rest, chunk) = win.split_at(win.len() - s4);
                        let a = chunk[s3] ^ flip;
                        let b = chunk[s2] ^ flip;
                        let c = chunk[stride] ^ flip;
                        let d = chunk[0] ^ flip;
                        if a.min(b).min(c.min(d)) < hi_t {
                            break;
                        }
                        at -= 4;
                        idx -= s4;
                        win = rest;
                    }
                }
                loop {
                    if at < need_lo {
                        edges[k].set_at_unrefined(at + 1);
                        return (min_at, at);
                    }
                    let p = plane[idx - stride] ^ flip;
                    if p < lo_t {
                        edges[k].set_at_refined(at);
                        return (at, at);
                    }
                    if p < hi_t {
                        break;
                    }
                    at -= 1;
                    idx -= stride;
                }
            }
        }
        let hi_at = at;
        if hi_at < need_lo {
            if hi_at < raw_at {
                edges[k].set_at_unrefined(hi_at + 1);
            }
            return (min_at, hi_at);
        }
        let mut lo_at = at - 1;
        let mut idx = base + lo_at * stride;
        while lo_at > min_at && (plane[idx - stride] ^ flip) >= lo_t {
            lo_at -= 1;
            idx -= stride;
        }
        (lo_at, hi_at)
    } else if cur_f < lo_t {
        let mut at = raw_at + 1;
        let mut idx = base + at * stride;
        if at > need_hi {
            return (at, max_at);
        }
        let p0 = plane[idx] ^ flip;
        if p0 >= hi_t {
            edges[k].set_at_refined(at);
            return (at, at);
        }
        if p0 < lo_t {
            at += 1;
            idx += stride;
            let hi_stop = need_hi.min(max_at);
            let steps4 = hi_stop.saturating_sub(at) >> 2;
            if steps4 > 0
                && let Some(span) = steps4.checked_mul(s4)
                && let Some(end_idx) = idx.checked_add(span)
                && let Some(mut win) = plane.get(idx..end_idx)
            {
                for _ in 0..steps4 {
                    let (chunk, rest) = win.split_at(s4);
                    let a = chunk[0] ^ flip;
                    let b = chunk[stride] ^ flip;
                    let c = chunk[s2] ^ flip;
                    let d = chunk[s3] ^ flip;
                    if a.max(b).max(c.max(d)) >= lo_t {
                        break;
                    }
                    at += 4;
                    idx += s4;
                    win = rest;
                }
            }
            loop {
                if at > need_hi {
                    edges[k].set_at_unrefined(at - 1);
                    return (at, max_at);
                }
                let p = plane[idx] ^ flip;
                if p >= hi_t {
                    edges[k].set_at_refined(at);
                    return (at, at);
                }
                if p >= lo_t {
                    break;
                }
                at += 1;
                idx += stride;
            }
        }
        let lo_at = at;
        if lo_at > need_hi {
            if lo_at > raw_at + 1 {
                edges[k].set_at_unrefined(lo_at - 1);
            }
            return (lo_at, max_at);
        }
        let mut hi_at = at + 1;
        let mut hidx = base + hi_at * stride;
        while hi_at < max_at && (plane[hidx] ^ flip) < hi_t {
            hi_at += 1;
            hidx += stride;
        }
        (lo_at, hi_at)
    } else {
        let mut lo_at = raw_at;
        let mut lidx = base + lo_at * stride;
        while lo_at > min_at && (plane[lidx - stride] ^ flip) >= lo_t {
            lo_at -= 1;
            lidx -= stride;
        }
        if lo_at > need_hi {
            return (lo_at, max_at);
        }
        let mut hi_at = raw_at + 1;
        let mut hidx = base + hi_at * stride;
        while hi_at < max_at && (plane[hidx] ^ flip) < hi_t {
            hi_at += 1;
            hidx += stride;
        }
        (lo_at, hi_at)
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "1-bit refined fast check before out-of-line walk"
)]
fn refine_for_probe_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
    need_lo: usize,
    need_hi: usize,
) -> (usize, usize) {
    let edge = edges[k];
    if edge.is_refined() {
        let at = edge.at();
        return (at, at);
    }
    refine_for_probe_q_walk(edges, view, base, stride, k, need_lo, need_hi)
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "exact 3/8 interval regularity check")]
fn within_3_8_interval(a_min: usize, a_max: usize, b_min: usize, b_max: usize) -> bool {
    (a_min <= b_max + 1 || 5 * a_min <= 8 * b_max) && (b_min <= a_max + 1 || 5 * b_min <= 8 * a_max)
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "single period subtraction")]
fn period_q(edges: &[EdgeQ], index: usize) -> usize {
    edges[index].at() - edges[index - 2].at()
}

fn regular_runs_q(
    edges: &[EdgeQ],
    limits: ChainLimits,
    mut visit: impl FnMut(usize, usize, [bool; 2]),
) {
    let count = edges.len();
    if count == 0 {
        return;
    }
    let joins = |next: usize| {
        within(
            period_q(edges, next),
            period_q(edges, next - 1),
            REGULARITY_TOLERANCE,
        ) && !(next == 3 && period_q(edges, 2) > period_q(edges, 3))
            && !(next == count - 1 && period_q(edges, count - 1) > period_q(edges, count - 2))
    };
    let cut_first =
        |start: usize| start > 0 && period_q(edges, start + 2) <= period_q(edges, start + 3);
    let cut_last =
        |next: usize| next + 1 < count && period_q(edges, next) <= period_q(edges, next - 1);
    let (mut start, mut end, mut first_cut) = (0, 0, false);
    while end + 1 < count {
        let next = end + 1;
        let mut restart = None;
        let mut last_cut = false;
        if next - start >= 2 {
            if !(SHORTEST_PERIOD_STEPS..=limits.longest).contains(&period_q(edges, next)) {
                restart = Some(next - 1);
            } else if next - start >= 3 && !joins(next) {
                if next - start == 3 && cut_first(start) {
                    first_cut = true;
                } else {
                    last_cut = next - start >= 4 && cut_last(next);
                    restart = Some(next - 2);
                }
            }
        }
        if let Some(next_start) = restart {
            visit(
                start,
                if last_cut { next } else { end },
                [first_cut, last_cut],
            );
            (start, first_cut) = (next_start, false);
        }
        end = next;
    }
    visit(start, end, [first_cut, false]);
}

/// Exact 32-bit Barrett reciprocal multipliers `ceil(2^32 / d)` for `d in 2..=63`.
///
/// For any `d in 2..=63` and `q < 2^26`, `r = (d - (2^32 % d)) % d <= 62 < 2^6`,
/// so `q * r < 2^32` and `((q * u64::from(RECIP_U32[d])) >> 32) == q / d` bit-for-bit.
const RECIP_U32: [u32; 64] = {
    let mut table = [0_u32; 64];
    let mut d = 2_usize;
    while d < 64 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "for d >= 2, ceil(2^32 / d) <= 2^31 < u32::MAX"
        )]
        {
            table[d] = (1_u64 << 32).div_ceil(d as u64) as u32;
        }
        d += 1;
    }
    table
};

#[cold]
#[inline(never)]
const fn div_u64_cold(a: u64, b: u64) -> u64 {
    a / b
}

#[inline]
fn div_q16_by_intervals(q16: u64, intervals: u64) -> u64 {
    if intervals == 1 {
        q16
    } else if intervals < 64 && q16 < (1_u64 << 26) {
        #[expect(clippy::cast_possible_truncation, reason = "checked intervals < 64")]
        let recip = RECIP_U32[intervals as usize];
        (q16 * u64::from(recip)) >> 32
    } else {
        div_u64_cold(q16, intervals)
    }
}

#[inline]
fn in_band_q(
    edges: &[EdgeQ],
    start: usize,
    end: usize,
    cut: [bool; 2],
    limits: ChainLimits,
) -> Option<(u8, u16)> {
    const UNIT_SCALE: u64 = PERIOD_UNITS / (CHAIN_PERIOD_UNITS as u64);
    const _: () = assert!(UNIT_SCALE == 16);
    let first = start + usize::from(cut[0]);
    let last = end - usize::from(cut[1]);
    let length = last.saturating_sub(first) + 1;
    let pairs = length / 2;
    if pairs < super::scan::LEAST_PAIRS {
        return None;
    }
    let span = u64::try_from(edges[last].at() - edges[first].at()).expect("line fits u64");
    let intervals = u64::try_from(length - 1).expect("line fits u64");
    let twice_span = 2 * span * limits.step;
    let over_coarsest = if let Some(bound) = limits.coarsest.checked_mul(intervals) {
        twice_span > bound
    } else {
        u128::from(twice_span) > u128::from(limits.coarsest) * u128::from(intervals)
    };
    if over_coarsest {
        return None;
    }
    let q16 = twice_span >> 4;
    let period_u64 = div_q16_by_intervals(q16, intervals);
    let period = u16::try_from(period_u64).unwrap_or(u16::MAX);
    Some((u8::try_from(pairs).unwrap_or(u8::MAX), period))
}

/// Division-free band + fineness check returning `(pairs, fine_unit * (period + 1) > band_finest)`.
///
/// Exact algebra for `UNIT_SCALE == 16`: writing `band_finest = 16 * q_b + r_b` with `r_b < 16`,
/// `16 * (p + 1) > band_finest <=> p >= q_b` (`fine_thresh = band_finest >> 4`), and with
/// `period = min(q16 / intervals, u16::MAX)`:
/// - if `fine_thresh > u16::MAX`, `period < fine_thresh` so `is_fine` is always `false`;
/// - otherwise `min(q16 / intervals, u16::MAX) >= fine_thresh <=> q16 >= fine_thresh * intervals`.
#[inline]
fn in_band_fine_q(
    edges: &[EdgeQ],
    start: usize,
    end: usize,
    cut: [bool; 2],
    limits: ChainLimits,
    band_finest: u64,
) -> Option<(u8, bool)> {
    const UNIT_SCALE: u64 = PERIOD_UNITS / (CHAIN_PERIOD_UNITS as u64);
    const _: () = assert!(UNIT_SCALE == 16);
    let first = start + usize::from(cut[0]);
    let last = end - usize::from(cut[1]);
    let length = last.saturating_sub(first) + 1;
    let pairs = length / 2;
    if pairs < super::scan::LEAST_PAIRS {
        return None;
    }
    let span = u64::try_from(edges[last].at() - edges[first].at()).expect("line fits u64");
    let intervals = u64::try_from(length - 1).expect("line fits u64");
    let twice_span = 2 * span * limits.step;
    let over_coarsest = if let Some(bound) = limits.coarsest.checked_mul(intervals) {
        twice_span > bound
    } else {
        u128::from(twice_span) > u128::from(limits.coarsest) * u128::from(intervals)
    };
    if over_coarsest {
        return None;
    }
    let q16 = twice_span >> 4;
    let fine_thresh = band_finest >> 4;
    let is_fine = if fine_thresh > u64::from(u16::MAX) {
        false
    } else if let Some(bound) = fine_thresh.checked_mul(intervals) {
        q16 >= bound
    } else {
        u128::from(q16) >= u128::from(fine_thresh) * u128::from(intervals)
    };
    Some((u8::try_from(pairs).unwrap_or(u8::MAX), is_fine))
}

#[inline]
pub(super) fn finish_unrefined_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
) {
    if edges.len() <= 2 {
        return;
    }
    for k in 1..edges.len() - 1 {
        if !edges[k].is_refined() {
            refine_single_edge_q(edges, view, base, stride, k);
        }
    }
}

/// Exact step-level Boyer-Moore check on `EdgeQ` with 1-mask already-refined fast path
/// (compact in L1I) and outlined bracket + on-demand refinement slow path.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "compact 1-mask already-refined fast check"
)]
fn probe_step_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
    m: usize,
    longest: usize,
) -> bool {
    let e4: &[EdgeQ; 4] = edges[k - 3..=k].try_into().expect("k >= 3");
    if (e4[0].at_and_flags
        & e4[1].at_and_flags
        & e4[2].at_and_flags
        & e4[3].at_and_flags
        & REFINED_BIT_Q)
        != 0
    {
        let pk = e4[3].at() - e4[1].at();
        if pk < SHORTEST_PERIOD_STEPS || pk > longest {
            return false;
        }
        let pp = e4[2].at() - e4[0].at();
        return (SHORTEST_PERIOD_STEPS..=longest).contains(&pp)
            && within(pk, pp, REGULARITY_TOLERANCE)
            && !(k == 3 && pp > pk)
            && !(k == m && pk > pp);
    }
    probe_step_q_bracket(edges, view, base, stride, k, m, longest)
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "shared single-pair interval refinement avoids duplicating k/p pair closures"
)]
fn refine_probe_pair_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    hi_idx: usize,
    lo_idx: usize,
    is_k_pair: bool,
    k: usize,
    m: usize,
    longest: usize,
    l_hi: &mut usize,
    r_hi: &mut usize,
    l_lo: &mut usize,
    r_lo: &mut usize,
    p_min: &mut usize,
    p_max: &mut usize,
    other_min: usize,
    other_max: usize,
) -> bool {
    let req_lo =
        SHORTEST_PERIOD_STEPS.max(other_min.saturating_sub(1).min((5 * other_min).div_ceil(8)));
    let req_hi = longest.min((other_max + 1).max((8 * other_max) / 5));
    let (first_hi, second_hi) = if (*r_hi - *l_hi) <= (*r_lo - *l_lo) {
        (true, false)
    } else {
        (false, true)
    };
    for do_hi in [first_hi, second_hi] {
        let changed = if do_hi {
            if edges[hi_idx].is_refined() {
                false
            } else {
                let need_lo = (*l_lo).saturating_add(req_lo);
                let need_hi = (*r_lo).saturating_add(req_hi);
                (*l_hi, *r_hi) =
                    refine_for_probe_q(edges, view, base, stride, hi_idx, need_lo, need_hi);
                true
            }
        } else if edges[lo_idx].is_refined() {
            false
        } else {
            let need_lo = (*l_hi).saturating_sub(req_hi);
            let need_hi = (*r_hi).saturating_sub(req_lo);
            (*l_lo, *r_lo) =
                refine_for_probe_q(edges, view, base, stride, lo_idx, need_lo, need_hi);
            true
        };
        if changed {
            *p_min = (*l_hi).saturating_sub(*r_lo);
            *p_max = *r_hi - *l_lo;
            let (pk_lo, pk_hi, pp_lo, pp_hi) = if is_k_pair {
                (*p_min, *p_max, other_min, other_max)
            } else {
                (other_min, other_max, *p_min, *p_max)
            };
            let ok = pk_hi >= SHORTEST_PERIOD_STEPS
                && pk_lo <= longest
                && pp_hi >= SHORTEST_PERIOD_STEPS
                && pp_lo <= longest
                && within_3_8_interval(pk_lo, pk_hi, pp_lo, pp_hi)
                && !(k == 3 && pp_lo > pk_hi)
                && !(k == m && pk_lo > pp_hi);
            if !ok {
                return false;
            }
        }
    }
    true
}

/// Zero-load bracket fast reject / sharp-edge accept for `probe_step_q` — stays a tiny leaf
/// function with zero callee-saved spills on the ~80% of unrefined Boyer-Moore rejections,
/// tail-calling `probe_step_q_refine` only when at least one edge needs a strided ramp walk.
#[inline(never)]
#[expect(
    clippy::similar_names,
    reason = "pk/pp min/max bracket variables match mathematical period notation"
)]
fn probe_step_q_bracket(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
    m: usize,
    longest: usize,
) -> bool {
    assert!(k >= 3 && k <= m && m < edges.len());
    let edges = &mut edges[..=m];
    let (lk, rk) = fast_edge_bracket_q(edges, k);
    let (lk2, rk2) = fast_edge_bracket_q(edges, k - 2);
    let pk_min = lk.saturating_sub(rk2);
    let pk_max = rk - lk2;
    if pk_max < SHORTEST_PERIOD_STEPS || pk_min > longest {
        return false;
    }
    let (lk1, rk1) = fast_edge_bracket_q(edges, k - 1);
    let (lk3, rk3) = fast_edge_bracket_q(edges, k - 3);
    let pp_min = lk1.saturating_sub(rk3);
    let pp_max = rk1 - lk3;
    if pp_max < SHORTEST_PERIOD_STEPS
        || pp_min > longest
        || !within_3_8_interval(pk_min, pk_max, pp_min, pp_max)
        || (k == 3 && pp_min > pk_max)
        || (k == m && pk_min > pp_max)
    {
        return false;
    }
    let e4: &[EdgeQ; 4] = edges[k - 3..=k].try_into().expect("k >= 3");
    let unr_k = usize::from(!e4[3].is_refined()) + usize::from(!e4[1].is_refined());
    let unr_p = usize::from(!e4[2].is_refined()) + usize::from(!e4[0].is_refined());
    if (unr_k | unr_p) == 0 {
        return true;
    }
    probe_step_q_refine(
        edges, view, base, stride, k, m, longest, lk, rk, lk2, rk2, lk1, rk1, lk3, rk3, pk_min,
        pk_max, pp_min, pp_max, unr_k, unr_p,
    )
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined strided ramp-walk refinement keeps probe_step_q_bracket tiny and spill-free"
)]
fn probe_step_q_refine(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    k: usize,
    m: usize,
    longest: usize,
    mut lk: usize,
    mut rk: usize,
    mut lk2: usize,
    mut rk2: usize,
    mut lk1: usize,
    mut rk1: usize,
    mut lk3: usize,
    mut rk3: usize,
    mut pk_min: usize,
    mut pk_max: usize,
    mut pp_min: usize,
    mut pp_max: usize,
    unr_k: usize,
    unr_p: usize,
) -> bool {
    assert!(k >= 3 && k < edges.len());
    if unr_p < unr_k || (unr_p == unr_k && (rk1 - lk1) + (rk3 - lk3) < (rk - lk) + (rk2 - lk2)) {
        if !refine_probe_pair_q(
            edges,
            view,
            base,
            stride,
            k - 1,
            k - 3,
            false,
            k,
            m,
            longest,
            &mut lk1,
            &mut rk1,
            &mut lk3,
            &mut rk3,
            &mut pp_min,
            &mut pp_max,
            pk_min,
            pk_max,
        ) {
            return false;
        }
        if !refine_probe_pair_q(
            edges,
            view,
            base,
            stride,
            k,
            k - 2,
            true,
            k,
            m,
            longest,
            &mut lk,
            &mut rk,
            &mut lk2,
            &mut rk2,
            &mut pk_min,
            &mut pk_max,
            pp_min,
            pp_max,
        ) {
            return false;
        }
    } else {
        if !refine_probe_pair_q(
            edges,
            view,
            base,
            stride,
            k,
            k - 2,
            true,
            k,
            m,
            longest,
            &mut lk,
            &mut rk,
            &mut lk2,
            &mut rk2,
            &mut pk_min,
            &mut pk_max,
            pp_min,
            pp_max,
        ) {
            return false;
        }
        if !refine_probe_pair_q(
            edges,
            view,
            base,
            stride,
            k - 1,
            k - 3,
            false,
            k,
            m,
            longest,
            &mut lk1,
            &mut rk1,
            &mut lk3,
            &mut rk3,
            &mut pp_min,
            &mut pp_max,
            pk_min,
            pk_max,
        ) {
            return false;
        }
    }
    let e4: &[EdgeQ; 4] = edges[k - 3..=k].try_into().expect("k >= 3");
    if (e4[0].at_and_flags
        & e4[1].at_and_flags
        & e4[2].at_and_flags
        & e4[3].at_and_flags
        & REFINED_BIT_Q)
        == 0
    {
        for idx in [k, k - 2, k - 1, k - 3] {
            if !edges[idx].is_refined() {
                refine_single_edge_q_tie(edges, view, base, stride, idx);
            }
        }
    }
    let e4: &[EdgeQ; 4] = edges[k - 3..=k].try_into().expect("k >= 3");
    let pk = e4[3].at() - e4[1].at();
    let pp = e4[2].at() - e4[0].at();
    (SHORTEST_PERIOD_STEPS..=longest).contains(&pk)
        && (SHORTEST_PERIOD_STEPS..=longest).contains(&pp)
        && within(pk, pp, REGULARITY_TOLERANCE)
        && !(k == 3 && pp > pk)
        && !(k == m && pk > pp)
}

/// Exact Boyer-Moore probe + full interior refinement over non-ambiguous `EdgeQ` (ZERO rescan!).
#[expect(
    clippy::too_many_arguments,
    reason = "Boyer-Moore probe with 64-edge fast path and 2048-edge general path"
)]
pub(super) fn probe_and_finish_q(
    edges: &mut Vec<EdgeQ>,
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    bounds_q: (i16, i16),
    limits: ChainLimits,
    least: u8,
) -> bool {
    let m = edges.len();
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return false;
    }
    let first_rising = !edges[1].rising();
    edges[0].set_rising(first_rising);
    let end = edges.last_mut().expect("stripe");
    let end_rising = !end.rising();
    let (lo, hi) = bounds_q;
    end.extreme = if end_rising { lo } else { hi };
    let mut end_edge = EdgeQ::new(len, end_rising, i16::MIN, i16::MIN);
    end_edge.mark_refined();
    edges.push(end_edge);

    if least < 2 || m >= 2048 {
        for k in 1..m {
            refine_single_edge_q(edges, view, base, stride, k);
        }
        return true;
    }

    let w_len = 2 * usize::from(least) - 3;
    let longest = limits.longest;
    let mut ok_bits: u32 = 0;
    let mut w = 3_usize;
    let mut found = false;
    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            let bit = k - w;
            if (ok_bits >> bit) & 1 != 0 {
                continue;
            }
            if probe_step_q(edges, view, base, stride, k, m, longest) {
                ok_bits |= 1_u32 << bit;
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            let adv = (k + 1) - w;
            w = k + 1;
            ok_bits = if adv < 32 { ok_bits >> adv } else { 0 };
        } else {
            found = true;
            break;
        }
    }
    if !found {
        return false;
    }
    for k in 1..m {
        if !edges[k].is_refined() {
            refine_single_edge_q(edges, view, base, stride, k);
        }
    }
    true
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined cold found-window run emitter for strong-pixel collection"
)]
fn collect_found_window_strong_pixels_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    m: usize,
    w: usize,
    end_w: usize,
    limits: ChainLimits,
    least: u8,
    band_finest: u64,
    runs_out: &mut Vec<(u16, u16)>,
    pixels: &mut usize,
    prev_end: &mut usize,
    emitted_through: &mut usize,
) -> Option<usize> {
    let count = m + 1;
    let longest = limits.longest;
    let mut w1 = end_w;
    while w1 < m {
        let k = w1 + 1;
        if probe_step_q(edges, view, base, stride, k, m, longest) {
            w1 = k;
        } else {
            break;
        }
    }
    let (mut start, mut first_cut) = if w <= 3 {
        (0_usize, false)
    } else {
        let mut r = w - 1;
        loop {
            let (lr, rr) = fast_edge_bracket_q(edges, r);
            let (lr2, rr2) = fast_edge_bracket_q(edges, r - 2);
            if rr - lr2 < SHORTEST_PERIOD_STEPS || lr.saturating_sub(rr2) > longest {
                break (r - 1, false);
            }
            ensure_refined_q(edges, view, base, stride, r);
            ensure_refined_q(edges, view, base, stride, r - 2);
            let pr = period_q(edges, r);
            if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pr) {
                break (r - 1, false);
            }
            if r >= 3 {
                ensure_refined_q(edges, view, base, stride, r - 1);
                ensure_refined_q(edges, view, base, stride, r - 3);
                let pr1 = period_q(edges, r - 1);
                let joins_r = within(pr, pr1, REGULARITY_TOLERANCE)
                    && !(r == 3 && pr1 > pr)
                    && !(r == m && pr > pr1);
                if !joins_r && (r <= 3 || pr1 > pr) {
                    break (r - 2, false);
                }
            }
            if r <= *emitted_through + 2 || r <= 3 {
                break (*emitted_through, false);
            }
            r -= 1;
        }
    };
    let mut run_end = start;
    let stop_next = (w1 + 1).min(m);
    loop {
        let next = if w > 3 && run_end < w - 1 {
            run_end + 1
        } else {
            // Every `next` in `w..=w1` was already refined and validated by `probe_step_q`!
            if run_end < w1 {
                run_end = w1;
            }
            if run_end < stop_next {
                stop_next
            } else {
                break;
            }
        };
        let mut restart = None;
        let mut last_cut = false;
        let skip_refine =
            next == stop_next && w1 + 1 < m && !edges[next].is_refined() && next - start >= 3 && {
                let (lk, rk) = fast_edge_bracket_q(edges, next);
                let e2 = edges[next - 2].at();
                if lk.saturating_sub(e2) > longest || rk < e2 + SHORTEST_PERIOD_STEPS {
                    restart = Some(next - 1);
                    true
                } else if lk.saturating_sub(e2) > period_q(edges, next - 1) {
                    restart = Some(next - 2);
                    true
                } else {
                    false
                }
            };
        if !skip_refine {
            ensure_refined_q(edges, view, base, stride, next);
            if next - start >= 2 {
                ensure_refined_q(edges, view, base, stride, next - 2);
                let next_period = period_q(edges, next);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&next_period) {
                    restart = Some(next - 1);
                } else if next - start >= 3 {
                    ensure_refined_q(edges, view, base, stride, next - 1);
                    ensure_refined_q(edges, view, base, stride, next - 3);
                    let prev_period = period_q(edges, next - 1);
                    let joins_next = within(next_period, prev_period, REGULARITY_TOLERANCE)
                        && !(next == 3 && prev_period > next_period)
                        && !(next == m && next_period > prev_period);
                    if !joins_next {
                        if next - start == 3 && start > 0 && prev_period <= next_period {
                            first_cut = true;
                        } else {
                            last_cut =
                                next - start >= 4 && next + 1 < count && next_period <= prev_period;
                            restart = Some(next - 2);
                        }
                    }
                }
            }
        }
        if let Some(next_start) = restart {
            let run_last = if last_cut { next } else { run_end };
            if let Some((pairs, is_fine)) = in_band_fine_q(
                edges,
                start,
                run_last,
                [first_cut, last_cut],
                limits,
                band_finest,
            ) && pairs >= least
            {
                let from = edges[start].at();
                let to = edges[run_last].at();
                let fine_bit = if is_fine { 0x8000_u16 } else { 0_u16 };
                #[expect(clippy::cast_possible_truncation, reason = "MAX_Q_DIM=16383")]
                runs_out.push((from as u16, (to as u16) | fine_bit));
                let clipped = (*prev_end).max(from);
                if to > clipped {
                    *pixels += to - clipped;
                    *prev_end = to;
                }
            }
            (start, first_cut) = (next_start, false);
        }
        run_end = next;
    }
    if run_end == m {
        if let Some((pairs, is_fine)) = in_band_fine_q(
            edges,
            start,
            run_end,
            [first_cut, false],
            limits,
            band_finest,
        ) && pairs >= least
        {
            let from = edges[start].at();
            let to = edges[run_end].at();
            let fine_bit = if is_fine { 0x8000_u16 } else { 0_u16 };
            #[expect(clippy::cast_possible_truncation, reason = "MAX_Q_DIM=16383")]
            runs_out.push((from as u16, (to as u16) | fine_bit));
            let clipped = (*prev_end).max(from);
            if to > clipped {
                *pixels += to - clipped;
            }
        }
        return None;
    }
    *emitted_through = start;
    Some((w1 + 2).max(start + 3))
}

/// Window-local exact Boyer-Moore probe + strong-pixel collector directly on non-ambiguous `EdgeQ`
/// (ZERO `rescan_line_exact_u32`, refines ONLY edges inside qualifying `>= least` runs!).
/// Each entry pushed to `runs_out` is `(from_u16, to_u16 | fine_bit)` where bit 15 (`0x8000`)
/// is set iff `fine_unit * (period + 1) > band.finest`.
#[expect(
    clippy::too_many_arguments,
    reason = "window-local exact EdgeQ refinement avoids noise-edge refinement and full-line rescans"
)]
pub(super) fn probe_and_collect_strong_pixels_q(
    edges: &mut Vec<EdgeQ>,
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    bounds_q: (i16, i16),
    limits: ChainLimits,
    least: u8,
    band_finest: u64,
    runs_out: &mut Vec<(u16, u16)>,
) -> (bool, usize) {
    let m = edges.len();
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return (false, 0);
    }
    if least < 2 || m >= 2048 {
        if probe_and_finish_q(edges, view, base, stride, len, bounds_q, limits, least) {
            let mut pixels = 0_usize;
            let mut prev_end = 0_usize;
            regular_runs_q(edges, limits, |start, end, cut| {
                if let Some((pairs, is_fine)) =
                    in_band_fine_q(edges, start, end, cut, limits, band_finest)
                    && pairs >= least
                {
                    let from = edges[start].at();
                    let to = edges[end].at();
                    let fine_bit = if is_fine { 0x8000_u16 } else { 0_u16 };
                    #[expect(clippy::cast_possible_truncation, reason = "MAX_Q_DIM=16383")]
                    runs_out.push((from as u16, (to as u16) | fine_bit));
                    let clipped = prev_end.max(from);
                    if to > clipped {
                        pixels += to - clipped;
                        prev_end = to;
                    }
                }
            });
            return (true, pixels);
        }
        return (false, 0);
    }
    let first_rising = !edges[1].rising();
    edges[0].set_rising(first_rising);
    let end = edges.last_mut().expect("stripe");
    let end_rising = !end.rising();
    let (lo, hi) = bounds_q;
    end.extreme = if end_rising { lo } else { hi };
    let mut end_edge = EdgeQ::new(len, end_rising, i16::MIN, i16::MIN);
    end_edge.mark_refined();
    edges.push(end_edge);

    let w_len = 2 * usize::from(least) - 3;
    let longest = limits.longest;
    let mut ok_bits: u32 = 0;
    let mut w = 3_usize;
    let mut pixels = 0_usize;
    let mut prev_end = 0_usize;
    let mut emitted_through = 0_usize;

    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            let bit = k - w;
            if (ok_bits >> bit) & 1 != 0 {
                continue;
            }
            if probe_step_q(edges, view, base, stride, k, m, longest) {
                ok_bits |= 1_u32 << bit;
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            let adv = (k + 1) - w;
            w = k + 1;
            ok_bits = if adv < 32 { ok_bits >> adv } else { 0 };
            continue;
        }
        let Some(next_w) = collect_found_window_strong_pixels_q(
            edges,
            view,
            base,
            stride,
            m,
            w,
            end_w,
            limits,
            least,
            band_finest,
            runs_out,
            &mut pixels,
            &mut prev_end,
            &mut emitted_through,
        ) else {
            break;
        };
        w = next_w;
        ok_bits = 0;
    }

    (pixels > 0, pixels)
}

/// Window-local exact Boyer-Moore probe + direct run & extent collector on non-ambiguous `EdgeQ`.
/// Refines ONLY edges around actual qualifying windows (never refining non-run noise edges!).
/// Set `already_finalized = true` when the trailing sentinel was already pushed (e.g. Pass 1).
/// Returns `(any_strong_run, strong_pixels_union)`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "window-local exact EdgeQ refinement + run collection without refining noise edges"
)]
pub(super) fn probe_and_collect_runs_q(
    edges: &mut Vec<EdgeQ>,
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    bounds_q: (i16, i16),
    limits: ChainLimits,
    least: u8,
    band: &Band,
    already_finalized: bool,
    extent: &mut (usize, usize),
    runs: &mut Vec<(usize, usize)>,
) -> (bool, usize) {
    let m = if already_finalized {
        edges.len().saturating_sub(1)
    } else {
        edges.len()
    };
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return (false, 0);
    }
    if least < 2 || m >= 2048 {
        if already_finalized {
            finish_unrefined_q(edges, view, base, stride);
        } else if !probe_and_finish_q(edges, view, base, stride, len, bounds_q, limits, least) {
            return (false, 0);
        }
        let mut pixels = 0_usize;
        let mut prev_end = 0_usize;
        let mut any = false;
        regular_runs_q(edges, limits, |start, end, cut| {
            if let Some((pairs, is_fine)) =
                in_band_fine_q(edges, start, end, cut, limits, band.finest)
                && pairs >= least
            {
                any = true;
                let range = (edges[start].at(), edges[end].at());
                extent.0 = extent.0.min(range.0);
                extent.1 = extent.1.max(range.1);
                pixels += range.1.saturating_sub(prev_end.max(range.0));
                prev_end = prev_end.max(range.1);
                if is_fine {
                    runs.push(range);
                }
            }
        });
        return (any, pixels);
    }
    if !already_finalized {
        let first_rising = !edges[1].rising();
        edges[0].set_rising(first_rising);
        let end = edges.last_mut().expect("stripe");
        let end_rising = !end.rising();
        let (lo, hi) = bounds_q;
        end.extreme = if end_rising { lo } else { hi };
        let mut end_edge = EdgeQ::new(len, end_rising, i16::MIN, i16::MIN);
        end_edge.mark_refined();
        edges.push(end_edge);
    }

    let count = m + 1;
    let w_len = 2 * usize::from(least) - 3;
    let longest = limits.longest;
    let mut ok_bits: u32 = 0;
    let mut w = 3_usize;
    let mut any_strong = false;
    let mut pixels = 0_usize;
    let mut prev_end = 0_usize;
    let mut emitted_through = 0_usize;

    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            let bit = k - w;
            if (ok_bits >> bit) & 1 != 0 {
                continue;
            }
            if probe_step_q(edges, view, base, stride, k, m, longest) {
                ok_bits |= 1_u32 << bit;
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            let adv = (k + 1) - w;
            w = k + 1;
            ok_bits = if adv < 32 { ok_bits >> adv } else { 0 };
            continue;
        }
        let mut w1 = end_w;
        while w1 < m {
            let k = w1 + 1;
            if probe_step_q(edges, view, base, stride, k, m, longest) {
                w1 = k;
            } else {
                break;
            }
        }
        let (mut start, mut first_cut) = if w <= 3 {
            (0_usize, false)
        } else {
            let mut r = w - 1;
            loop {
                let (lr, rr) = fast_edge_bracket_q(edges, r);
                let (lr2, rr2) = fast_edge_bracket_q(edges, r - 2);
                if rr - lr2 < SHORTEST_PERIOD_STEPS || lr.saturating_sub(rr2) > longest {
                    break (r - 1, false);
                }
                ensure_refined_q(edges, view, base, stride, r);
                ensure_refined_q(edges, view, base, stride, r - 2);
                let pr = period_q(edges, r);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pr) {
                    break (r - 1, false);
                }
                if r >= 3 {
                    ensure_refined_q(edges, view, base, stride, r - 1);
                    ensure_refined_q(edges, view, base, stride, r - 3);
                    let pr1 = period_q(edges, r - 1);
                    let joins_r = within(pr, pr1, REGULARITY_TOLERANCE)
                        && !(r == 3 && pr1 > pr)
                        && !(r == m && pr > pr1);
                    if !joins_r && (r <= 3 || pr1 > pr) {
                        break (r - 2, false);
                    }
                }
                if r <= emitted_through + 2 || r <= 3 {
                    break (emitted_through, false);
                }
                r -= 1;
            }
        };
        let mut run_end = start;
        let stop_next = (w1 + 1).min(m);
        while run_end < stop_next {
            let next = run_end + 1;
            let mut restart = None;
            let mut last_cut = false;
            let skip_refine = next == stop_next
                && w1 + 1 < m
                && !edges[next].is_refined()
                && next - start >= 3
                && {
                    let (lk, rk) = fast_edge_bracket_q(edges, next);
                    let e2 = edges[next - 2].at();
                    if lk.saturating_sub(e2) > longest || rk < e2 + SHORTEST_PERIOD_STEPS {
                        restart = Some(next - 1);
                        true
                    } else if lk.saturating_sub(e2) > period_q(edges, next - 1) {
                        restart = Some(next - 2);
                        true
                    } else {
                        false
                    }
                };
            if !skip_refine {
                ensure_refined_q(edges, view, base, stride, next);
                if next - start >= 2 {
                    ensure_refined_q(edges, view, base, stride, next - 2);
                    let next_period = period_q(edges, next);
                    if !(SHORTEST_PERIOD_STEPS..=longest).contains(&next_period) {
                        restart = Some(next - 1);
                    } else if next - start >= 3 {
                        ensure_refined_q(edges, view, base, stride, next - 1);
                        ensure_refined_q(edges, view, base, stride, next - 3);
                        let prev_period = period_q(edges, next - 1);
                        let joins_next = within(next_period, prev_period, REGULARITY_TOLERANCE)
                            && !(next == 3 && prev_period > next_period)
                            && !(next == m && next_period > prev_period);
                        if !joins_next {
                            if next - start == 3 && start > 0 && prev_period <= next_period {
                                first_cut = true;
                            } else {
                                last_cut = next - start >= 4
                                    && next + 1 < count
                                    && next_period <= prev_period;
                                restart = Some(next - 2);
                            }
                        }
                    }
                }
            }
            if let Some(next_start) = restart {
                let end_idx = if last_cut { next } else { run_end };
                if let Some((pairs, is_fine)) = in_band_fine_q(
                    edges,
                    start,
                    end_idx,
                    [first_cut, last_cut],
                    limits,
                    band.finest,
                ) && pairs >= least
                {
                    any_strong = true;
                    let range = (edges[start].at(), edges[end_idx].at());
                    extent.0 = extent.0.min(range.0);
                    extent.1 = extent.1.max(range.1);
                    pixels += range.1.saturating_sub(prev_end.max(range.0));
                    prev_end = prev_end.max(range.1);
                    if is_fine {
                        runs.push(range);
                    }
                }
                (start, first_cut) = (next_start, false);
            }
            run_end = next;
        }
        if run_end == m {
            if let Some((pairs, is_fine)) = in_band_fine_q(
                edges,
                start,
                run_end,
                [first_cut, false],
                limits,
                band.finest,
            ) && pairs >= least
            {
                any_strong = true;
                let range = (edges[start].at(), edges[run_end].at());
                extent.0 = extent.0.min(range.0);
                extent.1 = extent.1.max(range.1);
                pixels += range.1.saturating_sub(prev_end.max(range.0));
                if is_fine {
                    runs.push(range);
                }
            }
            break;
        }
        emitted_through = start;
        w = (w1 + 2).max(start + 3);
        ok_bits = 0;
    }

    (any_strong, pixels)
}

/// Sets the trailing stripe extreme on `lane` from final `(lo, hi)` and returns whether `lane`
/// exhibits the 4-extreme plateau signature (`edges.len() > 2 * LEAST_PAIRS + 1` and repeating
/// `(a, b, a, b)` extremes).
#[inline]
pub(super) fn finalize_row_plateau_cand_q(lane: &mut HotLaneQ, lo: i16, hi: i16) -> bool {
    if lane.edges.len() > 1 {
        let last = lane.edges.last_mut().expect("stripe");
        last.extreme = if last.rising() { hi } else { lo };
    }
    lane.edges.len() > 2 * super::scan::LEAST_PAIRS + 1
        && lane
            .edges
            .windows(4)
            .any(|w| w[0].extreme == w[2].extreme && w[1].extreme == w[3].extreme)
}

/// Outlined scalar crossing handler for `scan_row_tile_q` so the hot 16-pixel SSE2 skip loop
/// stays tiny inside L1I (`~1.5 KiB`) and runs state-specialized 3-state loops on ramps.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined crossing handler for L1D-tiled row chunk scanner"
)]
fn scan_row_chunk_cross_q<const PAIR: bool>(
    view: PlaneView<'_>,
    row_base: usize,
    chunk: &[i16],
    pos0: usize,
    prev0: i16,
    limits: FastLaneLimitsQ,
    lo: &mut i16,
    hi: &mut i16,
    watch: &mut u8,
    lane: &mut HotLaneQ,
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let n = chunk.len();
    let mut prev_v = prev0;
    let change_q = limits.change_q;
    let change_u32 = limits.raw.change.cast_unsigned();
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let mut lower = *lo;
    let mut upper = *hi;
    let mut t = 0_usize;
    while t < n {
        if PAIR && !lane.is_synced() {
            while t < n && !lane.is_synced() {
                let v = chunk[t];
                let pos = pos0 + t;
                lane.take_diverged_one(
                    pos,
                    v,
                    prev_v,
                    &mut lower,
                    &mut upper,
                    watch,
                    peer_pool,
                    view,
                    row_base + pos,
                    1,
                    limits,
                );
                if lane.ambig {
                    *lo = lower;
                    *hi = upper;
                    return;
                }
                prev_v = v;
                t += 1;
            }
            continue;
        }
        if lower == i16::MAX {
            while t < n {
                let v = chunk[t];
                upper = upper.max(v);
                let d = upper.wrapping_sub(v).cast_unsigned();
                if d >= change_q && v <= dark_q {
                    let pos = pos0 + t;
                    if d == change_q {
                        if PAIR && lane.peer_idx != u32::MAX {
                            let peer = &mut peer_pool[lane.peer_idx as usize];
                            peer.peer_lo = lower;
                            peer.peer_hi = upper;
                            lane.state = STATE_DIVERGED;
                            break;
                        }
                        if !resolve_d_eq_change_q(
                            view,
                            row_base + pos,
                            1,
                            pos - lane.edges.last().expect("stripe").at(),
                            false,
                            change_u32,
                        ) {
                            prev_v = v;
                            t += 1;
                            continue;
                        }
                    }
                    if PAIR && v > peer_q {
                        lane.diverge_at_3state(
                            pos,
                            v,
                            prev_v,
                            false,
                            upper,
                            i16::MAX,
                            upper,
                            &mut lower,
                            &mut upper,
                            watch,
                            peer_pool,
                            peer_used,
                            limits,
                        );
                        prev_v = v;
                        t += 1;
                        break;
                    }
                    let peak = upper;
                    HotLaneQ::push_edge_3state(
                        &mut lane.edges,
                        pos,
                        v,
                        prev_v,
                        false,
                        peak,
                        &mut lower,
                        &mut upper,
                    );
                    if PAIR && lane.peer_idx != u32::MAX {
                        let peer = &mut peer_pool[lane.peer_idx as usize];
                        peer.edges.last_mut().expect("stripe").extreme = peak;
                        peer.edges.push(EdgeQ::new(pos, false, v, prev_v));
                    }
                    prev_v = v;
                    t += 1;
                    break;
                }
                prev_v = v;
                t += 1;
            }
        } else if upper == i16::MIN {
            while t < n {
                let v = chunk[t];
                lower = lower.min(v);
                let d = v.wrapping_sub(lower).cast_unsigned();
                if d >= change_q && lower <= dark_q {
                    let pos = pos0 + t;
                    if d == change_q {
                        if PAIR && lane.peer_idx != u32::MAX {
                            let peer = &mut peer_pool[lane.peer_idx as usize];
                            peer.peer_lo = lower;
                            peer.peer_hi = upper;
                            lane.state = STATE_DIVERGED;
                            break;
                        }
                        if !resolve_d_eq_change_q(
                            view,
                            row_base + pos,
                            1,
                            pos - lane.edges.last().expect("stripe").at(),
                            true,
                            change_u32,
                        ) {
                            prev_v = v;
                            t += 1;
                            continue;
                        }
                    }
                    if PAIR && lower > peer_q {
                        lane.diverge_at_3state(
                            pos,
                            v,
                            prev_v,
                            true,
                            lower,
                            lower,
                            i16::MIN,
                            &mut lower,
                            &mut upper,
                            watch,
                            peer_pool,
                            peer_used,
                            limits,
                        );
                        prev_v = v;
                        t += 1;
                        break;
                    }
                    let trough = lower;
                    HotLaneQ::push_edge_3state(
                        &mut lane.edges,
                        pos,
                        v,
                        prev_v,
                        true,
                        trough,
                        &mut lower,
                        &mut upper,
                    );
                    if PAIR && lane.peer_idx != u32::MAX {
                        let peer = &mut peer_pool[lane.peer_idx as usize];
                        peer.edges.last_mut().expect("stripe").extreme = trough;
                        peer.edges.push(EdgeQ::new(pos, true, v, prev_v));
                    }
                    prev_v = v;
                    t += 1;
                    break;
                }
                prev_v = v;
                t += 1;
            }
        } else {
            while t < n {
                let v = chunk[t];
                let nl = lower.min(v);
                let nh = upper.max(v);
                let d = nh.wrapping_sub(nl).cast_unsigned();
                if d >= change_q && nl <= dark_q {
                    let pos = pos0 + t;
                    let rising = v == nh;
                    let ok = d > change_q
                        || resolve_d_eq_change_q(
                            view,
                            row_base + pos,
                            1,
                            pos - lane.edges.last().expect("stripe").at(),
                            rising,
                            change_u32,
                        );
                    if ok {
                        let extreme = if rising { nl } else { nh };
                        if PAIR && nl > peer_q {
                            lane.diverge_at_3state(
                                pos, v, prev_v, rising, extreme, nl, nh, &mut lower, &mut upper,
                                watch, peer_pool, peer_used, limits,
                            );
                            prev_v = v;
                            t += 1;
                            break;
                        }
                        HotLaneQ::push_edge_3state(
                            &mut lane.edges,
                            pos,
                            v,
                            prev_v,
                            rising,
                            extreme,
                            &mut lower,
                            &mut upper,
                        );
                        prev_v = v;
                        t += 1;
                        break;
                    }
                }
                lower = nl;
                upper = nh;
                prev_v = v;
                t += 1;
            }
        }
    }
    *lo = lower;
    *hi = upper;
}

/// SSE2-friendly 8-element `i16` `(min, max)` tree reduction (`movdqu` + `pminsw`/`pmaxsw`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "SSE2 pminsw/pmaxsw 8-element reduction"
)]
fn minmax_i16_8(v: &[i16; 8]) -> (i16, i16) {
    let lo4 = [
        v[0].min(v[4]),
        v[1].min(v[5]),
        v[2].min(v[6]),
        v[3].min(v[7]),
    ];
    let hi4 = [
        v[0].max(v[4]),
        v[1].max(v[5]),
        v[2].max(v[6]),
        v[3].max(v[7]),
    ];
    let lo2 = [lo4[0].min(lo4[2]), lo4[1].min(lo4[3])];
    let hi2 = [hi4[0].max(hi4[2]), hi4[1].max(hi4[3])];
    (lo2[0].min(lo2[1]), hi2[0].max(hi2[1]))
}

/// SSE2-friendly 16-element `i16` `(min, max)` reduction across two 8-lane halves
/// (`movdqu` + `pminsw`/`pmaxsw`, avoiding scalar `vals[0]` live-out SLP interference).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "SSE2 pminsw/pmaxsw 16-element reduction"
)]
fn minmax_i16_16(vals: &[i16; 16]) -> (i16, i16) {
    let mut lo8 = [0_i16; 8];
    let mut hi8 = [0_i16; 8];
    for i in 0..8 {
        lo8[i] = vals[i].min(vals[i + 8]);
        hi8[i] = vals[i].max(vals[i + 8]);
    }
    let lo4 = [
        lo8[0].min(lo8[4]),
        lo8[1].min(lo8[5]),
        lo8[2].min(lo8[6]),
        lo8[3].min(lo8[7]),
    ];
    let hi4 = [
        hi8[0].max(hi8[4]),
        hi8[1].max(hi8[5]),
        hi8[2].max(hi8[6]),
        hi8[3].max(hi8[7]),
    ];
    let lo2 = [lo4[0].min(lo4[2]), lo4[1].min(lo4[3])];
    let hi2 = [hi4[0].max(hi4[2]), hi4[1].max(hi4[3])];
    (lo2[0].min(lo2[1]), hi2[0].max(hi2[1]))
}

/// Scans one horizontal tile `[tx .. tx + row_q.len()]` of an already-quantized `i16` row from
/// L1D `tile_q` or pre-quantized `plane_q`, updating `row_lo`, `row_hi`, `row_watch`, and `lane`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "L1D-tiled row chunk scanner sharing peer_pool with cols/dr/dl"
)]
fn scan_row_tile_q<const PAIR: bool>(
    view: PlaneView<'_>,
    row_base: usize,
    row_q: &[i16],
    tx: usize,
    row_blocks_q: Option<&[(i16, i16)]>,
    limits: FastLaneLimitsQ,
    lo_slot: &mut i16,
    hi_slot: &mut i16,
    watch_slot: &mut u8,
    lane: &mut HotLaneQ,
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    if lane.ambig || row_q.is_empty() {
        return;
    }
    let mut lo = if tx == 0 { row_q[0] } else { *lo_slot };
    let mut hi = if tx == 0 { row_q[0] } else { *hi_slot };
    let mut watch = if tx == 0 { 0_u8 } else { *watch_slot };
    let seg_len = row_q.len();
    let n_chunks = seg_len >> 4;
    let blk_base = tx >> 4;
    let row_blocks_q = if n_chunks > 0 {
        row_blocks_q.map(|blocks| &blocks[blk_base..blk_base + n_chunks])
    } else {
        None
    };
    let (chunks16, _) = row_q.as_chunks::<16>();
    for (chunk_idx, vals) in chunks16.iter().enumerate() {
        let local_at = chunk_idx << 4;
        let pos0 = tx + local_at;
        let mut cross_start = 0_usize;
        if !PAIR || lane.is_synced() {
            if let Some(blocks) = row_blocks_q {
                let (bmin_q, bmax_q) = blocks[chunk_idx];
                let skip_blk = if lo == i16::MAX {
                    bmax_q <= hi
                        && (hi.wrapping_sub(bmin_q).cast_unsigned() < limits.change_q
                            || bmin_q > limits.dark_q)
                } else if hi == i16::MIN {
                    bmin_q >= lo
                        && (bmax_q.wrapping_sub(lo).cast_unsigned() < limits.change_q
                            || lo > limits.dark_q)
                } else {
                    (hi.wrapping_sub(lo).cast_unsigned() < limits.change_q || lo > limits.dark_q)
                        && bmin_q >= lo
                        && bmax_q <= hi
                };
                if skip_blk {
                    continue;
                }
            }
            let (cmin, cmax) = minmax_i16_16(vals);
            let nl = lo.min(cmin);
            let nh = hi.max(cmax);
            if nh.wrapping_sub(nl).cast_unsigned() < limits.change_q || nl > limits.dark_q {
                if lo != i16::MAX {
                    lo = nl;
                }
                if hi != i16::MIN {
                    hi = nh;
                }
                continue;
            }
            let half_a: &[i16; 8] = vals[0..8].try_into().unwrap();
            let (min_a, max_a) = minmax_i16_8(half_a);
            let nl_a = lo.min(min_a);
            let nh_a = hi.max(max_a);
            if nh_a.wrapping_sub(nl_a).cast_unsigned() < limits.change_q || nl_a > limits.dark_q {
                if lo != i16::MAX {
                    lo = nl_a;
                }
                if hi != i16::MIN {
                    hi = nh_a;
                }
                cross_start = 8;
            }
        } else {
            let (cmin, cmax) = minmax_i16_16(vals);
            let peer = &mut peer_pool[lane.peer_idx as usize];
            let wnl = lo.min(cmin);
            let wnh = hi.max(cmax);
            let (plo0, phi0) = if lane.is_dormant_peer() {
                (peer.peer_lo, peer.peer_hi.max(hi))
            } else {
                (peer.peer_lo, peer.peer_hi)
            };
            let pnl = plo0.min(cmin);
            let pnh = phi0.max(cmax);
            if (wnh.wrapping_sub(wnl).cast_unsigned() < limits.change_q || wnl > limits.dark_q)
                && (pnh.wrapping_sub(pnl).cast_unsigned() < limits.change_q || pnl > limits.peer_q)
            {
                let new_wlo = if lo == i16::MAX { i16::MAX } else { wnl };
                let new_whi = if hi == i16::MIN { i16::MIN } else { wnh };
                let new_plo = if plo0 == i16::MAX { i16::MAX } else { pnl };
                let new_phi = if phi0 == i16::MIN { i16::MIN } else { pnh };
                lane.store_diverged_peer(
                    new_wlo, new_whi, new_plo, new_phi, &mut lo, &mut hi, &mut watch, peer, limits,
                );
                continue;
            }
        }
        let prev0 = if cross_start > 0 {
            vals[cross_start - 1]
        } else if local_at > 0 {
            row_q[local_at - 1]
        } else if tx > 0 {
            view.get_q(row_base + tx - 1)
        } else {
            row_q[0]
        };
        scan_row_chunk_cross_q::<PAIR>(
            view,
            row_base,
            &vals[cross_start..],
            pos0 + cross_start,
            prev0,
            limits,
            &mut lo,
            &mut hi,
            &mut watch,
            lane,
            peer_pool,
            peer_used,
        );
        if lane.ambig {
            *lo_slot = lo;
            *hi_slot = hi;
            *watch_slot = watch;
            return;
        }
    }
    let local_at = n_chunks << 4;
    if local_at < seg_len {
        let prev0 = if local_at > 0 {
            row_q[local_at - 1]
        } else if tx > 0 {
            view.get_q(row_base + tx - 1)
        } else {
            row_q[0]
        };
        scan_row_chunk_cross_q::<PAIR>(
            view,
            row_base,
            &row_q[local_at..seg_len],
            tx + local_at,
            prev0,
            limits,
            &mut lo,
            &mut hi,
            &mut watch,
            lane,
            peer_pool,
            peer_used,
        );
    }
    *lo_slot = lo;
    *hi_slot = hi;
    *watch_slot = watch;
}

/// Fast 16-pixel SSE2 `i16` row scanner for `Direction::Rows`, scanning wide (and optionally
/// peer when `PAIR == true`) in a single contiguous L1D pass with exact `d == change_q` resolution.
/// Returns `(w_lo, w_hi, p_lo, p_hi, has_plateau_cand)`.
/// On the `< 0.01%` row where `wide.ambig` becomes `true`, caller falls back to `find_edges_absolute_raw`.
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "16-pixel SSE2 i16 row pre-scanner with block skip, in-register min/max, and exact d==change_q check"
)]
pub(super) fn scan_row_q<const PAIR: bool>(
    view: PlaneView<'_>,
    row_base: usize,
    len: usize,
    row_blocks: Option<&[(u32, u32)]>,
    limits: FastLaneLimitsQ,
    wide: &mut HotLaneQ,
    peer_pool: &mut Vec<PeerLaneQ>,
) -> (i16, i16, i16, i16, bool) {
    wide.reset();
    if len == 0 {
        return (0, 0, 0, 0, false);
    }
    let first_q = view.get_q(row_base);
    let mut lo = first_q;
    let mut hi = first_q;
    let mut watch = 0_u8;
    let mut peer_used = 0_usize;
    let row_q_opt = view.plane_q.map(|pq| &pq[row_base..row_base + len]);
    let row_u_opt = match view.oracle {
        ExactLuminance::Plane(p) => Some(&p[row_base..row_base + len]),
        ExactLuminance::Frame { .. } => None,
    };
    let mut at = 0_usize;
    while at + 16 <= len {
        if let Some(blocks) = row_blocks
            && (!PAIR || wide.is_synced())
        {
            let (bmin_u, bmax_u) = blocks[at >> 4];
            let bmin_q = to_q(bmin_u);
            let bmax_q = to_q(bmax_u);
            let skip_blk = if lo == i16::MAX {
                bmax_q <= hi
                    && (hi.wrapping_sub(bmin_q).cast_unsigned() < limits.change_q
                        || bmin_q > limits.dark_q)
            } else if hi == i16::MIN {
                bmin_q >= lo
                    && (bmax_q.wrapping_sub(lo).cast_unsigned() < limits.change_q
                        || lo > limits.dark_q)
            } else {
                (hi.wrapping_sub(lo).cast_unsigned() < limits.change_q || lo > limits.dark_q)
                    && bmin_q >= lo
                    && bmax_q <= hi
            };
            if skip_blk {
                at += 16;
                continue;
            }
        }
        let vals: [i16; 16] = if let Some(rq) = row_q_opt {
            rq[at..at + 16].try_into().expect("16-pixel row_q chunk")
        } else {
            let src: &[u32; 16] = row_u_opt.expect("PlaneView without plane_q wraps Plane")
                [at..at + 16]
                .try_into()
                .expect("16-pixel row chunk");
            let mut out = [0_i16; 16];
            for k in 0..16 {
                out[k] = to_q(src[k]);
            }
            out
        };
        let mut min8 = [0_i16; 8];
        let mut max8 = [0_i16; 8];
        for k in 0..8 {
            min8[k] = vals[k].min(vals[k + 8]);
            max8[k] = vals[k].max(vals[k + 8]);
        }
        let min4 = [
            min8[0].min(min8[4]),
            min8[1].min(min8[5]),
            min8[2].min(min8[6]),
            min8[3].min(min8[7]),
        ];
        let max4 = [
            max8[0].max(max8[4]),
            max8[1].max(max8[5]),
            max8[2].max(max8[6]),
            max8[3].max(max8[7]),
        ];
        let cmin = min4[0].min(min4[2]).min(min4[1].min(min4[3]));
        let cmax = max4[0].max(max4[2]).max(max4[1].max(max4[3]));
        if !PAIR || wide.is_synced() {
            let nl = lo.min(cmin);
            let nh = hi.max(cmax);
            if nh.wrapping_sub(nl).cast_unsigned() < limits.change_q || nl > limits.dark_q {
                if lo != i16::MAX {
                    lo = nl;
                }
                if hi != i16::MIN {
                    hi = nh;
                }
                at += 16;
                continue;
            }
        } else {
            let peer = &mut peer_pool[wide.peer_idx as usize];
            let wnl = lo.min(cmin);
            let wnh = hi.max(cmax);
            let (plo0, phi0) = if wide.is_dormant_peer() {
                (peer.peer_lo, peer.peer_hi.max(hi))
            } else {
                (peer.peer_lo, peer.peer_hi)
            };
            let pnl = plo0.min(cmin);
            let pnh = phi0.max(cmax);
            if (wnh.wrapping_sub(wnl).cast_unsigned() < limits.change_q || wnl > limits.dark_q)
                && (pnh.wrapping_sub(pnl).cast_unsigned() < limits.change_q || pnl > limits.peer_q)
            {
                let new_wlo = if lo == i16::MAX { i16::MAX } else { wnl };
                let new_whi = if hi == i16::MIN { i16::MIN } else { wnh };
                let new_plo = if plo0 == i16::MAX { i16::MAX } else { pnl };
                let new_phi = if phi0 == i16::MIN { i16::MIN } else { pnh };
                wide.store_diverged_peer(
                    new_wlo, new_whi, new_plo, new_phi, &mut lo, &mut hi, &mut watch, peer, limits,
                );
                at += 16;
                continue;
            }
        }
        let mut prev_v = if at > 0 {
            view.get_q(row_base + at - 1)
        } else {
            vals[0]
        };
        for (t, &v) in vals.iter().enumerate() {
            let pos = at + t;
            if PAIR {
                wide.take_pair(
                    pos,
                    v,
                    prev_v,
                    &mut lo,
                    &mut hi,
                    &mut watch,
                    peer_pool,
                    &mut peer_used,
                    view,
                    row_base + pos,
                    1,
                    limits,
                );
            } else {
                wide.take_single(
                    pos,
                    v,
                    prev_v,
                    &mut lo,
                    &mut hi,
                    view,
                    row_base + pos,
                    1,
                    limits,
                );
            }
            if wide.ambig {
                return (lo, hi, lo, hi, false);
            }
            prev_v = v;
        }
        at += 16;
    }
    let mut prev_v = if at > 0 && at < len {
        view.get_q(row_base + at - 1)
    } else {
        first_q
    };
    while at < len {
        let v = view.get_q(row_base + at);
        if PAIR {
            wide.take_pair(
                at,
                v,
                prev_v,
                &mut lo,
                &mut hi,
                &mut watch,
                peer_pool,
                &mut peer_used,
                view,
                row_base + at,
                1,
                limits,
            );
        } else {
            wide.take_single(
                at,
                v,
                prev_v,
                &mut lo,
                &mut hi,
                view,
                row_base + at,
                1,
                limits,
            );
        }
        if wide.ambig {
            return (lo, hi, lo, hi, false);
        }
        prev_v = v;
        at += 1;
    }
    if wide.edges.len() > 1 {
        let last = wide.edges.last_mut().expect("stripe");
        last.extreme = if last.rising() { hi } else { lo };
    }
    let has_plateau_cand = wide.edges.len() > 2 * super::scan::LEAST_PAIRS + 1
        && wide
            .edges
            .windows(4)
            .any(|w| w[0].extreme == w[2].extreme && w[1].extreme == w[3].extreme);
    let (p_lo, p_hi) = if PAIR && wide.peer_idx != u32::MAX && !wide.is_synced() {
        let p = &peer_pool[wide.peer_idx as usize];
        if wide.is_dormant_peer() {
            (p.peer_lo, p.peer_hi.max(hi))
        } else {
            (p.peer_lo, p.peer_hi)
        }
    } else {
        (lo, hi)
    };
    (lo, hi, p_lo, p_hi, has_plateau_cand)
}

/// Window-local exact Boyer-Moore probe + direct compact-chain writer on non-ambiguous `EdgeQ`
/// A strong regular run (`pairs >= strong_pairs`) recorded directly during `compact_planes`
/// `StrongOnly` / `All` / `StrongPlusWeakMasked` so `emit_surviving_map_into` and
/// `rm_q_collect_diff_tiles` can emit stripes directly from already-refined `EdgeQ`s without
/// scanning `compact[0..4]` or re-running `finish_unrefined_q` + `regular_runs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecordedStrongRun {
    pub(super) start: u16,
    pub(super) end: u16,
    pub(super) c_first: u16,
    pub(super) c_last: u16,
    pub(super) pairs: u8,
    pub(super) period: u16,
}

/// Sink for recording accepted strong runs of one line during `probe_q_and_write_compact_chains`.
pub(super) struct StrongRunRecorder<'a> {
    pub(super) runs: &'a mut Vec<RecordedStrongRun>,
    pub(super) base_len: usize,
    pub(super) overflow: bool,
}

#[inline]
fn record_strong_run(
    rec: &mut StrongRunRecorder<'_>,
    draw_start: usize,
    end: usize,
    c_first: usize,
    c_last: usize,
    pairs: u8,
    period: u16,
) {
    if draw_start >= end {
        return;
    }
    let (Ok(s), Ok(e), Ok(cf), Ok(cl)) = (
        u16::try_from(draw_start),
        u16::try_from(end),
        u16::try_from(c_first),
        u16::try_from(c_last),
    ) else {
        rec.overflow = true;
        return;
    };
    while rec.runs.len() > rec.base_len && rec.runs.last().is_some_and(|p| p.end > s) {
        let prev = rec.runs.last_mut().expect("non-empty runs");
        if prev.start >= s {
            rec.runs.pop();
        } else {
            prev.end = s;
            break;
        }
    }
    rec.runs.push(RecordedStrongRun {
        start: s,
        end: e,
        c_first: cf,
        c_last: cl,
        pairs,
        period,
    });
}

/// Write mode for `probe_and_write_compact_chains_q`.
pub(super) enum CompactWriteMode<'a> {
    /// Emit both weak (`>= weak_least`) and strong (`>= least`) runs.
    All,
    /// Emit both weak (`>= weak_least`) and strong (`>= least`) runs in one pass, and mark
    /// tiles touched by strong fine runs (`period >= min_fine_period`) in `fine_tile_mask`.
    AllWithFineMask {
        min_fine_period: u16,
        tile_side: usize,
        tile_cols: usize,
        dir: u8,
        line_row: usize,
        line_col: usize,
        fine_tile_mask: &'a mut [u64],
        any_fine: &'a mut bool,
    },
    /// Emit ONLY strong runs (`pairs >= least`) and mark tiles touched by strong fine runs
    /// (`period >= min_fine_period`) in `fine_tile_mask`.
    StrongOnly {
        min_fine_period: u16,
        tile_side: usize,
        tile_cols: usize,
        dir: u8,
        line_row: usize,
        line_col: usize,
        fine_tile_mask: &'a mut [u64],
        any_fine: &'a mut bool,
    },
    /// Emit ONLY strong runs (`pairs >= least`) without recording a fine-tile mask.
    StrongOnlyNoMask,
    /// Emit all strong runs (`pairs >= least`) across the full line AND weak runs (`pairs < least`)
    /// clipped to `[active_lo, active_hi)` (and `seg_mask` chunks when present) in one pass.
    StrongPlusWeakMasked {
        active_lo: usize,
        active_hi: usize,
        seg_mask: Option<[u64; 2]>,
    },
    /// Phase-2 write-only weak backfill after `StrongOnly`: skips strong runs and writes weak runs
    /// only into non-strong pixels (`*slot < 32768`), clipped to `[active_lo, active_hi)` (and
    /// active 16-pixel chunks of `seg_mask` when present), restricting Boyer-Moore probing to
    /// windows that can overlap active chunks.
    WeakMasked {
        active_lo: usize,
        active_hi: usize,
        seg_mask: Option<[u64; 2]>,
    },
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "bounds-check-free contiguous/strided compact-plane span fill"
)]
fn fill_strided(
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    from: usize,
    to: usize,
    value: u16,
) {
    if from >= to {
        return;
    }
    let start = out_base + from * out_step;
    let count = to - from;
    if out_step == 1 {
        target[start..start + count].fill(value);
    } else {
        for slot in target[start..=start + (count - 1) * out_step]
            .iter_mut()
            .step_by(out_step)
        {
            *slot = value;
        }
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "bounds-check-free contiguous/strided weak-only compact-plane span fill"
)]
fn fill_strided_weak(
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    from: usize,
    to: usize,
    value: u16,
) {
    if from >= to {
        return;
    }
    let start = out_base + from * out_step;
    let count = to - from;
    if out_step == 1 {
        for slot in &mut target[start..start + count] {
            if *slot < 32768 {
                *slot = value;
            }
        }
    } else {
        for slot in target[start..=start + (count - 1) * out_step]
            .iter_mut()
            .step_by(out_step)
        {
            if *slot < 32768 {
                *slot = value;
            }
        }
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    reason = "specialize tile_side==16 shift/mask hot path vs cold general division path"
)]
fn mark_fine_tiles_segment_impl<const SIDE16: bool>(
    pos_start: usize,
    pos_end: usize,
    dir: u8,
    line_row: usize,
    line_col: usize,
    tile_side: usize,
    tile_cols: usize,
    fine_tile_mask: &mut [u64],
) {
    let div_side = |v: usize| if SIDE16 { v >> 4 } else { v / tile_side };
    let rem_side = |v: usize| if SIDE16 { v & 15 } else { v % tile_side };
    let side = if SIDE16 { 16 } else { tile_side };
    match dir {
        0 => {
            let ty = div_side(line_row);
            let tx0 = div_side(pos_start);
            let tx1 = div_side(pos_end - 1);
            let base_t = ty * tile_cols;
            for tx in tx0..=tx1 {
                let t = base_t + tx;
                fine_tile_mask[t >> 6] |= 1_u64 << (t & 63);
            }
        }
        1 => {
            let tx = div_side(line_col);
            let ty0 = div_side(pos_start);
            let ty1 = div_side(pos_end - 1);
            for ty in ty0..=ty1 {
                let t = ty * tile_cols + tx;
                fine_tile_mask[t >> 6] |= 1_u64 << (t & 63);
            }
        }
        2 => {
            let mut pos = pos_start;
            while pos < pos_end {
                let r = line_row + pos;
                let c = line_col + pos;
                let t = div_side(r) * tile_cols + div_side(c);
                fine_tile_mask[t >> 6] |= 1_u64 << (t & 63);
                let row_rem = side - rem_side(r);
                let col_rem = side - rem_side(c);
                pos += row_rem.min(col_rem);
            }
        }
        _ => {
            let mut pos = pos_start;
            while pos < pos_end {
                let r = line_row + pos;
                let c = line_col - pos;
                let t = div_side(r) * tile_cols + div_side(c);
                fine_tile_mask[t >> 6] |= 1_u64 << (t & 63);
                let row_rem = side - rem_side(r);
                let col_rem = rem_side(c) + 1;
                pos += row_rem.min(col_rem);
            }
        }
    }
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments, reason = "cold non-16 tile_side fallback")]
fn mark_fine_tiles_segment_general(
    pos_start: usize,
    pos_end: usize,
    dir: u8,
    line_row: usize,
    line_col: usize,
    tile_side: usize,
    tile_cols: usize,
    fine_tile_mask: &mut [u64],
) {
    mark_fine_tiles_segment_impl::<false>(
        pos_start,
        pos_end,
        dir,
        line_row,
        line_col,
        tile_side,
        tile_cols,
        fine_tile_mask,
    );
}

#[inline]
#[expect(clippy::too_many_arguments, reason = "tile segment bitmask setter")]
fn mark_fine_tiles_segment(
    pos_start: usize,
    pos_end: usize,
    dir: u8,
    line_row: usize,
    line_col: usize,
    tile_side: usize,
    tile_cols: usize,
    fine_tile_mask: &mut [u64],
) {
    if pos_start >= pos_end {
        return;
    }
    if tile_side == 16 {
        mark_fine_tiles_segment_impl::<true>(
            pos_start,
            pos_end,
            dir,
            line_row,
            line_col,
            16,
            tile_cols,
            fine_tile_mask,
        );
    } else {
        mark_fine_tiles_segment_general(
            pos_start,
            pos_end,
            dir,
            line_row,
            line_col,
            tile_side,
            tile_cols,
            fine_tile_mask,
        );
    }
}

struct CompactEmitState {
    previous_end: usize,
    previous_pairs: u8,
    prev_weak_end: usize,
    wrote_lo: usize,
    wrote_hi: usize,
}

impl Default for CompactEmitState {
    fn default() -> Self {
        Self {
            previous_end: 0,
            previous_pairs: 0,
            prev_weak_end: 0,
            wrote_lo: usize::MAX,
            wrote_hi: 0,
        }
    }
}

impl CompactEmitState {
    #[inline]
    fn note_write(&mut self, lo: usize, hi: usize) {
        if lo < hi {
            self.wrote_lo = self.wrote_lo.min(lo);
            self.wrote_hi = self.wrote_hi.max(hi);
        }
    }

    #[inline]
    const fn written_span(&self) -> Option<(usize, usize)> {
        if self.wrote_lo < self.wrote_hi {
            Some((self.wrote_lo, self.wrote_hi))
        } else {
            None
        }
    }
}

#[inline]
fn fill_strong_stripes(
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    edges: &[EdgeQ],
    draw_start: usize,
    end: usize,
    period: u16,
) {
    let e0 = edges[draw_start].at();
    let e_end = edges[end].at();
    if e0 >= e_end {
        return;
    }
    let val_base = period | 32768;
    if out_step == 1 {
        let dst = &mut target[out_base + e0..out_base + e_end];
        for stripe in draw_start..end {
            let a = edges[stripe].at() - e0;
            let b = edges[stripe + 1].at() - e0;
            if a < b {
                let value = val_base | (u16::from(edges[stripe].rising()) << 14);
                dst[a..b].fill(value);
            }
        }
    } else {
        let start = out_base + e0 * out_step;
        let last = out_base + (e_end - 1) * out_step;
        let dst = &mut target[start..=last];
        let mut off = 0_usize;
        let mut cur = e0;
        for stripe in draw_start..end {
            let next = edges[stripe + 1].at();
            if next > cur {
                let count = next - cur;
                let value = val_base | (u16::from(edges[stripe].rising()) << 14);
                let end_off = off + (count - 1) * out_step;
                for slot in dst[off..=end_off].iter_mut().step_by(out_step) {
                    *slot = value;
                }
                off = end_off + out_step;
                cur = next;
            }
        }
    }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "single shared compact-chain run writer eliminates 3x closure duplication (~10 KiB L1I)"
)]
fn emit_compact_run_q(
    edges: &[EdgeQ],
    start: usize,
    end: usize,
    cut: [bool; 2],
    limits: ChainLimits,
    least: u8,
    mode: &mut CompactWriteMode<'_>,
    state: &mut CompactEmitState,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    recorder: &mut Option<&mut StrongRunRecorder<'_>>,
) {
    let Some((pairs, period)) = in_band_q(edges, start, end, cut, limits) else {
        return;
    };
    let draw_start = if state.previous_pairs >= pairs {
        state.previous_end.max(start)
    } else {
        start
    };
    state.previous_end = end;
    state.previous_pairs = pairs;
    if pairs >= least
        && let Some(rec) = recorder.as_deref_mut()
    {
        let c_first = start + usize::from(cut[0]);
        let c_last = end - usize::from(cut[1]);
        record_strong_run(rec, draw_start, end, c_first, c_last, pairs, period);
    }
    match mode {
        CompactWriteMode::StrongOnly {
            min_fine_period,
            tile_side,
            tile_cols,
            dir,
            line_row,
            line_col,
            fine_tile_mask,
            any_fine,
        } => {
            if pairs < least {
                return;
            }
            fill_strong_stripes(target, out_base, out_step, edges, draw_start, end, period);
            state.note_write(edges[draw_start].at(), edges[end].at());
            if period >= *min_fine_period {
                **any_fine = true;
                mark_fine_tiles_segment(
                    edges[draw_start].at(),
                    edges[end].at(),
                    *dir,
                    *line_row,
                    *line_col,
                    *tile_side,
                    *tile_cols,
                    fine_tile_mask,
                );
            }
        }
        CompactWriteMode::All => {
            if pairs < least {
                fill_strided(
                    target,
                    out_base,
                    out_step,
                    edges[draw_start].at(),
                    edges[end].at(),
                    period,
                );
            } else {
                fill_strong_stripes(target, out_base, out_step, edges, draw_start, end, period);
            }
            state.note_write(edges[draw_start].at(), edges[end].at());
        }
        CompactWriteMode::AllWithFineMask {
            min_fine_period,
            tile_side,
            tile_cols,
            dir,
            line_row,
            line_col,
            fine_tile_mask,
            any_fine,
        } => {
            if pairs < least {
                fill_strided(
                    target,
                    out_base,
                    out_step,
                    edges[draw_start].at(),
                    edges[end].at(),
                    period,
                );
            } else {
                fill_strong_stripes(target, out_base, out_step, edges, draw_start, end, period);
                if period >= *min_fine_period {
                    **any_fine = true;
                    mark_fine_tiles_segment(
                        edges[draw_start].at(),
                        edges[end].at(),
                        *dir,
                        *line_row,
                        *line_col,
                        *tile_side,
                        *tile_cols,
                        fine_tile_mask,
                    );
                }
            }
            state.note_write(edges[draw_start].at(), edges[end].at());
        }
        CompactWriteMode::StrongOnlyNoMask => {
            if pairs < least {
                return;
            }
            fill_strong_stripes(target, out_base, out_step, edges, draw_start, end, period);
            state.note_write(edges[draw_start].at(), edges[end].at());
        }
        CompactWriteMode::StrongPlusWeakMasked {
            active_lo,
            active_hi,
            seg_mask,
        } => {
            if pairs >= least {
                fill_strong_stripes(target, out_base, out_step, edges, draw_start, end, period);
                state.note_write(edges[draw_start].at(), edges[end].at());
            } else {
                let lo = edges[draw_start].at().max(*active_lo);
                let hi = edges[end].at().min(*active_hi);
                if lo < hi {
                    if let Some(sm) = *seg_mask {
                        let mut cur = lo;
                        while cur < hi {
                            let c = cur >> 4;
                            let c_end = ((c + 1) << 4).min(hi);
                            if c >= 128 || ((sm[c >> 6] >> (c & 63)) & 1) != 0 {
                                fill_strided(target, out_base, out_step, cur, c_end, period);
                                state.note_write(cur, c_end);
                            }
                            cur = c_end;
                        }
                    } else {
                        fill_strided(target, out_base, out_step, lo, hi, period);
                        state.note_write(lo, hi);
                    }
                }
            }
        }
        CompactWriteMode::WeakMasked {
            active_lo,
            active_hi,
            seg_mask,
        } => {
            if pairs >= least {
                return;
            }
            let lo = edges[draw_start].at().max(*active_lo);
            let hi = edges[end].at().min(*active_hi);
            if lo < hi {
                if let Some(sm) = *seg_mask {
                    let mut cur = lo;
                    while cur < hi {
                        let c = cur >> 4;
                        let c_end = ((c + 1) << 4).min(hi);
                        if c >= 128 || ((sm[c >> 6] >> (c & 63)) & 1) != 0 {
                            fill_strided_weak(target, out_base, out_step, cur, c_end, period);
                            state.note_write(cur, c_end);
                            state.prev_weak_end = end;
                        }
                        cur = c_end;
                    }
                } else {
                    fill_strided_weak(target, out_base, out_step, lo, hi, period);
                    state.note_write(lo, hi);
                    state.prev_weak_end = end;
                }
            }
        }
    }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined found-window refinement + O(1) interior skip keeps Boyer-Moore loop tiny in L1I"
)]
fn process_found_window_compact_q(
    edges: &mut [EdgeQ],
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    m: usize,
    w: usize,
    end_w: usize,
    limits: ChainLimits,
    least: u8,
    mode: &mut CompactWriteMode<'_>,
    state: &mut CompactEmitState,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    emitted_through: &mut usize,
    recorder: &mut Option<&mut StrongRunRecorder<'_>>,
) -> Option<usize> {
    let count = m + 1;
    let longest = limits.longest;
    let mut w1 = end_w;
    while w1 < m {
        let k = w1 + 1;
        if probe_step_q(edges, view, base, stride, k, m, longest) {
            w1 = k;
        } else {
            break;
        }
    }
    let (mut start, mut first_cut) = if w <= 3 {
        (0_usize, false)
    } else {
        let mut r = w - 1;
        loop {
            let (lr, rr) = fast_edge_bracket_q(edges, r);
            let (lr2, rr2) = fast_edge_bracket_q(edges, r - 2);
            if rr - lr2 < SHORTEST_PERIOD_STEPS || lr.saturating_sub(rr2) > longest {
                break (r - 1, false);
            }
            ensure_refined_q(edges, view, base, stride, r);
            ensure_refined_q(edges, view, base, stride, r - 2);
            let pr = period_q(edges, r);
            if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pr) {
                break (r - 1, false);
            }
            if r >= 3 {
                ensure_refined_q(edges, view, base, stride, r - 1);
                ensure_refined_q(edges, view, base, stride, r - 3);
                let pr1 = period_q(edges, r - 1);
                let joins_r = within(pr, pr1, REGULARITY_TOLERANCE)
                    && !(r == 3 && pr1 > pr)
                    && !(r == m && pr > pr1);
                if !joins_r && (r <= 3 || pr1 > pr) {
                    break (r - 2, false);
                }
            }
            if r <= *emitted_through + 2 || r <= 3 {
                break (*emitted_through, false);
            }
            r -= 1;
        }
    };
    let mut run_end = start;
    let stop_next = (w1 + 1).min(m);
    loop {
        let next = if w > 3 && run_end < w - 1 {
            run_end + 1
        } else {
            // Every `next` in `w..=w1` was already refined and validated by `probe_step_q`!
            if run_end < w1 {
                run_end = w1;
            }
            if run_end < stop_next {
                stop_next
            } else {
                break;
            }
        };
        let mut restart = None;
        let mut last_cut = false;
        let skip_refine =
            next == stop_next && w1 + 1 < m && !edges[next].is_refined() && next - start >= 3 && {
                let (lk, rk) = fast_edge_bracket_q(edges, next);
                let e2 = edges[next - 2].at();
                if lk.saturating_sub(e2) > longest || rk < e2 + SHORTEST_PERIOD_STEPS {
                    restart = Some(next - 1);
                    true
                } else if lk.saturating_sub(e2) > period_q(edges, next - 1) {
                    restart = Some(next - 2);
                    true
                } else {
                    false
                }
            };
        if !skip_refine {
            ensure_refined_q(edges, view, base, stride, next);
            if next - start >= 2 {
                ensure_refined_q(edges, view, base, stride, next - 2);
                let next_period = period_q(edges, next);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&next_period) {
                    restart = Some(next - 1);
                } else if next - start >= 3 {
                    ensure_refined_q(edges, view, base, stride, next - 1);
                    ensure_refined_q(edges, view, base, stride, next - 3);
                    let prev_period = period_q(edges, next - 1);
                    let joins_next = within(next_period, prev_period, REGULARITY_TOLERANCE)
                        && !(next == 3 && prev_period > next_period)
                        && !(next == m && next_period > prev_period);
                    if !joins_next {
                        if next - start == 3 && start > 0 && prev_period <= next_period {
                            first_cut = true;
                        } else {
                            last_cut =
                                next - start >= 4 && next + 1 < count && next_period <= prev_period;
                            restart = Some(next - 2);
                        }
                    }
                }
            }
        }
        if let Some(next_start) = restart {
            let run_last = if last_cut { next } else { run_end };
            emit_compact_run_q(
                edges,
                start,
                run_last,
                [first_cut, last_cut],
                limits,
                least,
                mode,
                state,
                target,
                out_base,
                out_step,
                recorder,
            );
            (start, first_cut) = (next_start, false);
        }
        run_end = next;
    }
    if run_end == m {
        emit_compact_run_q(
            edges,
            start,
            run_end,
            [first_cut, false],
            limits,
            least,
            mode,
            state,
            target,
            out_base,
            out_step,
            recorder,
        );
        return None;
    }
    *emitted_through = start;
    Some((w1 + 2).max(start + 3))
}

/// (ZERO `rescan_line_exact_u32`!).
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "test convenience wrapper forwarding to probe_and_write_compact_chains_q_impl without recorder"
)]
pub(super) fn probe_and_write_compact_chains_q(
    edges: &mut Vec<EdgeQ>,
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    bounds_q: (i16, i16),
    limits: ChainLimits,
    weak_least: u8,
    least: u8,
    mode: CompactWriteMode<'_>,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
) -> Option<(usize, usize)> {
    probe_and_write_compact_chains_q_impl(
        edges, view, base, stride, len, bounds_q, limits, weak_least, least, mode, target,
        out_base, out_step, None,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "window-local exact EdgeQ refinement + compact-chain emission for frame_map_cached"
)]
fn probe_and_write_compact_chains_q_impl(
    edges: &mut Vec<EdgeQ>,
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    bounds_q: (i16, i16),
    limits: ChainLimits,
    weak_least: u8,
    least: u8,
    mut mode: CompactWriteMode<'_>,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    mut recorder: Option<&mut StrongRunRecorder<'_>>,
) -> Option<(usize, usize)> {
    let already_finalized = edges.last().is_some_and(|e| e.at() == len);
    let m = if already_finalized {
        edges.len() - 1
    } else {
        edges.len()
    };
    let active_least = match mode {
        CompactWriteMode::StrongOnly { .. } | CompactWriteMode::StrongOnlyNoMask => least,
        CompactWriteMode::All
        | CompactWriteMode::AllWithFineMask { .. }
        | CompactWriteMode::StrongPlusWeakMasked { .. }
        | CompactWriteMode::WeakMasked { .. } => weak_least,
    };
    let mask_window = match mode {
        CompactWriteMode::WeakMasked {
            active_lo,
            active_hi,
            seg_mask,
        } => {
            if active_lo >= active_hi || active_lo >= len {
                return None;
            }
            Some((active_lo, active_hi, seg_mask))
        }
        _ => None,
    };
    let min_edges = 2 * usize::from(active_least);
    if m + 1 < min_edges {
        return None;
    }
    let mut emit_state = CompactEmitState::default();

    if active_least < 2 || m >= 2048 {
        if already_finalized {
            edges.pop();
        }
        if probe_and_finish_q(
            edges,
            view,
            base,
            stride,
            len,
            bounds_q,
            limits,
            active_least,
        ) {
            regular_runs_q(edges, limits, |start, end, cut| {
                emit_compact_run_q(
                    edges,
                    start,
                    end,
                    cut,
                    limits,
                    least,
                    &mut mode,
                    &mut emit_state,
                    target,
                    out_base,
                    out_step,
                    &mut recorder,
                );
            });
            return emit_state.written_span();
        }
        return None;
    }

    if !already_finalized {
        let first_rising = !edges[1].rising();
        edges[0].set_rising(first_rising);
        let end = edges.last_mut().expect("stripe");
        let end_rising = !end.rising();
        let (lo, hi) = bounds_q;
        end.extreme = if end_rising { lo } else { hi };
        let mut end_edge = EdgeQ::new(len, end_rising, i16::MIN, i16::MIN);
        end_edge.mark_refined();
        edges.push(end_edge);
    }

    let w_len = 2 * usize::from(active_least) - 3;
    let longest = limits.longest;
    let mut ok_bits: u32 = 0;
    let (mut w_start, stop_at_hi, seg_mask) =
        if let Some((active_lo, active_hi, seg_mask)) = mask_window {
            // Any valid run `(start, end)` overlapping `[active_lo, active_hi)` must satisfy
            // `r_end > active_lo`. Since `r_end < edges[end + 1].at()` (or `end == m` with
            // `edges[m].at() == len > active_lo`), `end >= k_lo` where `k_lo` is the partition
            // point of `e.at() <= active_lo` in `edges[1..=m]`. Accounting for `last_cut <= 1`,
            // its last valid Boyer-Moore window satisfies `w_last >= end - w_len >= k_lo - w_len`.
            let k_lo = edges[1..=m].partition_point(|e| e.at() <= active_lo);
            (k_lo.saturating_sub(w_len).max(3), active_hi, seg_mask)
        } else {
            (3_usize, usize::MAX, None)
        };
    let w_limit = m + 1 - w_len;
    let mut w = w_start;
    let mut emitted_through = 0_usize;

    while w <= w_limit {
        if stop_at_hi != usize::MAX && w > w_start && w >= 5 {
            // Whenever `w > w_start`, any run found at `w` or later has `start >= w - 4`, and
            // `r_start >= edges[start - 1].at() + 1 >= edges[w - 5].at() + 1`.
            let min_r_start = edges[w - 5].at() + 1;
            if min_r_start >= stop_at_hi {
                break;
            }
            if let Some(sm) = seg_mask
                && w - 4 >= emit_state.prev_weak_end
            {
                let c = min_r_start >> 4;
                if c < 128 && ((sm[c >> 6] >> (c & 63)) & 1) == 0 {
                    let next_c = if c < 64 {
                        let w0 = sm[0] & (!0_u64 << c);
                        if w0 != 0 {
                            w0.trailing_zeros() as usize
                        } else if sm[1] != 0 {
                            64 + sm[1].trailing_zeros() as usize
                        } else {
                            128
                        }
                    } else {
                        let w1 = sm[1] & (!0_u64 << (c - 64));
                        if w1 != 0 {
                            64 + w1.trailing_zeros() as usize
                        } else {
                            128
                        }
                    };
                    if next_c >= 128 {
                        break;
                    }
                    let next_lo = next_c << 4;
                    if next_lo >= stop_at_hi {
                        break;
                    }
                    let k_next = edges[1..=m].partition_point(|e| e.at() <= next_lo);
                    let jump_w = k_next.saturating_sub(w_len);
                    if jump_w > w {
                        w = jump_w;
                        w_start = jump_w;
                        ok_bits = 0;
                        continue;
                    }
                }
            }
        }
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            let bit = k - w;
            if (ok_bits >> bit) & 1 != 0 {
                continue;
            }
            if probe_step_q(edges, view, base, stride, k, m, longest) {
                ok_bits |= 1_u32 << bit;
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            let adv = (k + 1) - w;
            w = k + 1;
            ok_bits = if adv < 32 { ok_bits >> adv } else { 0 };
            continue;
        }
        let Some(next_w) = process_found_window_compact_q(
            edges,
            view,
            base,
            stride,
            m,
            w,
            end_w,
            limits,
            least,
            &mut mode,
            &mut emit_state,
            target,
            out_base,
            out_step,
            &mut emitted_through,
            &mut recorder,
        ) else {
            break;
        };
        w = next_w;
        ok_bits = 0;
    }

    emit_state.written_span()
}

/// Exact single-line `u32` rescan producing `FastEdge`s and final `(lo, hi)` for the rare ~1–3%
/// of lines where `ambig` or `probe_q == NeedExact` triggers.
#[inline]
pub(super) fn rescan_line_exact_u32(
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    change: i32,
    dark: i32,
    out: &mut Vec<FastEdge>,
) -> (i32, i32) {
    out.clear();
    out.push(FastEdge::sentinel_start_pub());
    if len == 0 {
        return (0, 0);
    }
    let first_u = plane[base];
    let mut lo = first_u.cast_signed();
    let mut hi = lo;
    let mut prev = first_u;
    let mut idx = base + stride;
    for at in 1..len {
        let vu = plane[idx];
        let v = vu.cast_signed();
        let nl = lo.min(v);
        let nh = hi.max(v);
        if nh - nl >= change && nl <= dark {
            let rising = v == nh;
            if out.len() == 1 || out.last().expect("stripe").rising() != rising {
                out.last_mut()
                    .expect("stripe")
                    .set_extreme_pub(if rising { nl } else { nh }.cast_unsigned());
                out.push(FastEdge::new_pub(at, rising, vu, prev));
            }
            lo = v;
            hi = v;
        } else {
            lo = nl;
            hi = nh;
        }
        prev = vu;
        idx += stride;
    }
    (lo, hi)
}

/// Cold exact one-sided `u32` tie-breaker when `nh_q - nl_q == change_q`:
/// - `rising == true`: checks whether any prior pixel in `[at - steps_back .. at)` is `<= cur - change`.
/// - `rising == false`: checks whether any prior pixel in `[at - steps_back .. at)` is `>= cur + change`.
#[cold]
#[inline(never)]
fn resolve_d_eq_change_q(
    view: PlaneView<'_>,
    plane_cur: usize,
    stride: usize,
    steps_back: usize,
    rising: bool,
    change_u32: u32,
) -> bool {
    let cur_u = view.oracle.get(plane_cur);
    if rising {
        if (cur_u & 255) == 255 {
            return true;
        }
        let Some(thresh) = cur_u.checked_sub(change_u32) else {
            return false;
        };
        let mut idx = plane_cur;
        if let Some(pq) = view.plane_q {
            let target_q = to_q(thresh);
            for _ in 0..steps_back {
                idx -= stride;
                let q = pq[idx];
                if q <= target_q && (q < target_q || view.oracle.get(idx) <= thresh) {
                    return true;
                }
            }
        } else {
            for _ in 0..steps_back {
                idx -= stride;
                if view.oracle.get(idx) <= thresh {
                    return true;
                }
            }
        }
        false
    } else {
        if cur_u.trailing_zeros() >= 8 {
            return true;
        }
        let thresh = cur_u.saturating_add(change_u32);
        let mut idx = plane_cur;
        if let Some(pq) = view.plane_q {
            if (thresh >> 8) > 65534 {
                return false;
            }
            let target_q = to_q(thresh);
            for _ in 0..steps_back {
                idx -= stride;
                let q = pq[idx];
                if q >= target_q && (q > target_q || view.oracle.get(idx) >= thresh) {
                    return true;
                }
            }
        } else {
            for _ in 0..steps_back {
                idx -= stride;
                if view.oracle.get(idx) >= thresh {
                    return true;
                }
            }
        }
        false
    }
}

const OFF_STRIDE1: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const OFF_STRIDE2: [u8; 8] = [0, 2, 4, 6, 8, 10, 12, 14];
const OFF_STRIDE3: [u8; 8] = [0, 3, 6, 9, 12, 15, 18, 21];
const OFF_KEEP2_EVEN: [u8; 8] = [0, 1, 3, 4, 6, 7, 9, 10];
const OFF_KEEP2_ODD: [u8; 8] = [0, 2, 3, 5, 6, 8, 9, 11];

/// Maps diagonal index `d` to the count of `d' < d` with `d' % 3 != 2` (bijection for kept diagonals).
#[inline]
const fn diag_to_k2(d: usize) -> usize {
    d - d / 3
}

/// Inverse of [`diag_to_k2`] for compact index `dc` -> diagonal `d` with `d % 3 != 2`.
#[inline]
const fn k2_to_diag(dc: usize) -> usize {
    (dc >> 1) * 3 + (dc & 1)
}

struct Step8Ctx<'a> {
    view: PlaneView<'a>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &'a [i16],
    strip_base: usize,
    strip_stride: usize,
    limits: FastLaneLimitsQ,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
    lane_offsets: [u8; 8],
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-lane SSE2 pmovmskb bitpack")]
fn pack_16_bools(flags: [bool; 16]) -> u32 {
    let mut bits = 0_u16;
    for (i, &f) in flags.iter().enumerate() {
        bits |= u16::from(f) << i;
    }
    u32::from(bits)
}

#[inline(always)]
fn pack_i16_mask8(v: &[i16; 8]) -> u32 {
    const BITS: [i16; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
    let mut masked = [0_i16; 8];
    for k in 0..8 {
        masked[k] = v[k] & BITS[k];
    }
    let m4 = [
        masked[0] | masked[4],
        masked[1] | masked[5],
        masked[2] | masked[6],
        masked[3] | masked[7],
    ];
    let m2 = [m4[0] | m4[2], m4[1] | m4[3]];
    u32::from((m2[0] | m2[1]).cast_unsigned())
}

struct Tier2Step8 {
    init_lo: [i16; 8],
    init_hi: [i16; 8],
    cross_tr: [i16; 8],
    cross_ext: [i16; 8],
    after_min: [i16; 8],
    after_max: [i16; 8],
    seen_mask: u32,
    single_mask: u32,
}

/// Scalar multi-crossing / `d == change_q` tie tail handler for a single lane in `0..8`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined scalar multi-crossing tail handler starting at t_start"
)]
fn handle_crossing_scalar_one_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    vals: [i16; 8],
    plane_lane_base: usize,
    at0: usize,
    t_start: usize,
    mut lower: i16,
    mut upper: i16,
    watch: &mut u8,
    lane: &mut HotLaneQ,
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) -> (i16, i16) {
    let limits = ctx.limits;
    let change_q = limits.change_q;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let change_u32 = limits.raw.change.cast_unsigned();
    let mut t = t_start;
    while t < 8 {
        if lower == i16::MAX {
            while t < 8 {
                let v = vals[t];
                upper = upper.max(v);
                let d = upper.wrapping_sub(v).cast_unsigned();
                if d >= change_q && v <= dark_q {
                    if d == change_q {
                        if PAIR && lane.peer_idx != u32::MAX {
                            lane.finish_synced_ambig_step8(
                                vals,
                                t,
                                at0,
                                &mut lower,
                                &mut upper,
                                watch,
                                peer_pool,
                                ctx.view,
                                plane_lane_base,
                                ctx.plane_stride,
                                limits,
                            );
                            return (lower, upper);
                        }
                        if !resolve_d_eq_change_q(
                            ctx.view,
                            plane_lane_base + t * ctx.plane_stride,
                            ctx.plane_stride,
                            at0 + t - lane.edges.last().expect("stripe").at(),
                            false,
                            change_u32,
                        ) {
                            t += 1;
                            continue;
                        }
                    }
                    let prev = if t == 0 {
                        if at0 > 0 {
                            ctx.view.get_q(plane_lane_base - ctx.plane_stride)
                        } else {
                            v
                        }
                    } else {
                        vals[t - 1]
                    };
                    if PAIR && v > peer_q {
                        lane.diverge_and_finish_step8(
                            vals,
                            t,
                            at0,
                            prev,
                            false,
                            upper,
                            i16::MAX,
                            upper,
                            &mut lower,
                            &mut upper,
                            watch,
                            peer_pool,
                            peer_used,
                            ctx.view,
                            plane_lane_base,
                            ctx.plane_stride,
                            limits,
                        );
                        return (lower, upper);
                    }
                    let peak = upper;
                    HotLaneQ::push_edge_3state(
                        &mut lane.edges,
                        at0 + t,
                        v,
                        prev,
                        false,
                        peak,
                        &mut lower,
                        &mut upper,
                    );
                    if PAIR && lane.peer_idx != u32::MAX {
                        let peer = &mut peer_pool[lane.peer_idx as usize];
                        peer.edges.last_mut().expect("stripe").extreme = peak;
                        peer.edges.push(EdgeQ::new(at0 + t, false, v, prev));
                    }
                    t += 1;
                    break;
                }
                t += 1;
            }
        } else if upper == i16::MIN {
            while t < 8 {
                let v = vals[t];
                lower = lower.min(v);
                let d = v.wrapping_sub(lower).cast_unsigned();
                if d >= change_q && lower <= dark_q {
                    if d == change_q {
                        if PAIR && lane.peer_idx != u32::MAX {
                            lane.finish_synced_ambig_step8(
                                vals,
                                t,
                                at0,
                                &mut lower,
                                &mut upper,
                                watch,
                                peer_pool,
                                ctx.view,
                                plane_lane_base,
                                ctx.plane_stride,
                                limits,
                            );
                            return (lower, upper);
                        }
                        if !resolve_d_eq_change_q(
                            ctx.view,
                            plane_lane_base + t * ctx.plane_stride,
                            ctx.plane_stride,
                            at0 + t - lane.edges.last().expect("stripe").at(),
                            true,
                            change_u32,
                        ) {
                            t += 1;
                            continue;
                        }
                    }
                    let prev = if t == 0 {
                        if at0 > 0 {
                            ctx.view.get_q(plane_lane_base - ctx.plane_stride)
                        } else {
                            v
                        }
                    } else {
                        vals[t - 1]
                    };
                    if PAIR && lower > peer_q {
                        lane.diverge_and_finish_step8(
                            vals,
                            t,
                            at0,
                            prev,
                            true,
                            lower,
                            lower,
                            i16::MIN,
                            &mut lower,
                            &mut upper,
                            watch,
                            peer_pool,
                            peer_used,
                            ctx.view,
                            plane_lane_base,
                            ctx.plane_stride,
                            limits,
                        );
                        return (lower, upper);
                    }
                    let trough = lower;
                    HotLaneQ::push_edge_3state(
                        &mut lane.edges,
                        at0 + t,
                        v,
                        prev,
                        true,
                        trough,
                        &mut lower,
                        &mut upper,
                    );
                    if PAIR && lane.peer_idx != u32::MAX {
                        let peer = &mut peer_pool[lane.peer_idx as usize];
                        peer.edges.last_mut().expect("stripe").extreme = trough;
                        peer.edges.push(EdgeQ::new(at0 + t, true, v, prev));
                    }
                    t += 1;
                    break;
                }
                t += 1;
            }
        } else {
            while t < 8 {
                let v = vals[t];
                let nl = lower.min(v);
                let nh = upper.max(v);
                let d = nh.wrapping_sub(nl).cast_unsigned();
                if d >= change_q && nl <= dark_q {
                    let rising = v == nh;
                    let ok = d > change_q
                        || resolve_d_eq_change_q(
                            ctx.view,
                            plane_lane_base + t * ctx.plane_stride,
                            ctx.plane_stride,
                            at0 + t - lane.edges.last().expect("stripe").at(),
                            rising,
                            change_u32,
                        );
                    if ok {
                        let prev = if t == 0 {
                            if at0 > 0 {
                                ctx.view.get_q(plane_lane_base - ctx.plane_stride)
                            } else {
                                v
                            }
                        } else {
                            vals[t - 1]
                        };
                        let extreme = if rising { nl } else { nh };
                        if PAIR && nl > peer_q {
                            lane.diverge_and_finish_step8(
                                vals,
                                t,
                                at0,
                                prev,
                                rising,
                                extreme,
                                nl,
                                nh,
                                &mut lower,
                                &mut upper,
                                watch,
                                peer_pool,
                                peer_used,
                                ctx.view,
                                plane_lane_base,
                                ctx.plane_stride,
                                limits,
                            );
                            return (lower, upper);
                        }
                        HotLaneQ::push_edge_3state(
                            &mut lane.edges,
                            at0 + t,
                            v,
                            prev,
                            rising,
                            extreme,
                            &mut lower,
                            &mut upper,
                        );
                        t += 1;
                        break;
                    }
                }
                lower = nl;
                upper = nh;
                t += 1;
            }
        }
    }
    (lower, upper)
}

/// Outlined `-O3` crossing handler for `scan_row_slice_step8_masked_q`: uses Tier-2 direct
/// single-crossing extraction (`cross_tr`/`cross_ext`/`after_min`/`after_max`/`single_mask`)
/// for a zero-loop, branchless >90% fast path, delegating multi-crossing lanes and `d == change_q`
/// ties to `#[cold] handle_crossing_scalar_one_q`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined zero-loop single-crossing handler with cold scalar multi-crossing fallback"
)]
fn handle_crossings_step8_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    rows: &[&[i16; 8]; 8],
    off: usize,
    t2: &Tier2Step8,
    mut mask: u32,
    lo8: &mut [i16; 8],
    hi8: &mut [i16; 8],
    watch8: &mut [u8; 8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let limits = ctx.limits;
    let change_q = limits.change_q;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let single_mask = t2.single_mask;
    let lane_offsets = ctx.lane_offsets;
    while mask != 0 {
        let k = (mask.trailing_zeros() as usize) & 7;
        mask &= mask - 1;
        let idx = off + usize::from(lane_offsets[k]);
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let mut lower = t2.init_lo[k];
        let mut upper = t2.init_hi[k];
        let plane_lane_base = ctx.plane_base + idx;
        let at0 = match ctx.at0_mode {
            0 => ctx.at0_base,
            1 => (ctx.at0_base + idx).min(ctx.y_val),
            _ => ctx.y_val.min(ctx.at0_base - idx),
        };
        if PAIR && !lane.is_synced() {
            let vals = [
                rows[0][k], rows[1][k], rows[2][k], rows[3][k], rows[4][k], rows[5][k], rows[6][k],
                rows[7][k],
            ];
            if !lane.is_dormant_peer() {
                let smin = vals[0]
                    .min(vals[1])
                    .min(vals[2].min(vals[3]))
                    .min(vals[4].min(vals[5]).min(vals[6].min(vals[7])));
                let smax = vals[0]
                    .max(vals[1])
                    .max(vals[2].max(vals[3]))
                    .max(vals[4].max(vals[5]).max(vals[6].max(vals[7])));
                let wnl = lower.min(smin);
                let wnh = upper.max(smax);
                if wnh.wrapping_sub(wnl).cast_unsigned() < change_q || wnl > dark_q {
                    let peer = &mut peer_pool[lane.peer_idx as usize];
                    let pnl = peer.peer_lo.min(smin);
                    let pnh = peer.peer_hi.max(smax);
                    if pnh.wrapping_sub(pnl).cast_unsigned() < change_q || pnl > peer_q {
                        let new_wlo = if lower == i16::MAX { i16::MAX } else { wnl };
                        let new_whi = if upper == i16::MIN { i16::MIN } else { wnh };
                        let new_plo = if peer.peer_lo == i16::MAX {
                            i16::MAX
                        } else {
                            pnl
                        };
                        let new_phi = if peer.peer_hi == i16::MIN {
                            i16::MIN
                        } else {
                            pnh
                        };
                        lane.store_diverged_peer(
                            new_wlo,
                            new_whi,
                            new_plo,
                            new_phi,
                            &mut lower,
                            &mut upper,
                            &mut watch8[k],
                            peer,
                            limits,
                        );
                        lo8[k] = lower;
                        hi8[k] = upper;
                        continue;
                    }
                }
            }
            lane.take_diverged_tail_step8(
                vals,
                0,
                at0,
                &mut lower,
                &mut upper,
                &mut watch8[k],
                peer_pool,
                ctx.view,
                plane_lane_base,
                ctx.plane_stride,
                limits,
            );
            lo8[k] = lower;
            hi8[k] = upper;
            continue;
        }
        // Commit Tier-2's exact first crossing inline for BOTH single- and multi-crossing lanes!
        let mut t_start = 0_usize;
        if ((t2.seen_mask >> k) & 1) != 0 {
            let tr = t2.cross_tr[k];
            let t_cross = usize::from(tr.cast_unsigned() & 7);
            let rising = tr < 0;
            let ext = t2.cross_ext[k];
            let v = rows[t_cross][k];
            let d = if rising {
                v.wrapping_sub(ext).cast_unsigned()
            } else {
                ext.wrapping_sub(v).cast_unsigned()
            };
            let dark_end = if rising { ext } else { v };
            if d > change_q && (!PAIR || dark_end <= peer_q) {
                let prev = if t_cross == 0 {
                    if at0 > 0 {
                        ctx.view.get_q(plane_lane_base - ctx.plane_stride)
                    } else {
                        v
                    }
                } else {
                    rows[t_cross - 1][k]
                };
                lane.edges.last_mut().expect("stripe").extreme = ext;
                lane.edges.push(EdgeQ::new(at0 + t_cross, rising, v, prev));
                if PAIR && lane.peer_idx != u32::MAX {
                    let peer = &mut peer_pool[lane.peer_idx as usize];
                    peer.edges.last_mut().expect("stripe").extreme = ext;
                    peer.edges.push(EdgeQ::new(at0 + t_cross, rising, v, prev));
                }
                if ((single_mask >> k) & 1) != 0 {
                    lo8[k] = if rising { i16::MAX } else { t2.after_min[k] };
                    hi8[k] = if rising { t2.after_max[k] } else { i16::MIN };
                    continue;
                }
                lower = if rising { i16::MAX } else { v };
                upper = if rising { v } else { i16::MIN };
                t_start = t_cross + 1;
            }
        }
        let vals = [
            rows[0][k], rows[1][k], rows[2][k], rows[3][k], rows[4][k], rows[5][k], rows[6][k],
            rows[7][k],
        ];
        let (nl, nh) = handle_crossing_scalar_one_q::<PAIR>(
            ctx,
            vals,
            plane_lane_base,
            at0,
            t_start,
            lower,
            upper,
            &mut watch8[k],
            lane,
            peer_pool,
            peer_used,
        );
        lo8[k] = nl;
        hi8[k] = nh;
    }
}

/// Fast 1–2-lane (and wake-only) scalar crossing handler for `scan_row_slice_step8_core_q`.
/// Bypasses the 8-lane 12-array Tier-2 SIMD extractor when only 1 or 2 lanes trigger in an
/// 8-pixel chunk (50–70% of natural-video edge chunks), touching zero quiet lanes and avoiding
/// all Tier-2 stack spills.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined 1-2-lane scalar crossing handler bypasses 8-lane Tier-2 SIMD extractor"
)]
fn handle_crossings_1or2_step8_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    rows: &[&[i16; 8]; 8],
    off: usize,
    mut mask: u32,
    init_lo: &[i16; 8],
    init_hi: &[i16; 8],
    lo8: &mut [i16; 8],
    hi8: &mut [i16; 8],
    watch8: &mut [u8; 8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let limits = ctx.limits;
    let change_q = limits.change_q;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let lane_offsets = ctx.lane_offsets;
    while mask != 0 {
        let k = (mask.trailing_zeros() as usize) & 7;
        mask &= mask - 1;
        let idx = off + usize::from(lane_offsets[k]);
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let mut lower = init_lo[k];
        let mut upper = init_hi[k];
        let vals = [
            rows[0][k], rows[1][k], rows[2][k], rows[3][k], rows[4][k], rows[5][k], rows[6][k],
            rows[7][k],
        ];
        let plane_lane_base = ctx.plane_base + idx;
        let at0 = match ctx.at0_mode {
            0 => ctx.at0_base,
            1 => (ctx.at0_base + idx).min(ctx.y_val),
            _ => ctx.y_val.min(ctx.at0_base - idx),
        };
        if PAIR && !lane.is_synced() {
            if !lane.is_dormant_peer() {
                let smin = vals[0]
                    .min(vals[1])
                    .min(vals[2].min(vals[3]))
                    .min(vals[4].min(vals[5]).min(vals[6].min(vals[7])));
                let smax = vals[0]
                    .max(vals[1])
                    .max(vals[2].max(vals[3]))
                    .max(vals[4].max(vals[5]).max(vals[6].max(vals[7])));
                let wnl = lower.min(smin);
                let wnh = upper.max(smax);
                if wnh.wrapping_sub(wnl).cast_unsigned() < change_q || wnl > dark_q {
                    let peer = &mut peer_pool[lane.peer_idx as usize];
                    let pnl = peer.peer_lo.min(smin);
                    let pnh = peer.peer_hi.max(smax);
                    if pnh.wrapping_sub(pnl).cast_unsigned() < change_q || pnl > peer_q {
                        let new_wlo = if lower == i16::MAX { i16::MAX } else { wnl };
                        let new_whi = if upper == i16::MIN { i16::MIN } else { wnh };
                        let new_plo = if peer.peer_lo == i16::MAX {
                            i16::MAX
                        } else {
                            pnl
                        };
                        let new_phi = if peer.peer_hi == i16::MIN {
                            i16::MIN
                        } else {
                            pnh
                        };
                        lane.store_diverged_peer(
                            new_wlo,
                            new_whi,
                            new_plo,
                            new_phi,
                            &mut lower,
                            &mut upper,
                            &mut watch8[k],
                            peer,
                            limits,
                        );
                        lo8[k] = lower;
                        hi8[k] = upper;
                        continue;
                    }
                }
            }
            lane.take_diverged_tail_step8(
                vals,
                0,
                at0,
                &mut lower,
                &mut upper,
                &mut watch8[k],
                peer_pool,
                ctx.view,
                plane_lane_base,
                ctx.plane_stride,
                limits,
            );
            lo8[k] = lower;
            hi8[k] = upper;
            continue;
        }
        let (nl, nh) = handle_crossing_scalar_one_q::<PAIR>(
            ctx,
            vals,
            plane_lane_base,
            at0,
            0,
            lower,
            upper,
            &mut watch8[k],
            lane,
            peer_pool,
            peer_used,
        );
        lo8[k] = nl;
        hi8[k] = nh;
    }
}

/// Outlined 8-lane Tier-2 directional SSE2 crossing extractor, shared across all sampling modes
/// (eliminating the 20-copy L1I blowup in Tier-1) and invoked only when `>= 3` lanes trigger
/// simultaneously in the same 8-pixel chunk.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::needless_bitwise_bool,
    reason = "outlined 8-lane SSE2 Tier-2 extractor shared across all sampling modes"
)]
fn tier2_crossings_step8_q<const PAIR: bool, const NO_DARK: bool>(
    ctx: &Step8Ctx<'_>,
    rows: &[&[i16; 8]; 8],
    off: usize,
    init_lo: &[i16; 8],
    init_hi: &[i16; 8],
    raw_mask: u32,
    wake_mask: u32,
    lo8: &mut [i16; 8],
    hi8: &mut [i16; 8],
    watch8: &mut [u8; 8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let c_m1 = ctx.limits.change_m1_i16;
    let dark_q = ctx.limits.dark_q;
    let mut pmin = *init_lo;
    let mut pmax = *init_hi;
    let mut seen = [0_i16; 8];
    let mut after_fall = [0_i16; 8];
    let mut after_rise = [0_i16; 8];
    let mut cross_tr = [0_i16; 8];
    let mut cross_ext = [0_i16; 8];
    let mut after_min = [i16::MAX; 8];
    let mut after_max = [i16::MIN; 8];
    let mut not_s1 = [0_i16; 8];
    let mut not_s2 = [0_i16; 8];
    for k in 0..8 {
        not_s1[k] = if init_lo[k] == i16::MAX { 0 } else { -1 };
        not_s2[k] = if init_hi[k] == i16::MIN { 0 } else { -1 };
    }
    for (t, r) in rows.iter().enumerate() {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "t in 0..8"
        )]
        let t_i16 = t as i16;
        for k in 0..8 {
            let v = r[k];
            let f_hit = if NO_DARK {
                pmax[k].saturating_sub(c_m1) > v
            } else {
                (pmax[k].saturating_sub(c_m1) > v) & (v <= dark_q)
            };
            let r_hit = if NO_DARK {
                v > pmin[k].saturating_add(c_m1)
            } else {
                (v > pmin[k].saturating_add(c_m1)) & (pmin[k] <= dark_q)
            };
            let f_m = if f_hit { -1_i16 } else { 0_i16 };
            let r_m = if r_hit { -1_i16 } else { 0_i16 };
            let f_eff = f_m & not_s2[k];
            let r_eff = r_m & not_s1[k];
            let hit = f_eff | r_eff;
            let prev_seen = seen[k];
            let first = hit & !prev_seen;
            let cur_seen = prev_seen | hit;
            seen[k] = cur_seen;
            after_fall[k] |= f_m & prev_seen;
            after_rise[k] |= r_m & prev_seen;
            let tr_val = t_i16 | (r_eff & i16::MIN);
            let ext_val = (pmin[k] & r_eff) | (pmax[k] & !r_eff);
            cross_tr[k] |= tr_val & first;
            cross_ext[k] |= ext_val & first;
            let v_min = (v & cur_seen) | (i16::MAX & !cur_seen);
            let v_max = (v & cur_seen) | (i16::MIN & !cur_seen);
            after_min[k] = after_min[k].min(v_min);
            after_max[k] = after_max[k].max(v_max);
            pmax[k] = pmax[k].max(v);
            pmin[k] = pmin[k].min(v);
        }
    }
    let seen_mask = pack_i16_mask8(&seen) & raw_mask;
    let exact_mask = seen_mask | wake_mask;
    if exact_mask != 0 {
        let mut single_v = [0_i16; 8];
        for k in 0..8 {
            let is_rising_m = cross_tr[k] >> 15;
            let maybe_second = (after_fall[k] & is_rising_m) | (after_rise[k] & !is_rising_m);
            single_v[k] = seen[k] & !maybe_second;
        }
        let t2 = Tier2Step8 {
            init_lo: *init_lo,
            init_hi: *init_hi,
            cross_tr,
            cross_ext,
            after_min,
            after_max,
            seen_mask,
            single_mask: pack_i16_mask8(&single_v) & seen_mask,
        };
        handle_crossings_step8_q::<PAIR>(
            ctx, rows, off, &t2, exact_mask, lo8, hi8, watch8, lanes, peer_pool, peer_used,
        );
    }
}

/// Compact contiguous 8-lane 3-state SSE2 `PMINSW/PMAXSW` 8-row strip kernel collapsed to 3
/// `SAMPLE_KIND` monomorphizations (`0` = full, `1` = fixed even/odd col mask, `2` = 3-phase
/// diagonal keep/complement mask) with outlined 1–2-lane scalar fast path and outlined 8-lane
/// Tier-2 extractor so Tier-1 fits comfortably in E-core L1I without register spilling.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "compact contiguous SSE2 8-lane strip Tier-1 kernel with outlined crossing handlers"
)]
fn scan_row_slice_step8_core_q<const PAIR: bool, const SAMPLE_KIND: u8>(
    view: PlaneView<'_>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &[i16],
    base: usize,
    strip_stride: usize,
    len: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    limits: FastLaneLimitsQ,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
    phase0: usize,
    masks_v: &[[i16; 8]; 3],
    masks_u32: [u32; 3],
    tail_sample: u8,
) {
    let no_dark_cap = PAIR && limits.dark_q == i16::MAX;
    let c_m1 = limits.change_m1_i16;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let chunks = len / 8;
    let n8 = chunks * 8;
    let r0s = &strip_q[base..base + n8];
    let r1s = &strip_q[base + strip_stride..base + strip_stride + n8];
    let r2s = &strip_q[base + 2 * strip_stride..base + 2 * strip_stride + n8];
    let r3s = &strip_q[base + 3 * strip_stride..base + 3 * strip_stride + n8];
    let r4s = &strip_q[base + 4 * strip_stride..base + 4 * strip_stride + n8];
    let r5s = &strip_q[base + 5 * strip_stride..base + 5 * strip_stride + n8];
    let r6s = &strip_q[base + 6 * strip_stride..base + 6 * strip_stride + n8];
    let r7s = &strip_q[base + 7 * strip_stride..base + 7 * strip_stride + n8];
    let los = &mut lo[..n8];
    let his = &mut hi[..n8];
    let watchs = &mut watch[..n8];
    let laness = &mut lanes[..n8];
    let ctx = Step8Ctx {
        view,
        plane_base,
        plane_stride,
        strip_q,
        strip_base: base,
        strip_stride,
        limits,
        at0_base,
        at0_mode,
        y_val,
        lane_offsets: OFF_STRIDE1,
    };
    let fixed_mask_v = masks_v[0];
    let fixed_mask_u32 = masks_u32[0];
    macro_rules! run_chunks {
        ($no_dark:expr) => {{
            let mut phase = phase0;
            for chunk in 0..chunks {
                let off = chunk * 8;
                let init_lo: [i16; 8] = los[off..off + 8].try_into().unwrap();
                let init_hi: [i16; 8] = his[off..off + 8].try_into().unwrap();
                let r0: &[i16; 8] = r0s[off..off + 8].try_into().unwrap();
                let r1: &[i16; 8] = r1s[off..off + 8].try_into().unwrap();
                let r2: &[i16; 8] = r2s[off..off + 8].try_into().unwrap();
                let r3: &[i16; 8] = r3s[off..off + 8].try_into().unwrap();
                let r4: &[i16; 8] = r4s[off..off + 8].try_into().unwrap();
                let r5: &[i16; 8] = r5s[off..off + 8].try_into().unwrap();
                let r6: &[i16; 8] = r6s[off..off + 8].try_into().unwrap();
                let r7: &[i16; 8] = r7s[off..off + 8].try_into().unwrap();
                let smask_v: [i16; 8] = if SAMPLE_KIND == 1 {
                    fixed_mask_v
                } else if SAMPLE_KIND == 2 {
                    masks_v[phase]
                } else {
                    [-1; 8]
                };
                let mut lows = [0_i16; 8];
                let mut out_lo = [0_i16; 8];
                let mut out_hi = [0_i16; 8];
                let mut raw_v = [0_i16; 8];
                for k in 0..8 {
                    let l01 = r0[k].min(r1[k]);
                    let h01 = r0[k].max(r1[k]);
                    let l23 = r2[k].min(r3[k]);
                    let h23 = r2[k].max(r3[k]);
                    let l45 = r4[k].min(r5[k]);
                    let h45 = r4[k].max(r5[k]);
                    let l67 = r6[k].min(r7[k]);
                    let h67 = r6[k].max(r7[k]);
                    let l03 = l01.min(l23);
                    let h03 = h01.max(h23);
                    let l47 = l45.min(l67);
                    let h47 = h45.max(h67);
                    let smin = l03.min(l47);
                    let smax = h03.max(h47);
                    let nl = init_lo[k].min(smin);
                    let nh = init_hi[k].max(smax);
                    lows[k] = nl;
                    let is_s1 = init_lo[k] == i16::MAX;
                    let is_s2 = init_hi[k] == i16::MIN;
                    out_lo[k] = if is_s1 { i16::MAX } else { nl };
                    out_hi[k] = if is_s2 { i16::MIN } else { nh };
                    let eff_hi = if is_s1 { init_hi[k].max(h03) } else { nh };
                    let eff_lo = if is_s2 { init_lo[k].min(l03) } else { nl };
                    let c = if $no_dark {
                        (eff_hi.saturating_sub(c_m1) > eff_lo) | (h47.saturating_sub(c_m1) > l47)
                    } else {
                        ((eff_hi.saturating_sub(c_m1) > eff_lo) & (eff_lo <= dark_q))
                            | ((h47.saturating_sub(c_m1) > l47) & (l47 <= dark_q))
                    };
                    let cm = if c { -1_i16 } else { 0_i16 };
                    raw_v[k] = if SAMPLE_KIND == 0 {
                        cm
                    } else {
                        cm & smask_v[k]
                    };
                }
                let mut wake_mask = 0_u32;
                if PAIR {
                    let wb: [u8; 8] = watchs[off..off + 8].try_into().unwrap();
                    if u64::from_le_bytes(wb) != 0 {
                        let sm = if SAMPLE_KIND == 1 {
                            fixed_mask_u32
                        } else if SAMPLE_KIND == 2 {
                            masks_u32[phase]
                        } else {
                            0xFF
                        };
                        let mut flags = [false; 16];
                        for k in 0..8 {
                            flags[k] = (wb[k] & 2) != 0;
                            flags[8 + k] = (wb[k] & 1) != 0;
                        }
                        let packed = pack_16_bools(flags);
                        let w2 = (packed & 0xFF) & sm;
                        let w1 = (packed >> 8) & sm;
                        wake_mask = w2;
                        if w1 != 0 {
                            let mut le_v = [0_i16; 8];
                            for k in 0..8 {
                                le_v[k] = if lows[k] <= peer_q { -1_i16 } else { 0_i16 };
                            }
                            wake_mask |= w1 & pack_i16_mask8(&le_v);
                        }
                    }
                }
                let lo8: &mut [i16; 8] = (&mut los[off..off + 8]).try_into().unwrap();
                let hi8: &mut [i16; 8] = (&mut his[off..off + 8]).try_into().unwrap();
                *lo8 = out_lo;
                *hi8 = out_hi;
                if raw_v != [0_i16; 8] || (PAIR && wake_mask != 0) {
                    let raw_mask = pack_i16_mask8(&raw_v);
                    let active_mask = raw_mask | wake_mask;
                    let ilo = init_lo;
                    let ihi = init_hi;
                    let rows8 = [r0, r1, r2, r3, r4, r5, r6, r7];
                    let r1 = raw_mask & raw_mask.wrapping_sub(1);
                    if raw_mask == 0 || (r1 & r1.wrapping_sub(1)) == 0 {
                        handle_crossings_1or2_step8_q::<PAIR>(
                            &ctx,
                            &rows8,
                            off,
                            active_mask,
                            &ilo,
                            &ihi,
                            lo8,
                            hi8,
                            (&mut watchs[off..off + 8]).try_into().unwrap(),
                            laness,
                            peer_pool,
                            peer_used,
                        );
                    } else {
                        tier2_crossings_step8_q::<PAIR, $no_dark>(
                            &ctx,
                            &rows8,
                            off,
                            &ilo,
                            &ihi,
                            raw_mask,
                            wake_mask,
                            lo8,
                            hi8,
                            (&mut watchs[off..off + 8]).try_into().unwrap(),
                            laness,
                            peer_pool,
                            peer_used,
                        );
                    }
                }
                if SAMPLE_KIND == 2 {
                    phase = if phase == 0 { 2 } else { phase - 1 };
                }
            }
        }};
    }
    if no_dark_cap {
        run_chunks!(true);
    } else {
        run_chunks!(false);
    }
    let tail_start = n8;
    if tail_start < len {
        scan_row_slice_step8_tail_q::<PAIR>(
            &ctx,
            tail_start,
            len,
            lo,
            hi,
            watch,
            lanes,
            peer_pool,
            peer_used,
            tail_sample,
            phase0,
        );
    }
}

/// Compacted stride-2 column 8-lane 3-state SSE2 `PMINSW/PMAXSW` 8-row strip kernel
/// (`MODE == 1` even columns `x = 2k`, `MODE == 2` odd columns `x = 2k + 1`).
/// Gathers 8 live columns per row from a contiguous 15-pixel L1D-hot slice
/// (`[s[0], s[2], ..., s[14]]`) and runs with 100% live SIMD lanes and zero masking.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "compacted stride-2 8-lane SSE2 column Tier-1 kernel with zero dead lanes"
)]
fn scan_col_step8_stride2_q<const PAIR: bool>(
    view: PlaneView<'_>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &[i16],
    base: usize,
    strip_stride: usize,
    first_dx: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    limits: FastLaneLimitsQ,
    y_val: usize,
) {
    let no_dark_cap = PAIR && limits.dark_q == i16::MAX;
    let c_m1 = limits.change_m1_i16;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let chunks = n_live / 8;
    let n8 = chunks * 8;
    let ctx = Step8Ctx {
        view,
        plane_base,
        plane_stride,
        strip_q,
        strip_base: base,
        strip_stride,
        limits,
        at0_base: y_val,
        at0_mode: 0,
        y_val,
        lane_offsets: OFF_STRIDE2,
    };
    if chunks > 0 {
        let span = chunks * 16 - 1;
        let b0 = base + first_dx;
        let r0s = &strip_q[b0..b0 + span];
        let r1s = &strip_q[b0 + strip_stride..b0 + strip_stride + span];
        let r2s = &strip_q[b0 + 2 * strip_stride..b0 + 2 * strip_stride + span];
        let r3s = &strip_q[b0 + 3 * strip_stride..b0 + 3 * strip_stride + span];
        let r4s = &strip_q[b0 + 4 * strip_stride..b0 + 4 * strip_stride + span];
        let r5s = &strip_q[b0 + 5 * strip_stride..b0 + 5 * strip_stride + span];
        let r6s = &strip_q[b0 + 6 * strip_stride..b0 + 6 * strip_stride + span];
        let r7s = &strip_q[b0 + 7 * strip_stride..b0 + 7 * strip_stride + span];
        let los = &mut lo[..n8];
        let his = &mut hi[..n8];
        let watchs = &mut watch[..n8];
        let gather2 = |row: &[i16], d_off: usize| -> [i16; 8] {
            let s: &[i16; 15] = row[d_off..d_off + 15].try_into().unwrap();
            [s[0], s[2], s[4], s[6], s[8], s[10], s[12], s[14]]
        };
        macro_rules! run_chunks {
            ($no_dark:expr) => {{
                for chunk in 0..chunks {
                    let off = chunk * 8;
                    let d_off = chunk * 16;
                    let init_lo: [i16; 8] = los[off..off + 8].try_into().unwrap();
                    let init_hi: [i16; 8] = his[off..off + 8].try_into().unwrap();
                    let r0 = gather2(r0s, d_off);
                    let r1 = gather2(r1s, d_off);
                    let r2 = gather2(r2s, d_off);
                    let r3 = gather2(r3s, d_off);
                    let r4 = gather2(r4s, d_off);
                    let r5 = gather2(r5s, d_off);
                    let r6 = gather2(r6s, d_off);
                    let r7 = gather2(r7s, d_off);
                    let mut lows = [0_i16; 8];
                    let mut out_lo = [0_i16; 8];
                    let mut out_hi = [0_i16; 8];
                    let mut raw_v = [0_i16; 8];
                    for k in 0..8 {
                        let l01 = r0[k].min(r1[k]);
                        let h01 = r0[k].max(r1[k]);
                        let l23 = r2[k].min(r3[k]);
                        let h23 = r2[k].max(r3[k]);
                        let l45 = r4[k].min(r5[k]);
                        let h45 = r4[k].max(r5[k]);
                        let l67 = r6[k].min(r7[k]);
                        let h67 = r6[k].max(r7[k]);
                        let l03 = l01.min(l23);
                        let h03 = h01.max(h23);
                        let l47 = l45.min(l67);
                        let h47 = h45.max(h67);
                        let smin = l03.min(l47);
                        let smax = h03.max(h47);
                        let nl = init_lo[k].min(smin);
                        let nh = init_hi[k].max(smax);
                        lows[k] = nl;
                        let is_s1 = init_lo[k] == i16::MAX;
                        let is_s2 = init_hi[k] == i16::MIN;
                        out_lo[k] = if is_s1 { i16::MAX } else { nl };
                        out_hi[k] = if is_s2 { i16::MIN } else { nh };
                        let eff_hi = if is_s1 { init_hi[k].max(h03) } else { nh };
                        let eff_lo = if is_s2 { init_lo[k].min(l03) } else { nl };
                        let c = if $no_dark {
                            (eff_hi.saturating_sub(c_m1) > eff_lo)
                                | (h47.saturating_sub(c_m1) > l47)
                        } else {
                            ((eff_hi.saturating_sub(c_m1) > eff_lo) & (eff_lo <= dark_q))
                                | ((h47.saturating_sub(c_m1) > l47) & (l47 <= dark_q))
                        };
                        raw_v[k] = if c { -1_i16 } else { 0_i16 };
                    }
                    let mut wake_mask = 0_u32;
                    if PAIR {
                        let wb: [u8; 8] = watchs[off..off + 8].try_into().unwrap();
                        if u64::from_le_bytes(wb) != 0 {
                            let mut flags = [false; 16];
                            for k in 0..8 {
                                flags[k] = (wb[k] & 2) != 0;
                                flags[8 + k] = (wb[k] & 1) != 0;
                            }
                            let packed = pack_16_bools(flags);
                            let w2 = packed & 0xFF;
                            let w1 = packed >> 8;
                            wake_mask = w2;
                            if w1 != 0 {
                                let mut le_v = [0_i16; 8];
                                for k in 0..8 {
                                    le_v[k] = if lows[k] <= peer_q { -1_i16 } else { 0_i16 };
                                }
                                wake_mask |= w1 & pack_i16_mask8(&le_v);
                            }
                        }
                    }
                    let lo8: &mut [i16; 8] = (&mut los[off..off + 8]).try_into().unwrap();
                    let hi8: &mut [i16; 8] = (&mut his[off..off + 8]).try_into().unwrap();
                    *lo8 = out_lo;
                    *hi8 = out_hi;
                    if raw_v != [0_i16; 8] || (PAIR && wake_mask != 0) {
                        let raw_mask = pack_i16_mask8(&raw_v);
                        let active_mask = raw_mask | wake_mask;
                        let ilo = init_lo;
                        let ihi = init_hi;
                        let rows8 = [&r0, &r1, &r2, &r3, &r4, &r5, &r6, &r7];
                        let r1_m = raw_mask & raw_mask.wrapping_sub(1);
                        if raw_mask == 0 || (r1_m & r1_m.wrapping_sub(1)) == 0 {
                            handle_crossings_1or2_step8_q::<PAIR>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                active_mask,
                                &ilo,
                                &ihi,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        } else {
                            tier2_crossings_step8_q::<PAIR, $no_dark>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                &ilo,
                                &ihi,
                                raw_mask,
                                wake_mask,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        }
                    }
                }
            }};
        }
        if no_dark_cap {
            run_chunks!(true);
        } else {
            run_chunks!(false);
        }
    }
    if n8 < n_live {
        scan_col_step8_stride2_tail_q::<PAIR>(
            &ctx, first_dx, n8, n_live, lo, hi, watch, lanes, peer_pool, peer_used,
        );
    }
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined <8-live-column scalar tail keeps scan_col_step8_stride2_q compact in L1I"
)]
fn scan_col_step8_stride2_tail_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    first_dx: usize,
    tail_start: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let strip_q = ctx.strip_q;
    let strip_stride = ctx.strip_stride;
    let view = ctx.view;
    let plane_stride = ctx.plane_stride;
    let limits = ctx.limits;
    let at0 = ctx.at0_base;
    for ci in tail_start..n_live {
        let idx = first_dx + ci * 2;
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let col_base = ctx.strip_base + idx;
        let plane_lane_base = ctx.plane_base + idx;
        let mut prev = if at0 > 0 {
            view.get_q(plane_lane_base - plane_stride)
        } else {
            strip_q[col_base]
        };
        for t in 0..8 {
            let v = strip_q[col_base + t * strip_stride];
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    &mut watch[ci],
                    peer_pool,
                    peer_used,
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            } else {
                lane.take_single(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            }
            if lane.ambig {
                break;
            }
            prev = v;
        }
    }
}

/// Compacted keep-2 sampled diagonal 8-lane 3-state SSE2 `PMINSW/PMAXSW` 8-row strip kernel
/// (`DIAG_SAMPLE = 2`, `d % 3 != 2` in `scan_all4_sampled_q`).
/// Gathers 8 live diagonals per row from a contiguous 11- or 12-pixel L1D-hot slice and runs
/// with 100% live SIMD lanes, zero masking, and constant phase across every chunk.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "compacted keep-2 8-lane SSE2 sampled diagonal Tier-1 kernel with zero dead lanes"
)]
fn scan_diag_step8_keep2_q<const PAIR: bool>(
    view: PlaneView<'_>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &[i16],
    base: usize,
    strip_stride: usize,
    phase0: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    limits: FastLaneLimitsQ,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
) {
    let no_dark_cap = PAIR && limits.dark_q == i16::MAX;
    let c_m1 = limits.change_m1_i16;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let first_dx = usize::from(phase0 == 2);
    let odd_phase = phase0 == 1;
    let chunks = n_live / 8;
    let n8 = chunks * 8;
    let ctx = Step8Ctx {
        view,
        plane_base,
        plane_stride,
        strip_q,
        strip_base: base,
        strip_stride,
        limits,
        at0_base,
        at0_mode,
        y_val,
        lane_offsets: if odd_phase {
            OFF_KEEP2_ODD
        } else {
            OFF_KEEP2_EVEN
        },
    };
    if chunks > 0 {
        let span = if odd_phase {
            chunks * 12
        } else {
            chunks * 12 - 1
        };
        let b0 = base + first_dx;
        let r0s = &strip_q[b0..b0 + span];
        let r1s = &strip_q[b0 + strip_stride..b0 + strip_stride + span];
        let r2s = &strip_q[b0 + 2 * strip_stride..b0 + 2 * strip_stride + span];
        let r3s = &strip_q[b0 + 3 * strip_stride..b0 + 3 * strip_stride + span];
        let r4s = &strip_q[b0 + 4 * strip_stride..b0 + 4 * strip_stride + span];
        let r5s = &strip_q[b0 + 5 * strip_stride..b0 + 5 * strip_stride + span];
        let r6s = &strip_q[b0 + 6 * strip_stride..b0 + 6 * strip_stride + span];
        let r7s = &strip_q[b0 + 7 * strip_stride..b0 + 7 * strip_stride + span];
        let los = &mut lo[..n8];
        let his = &mut hi[..n8];
        let watchs = &mut watch[..n8];
        let gather_even = |row: &[i16], d_off: usize| -> [i16; 8] {
            let s: &[i16; 11] = row[d_off..d_off + 11].try_into().unwrap();
            [s[0], s[1], s[3], s[4], s[6], s[7], s[9], s[10]]
        };
        let gather_odd = |row: &[i16], d_off: usize| -> [i16; 8] {
            let s: &[i16; 12] = row[d_off..d_off + 12].try_into().unwrap();
            [s[0], s[2], s[3], s[5], s[6], s[8], s[9], s[11]]
        };
        macro_rules! run_chunks {
            ($no_dark:expr, $gather:ident) => {{
                for chunk in 0..chunks {
                    let off = chunk * 8;
                    let d_off = chunk * 12;
                    let init_lo: [i16; 8] = los[off..off + 8].try_into().unwrap();
                    let init_hi: [i16; 8] = his[off..off + 8].try_into().unwrap();
                    let r0 = $gather(r0s, d_off);
                    let r1 = $gather(r1s, d_off);
                    let r2 = $gather(r2s, d_off);
                    let r3 = $gather(r3s, d_off);
                    let r4 = $gather(r4s, d_off);
                    let r5 = $gather(r5s, d_off);
                    let r6 = $gather(r6s, d_off);
                    let r7 = $gather(r7s, d_off);
                    let mut lows = [0_i16; 8];
                    let mut out_lo = [0_i16; 8];
                    let mut out_hi = [0_i16; 8];
                    let mut raw_v = [0_i16; 8];
                    for k in 0..8 {
                        let l01 = r0[k].min(r1[k]);
                        let h01 = r0[k].max(r1[k]);
                        let l23 = r2[k].min(r3[k]);
                        let h23 = r2[k].max(r3[k]);
                        let l45 = r4[k].min(r5[k]);
                        let h45 = r4[k].max(r5[k]);
                        let l67 = r6[k].min(r7[k]);
                        let h67 = r6[k].max(r7[k]);
                        let l03 = l01.min(l23);
                        let h03 = h01.max(h23);
                        let l47 = l45.min(l67);
                        let h47 = h45.max(h67);
                        let smin = l03.min(l47);
                        let smax = h03.max(h47);
                        let nl = init_lo[k].min(smin);
                        let nh = init_hi[k].max(smax);
                        lows[k] = nl;
                        let is_s1 = init_lo[k] == i16::MAX;
                        let is_s2 = init_hi[k] == i16::MIN;
                        out_lo[k] = if is_s1 { i16::MAX } else { nl };
                        out_hi[k] = if is_s2 { i16::MIN } else { nh };
                        let eff_hi = if is_s1 { init_hi[k].max(h03) } else { nh };
                        let eff_lo = if is_s2 { init_lo[k].min(l03) } else { nl };
                        let c = if $no_dark {
                            (eff_hi.saturating_sub(c_m1) > eff_lo)
                                | (h47.saturating_sub(c_m1) > l47)
                        } else {
                            ((eff_hi.saturating_sub(c_m1) > eff_lo) & (eff_lo <= dark_q))
                                | ((h47.saturating_sub(c_m1) > l47) & (l47 <= dark_q))
                        };
                        raw_v[k] = if c { -1_i16 } else { 0_i16 };
                    }
                    let mut wake_mask = 0_u32;
                    if PAIR {
                        let wb: [u8; 8] = watchs[off..off + 8].try_into().unwrap();
                        if u64::from_le_bytes(wb) != 0 {
                            let mut flags = [false; 16];
                            for k in 0..8 {
                                flags[k] = (wb[k] & 2) != 0;
                                flags[8 + k] = (wb[k] & 1) != 0;
                            }
                            let packed = pack_16_bools(flags);
                            let w2 = packed & 0xFF;
                            let w1 = packed >> 8;
                            wake_mask = w2;
                            if w1 != 0 {
                                let mut le_v = [0_i16; 8];
                                for k in 0..8 {
                                    le_v[k] = if lows[k] <= peer_q { -1_i16 } else { 0_i16 };
                                }
                                wake_mask |= w1 & pack_i16_mask8(&le_v);
                            }
                        }
                    }
                    let lo8: &mut [i16; 8] = (&mut los[off..off + 8]).try_into().unwrap();
                    let hi8: &mut [i16; 8] = (&mut his[off..off + 8]).try_into().unwrap();
                    *lo8 = out_lo;
                    *hi8 = out_hi;
                    if raw_v != [0_i16; 8] || (PAIR && wake_mask != 0) {
                        let raw_mask = pack_i16_mask8(&raw_v);
                        let active_mask = raw_mask | wake_mask;
                        let ilo = init_lo;
                        let ihi = init_hi;
                        let rows8 = [&r0, &r1, &r2, &r3, &r4, &r5, &r6, &r7];
                        let r1_m = raw_mask & raw_mask.wrapping_sub(1);
                        if raw_mask == 0 || (r1_m & r1_m.wrapping_sub(1)) == 0 {
                            handle_crossings_1or2_step8_q::<PAIR>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                active_mask,
                                &ilo,
                                &ihi,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        } else {
                            tier2_crossings_step8_q::<PAIR, $no_dark>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                &ilo,
                                &ihi,
                                raw_mask,
                                wake_mask,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        }
                    }
                }
            }};
        }
        match (no_dark_cap, odd_phase) {
            (true, false) => run_chunks!(true, gather_even),
            (true, true) => run_chunks!(true, gather_odd),
            (false, false) => run_chunks!(false, gather_even),
            (false, true) => run_chunks!(false, gather_odd),
        }
    }
    if n8 < n_live {
        scan_diag_step8_keep2_tail_q::<PAIR>(
            &ctx, first_dx, odd_phase, n8, n_live, lo, hi, watch, lanes, peer_pool, peer_used,
        );
    }
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined <8-live-diagonal scalar tail keeps scan_diag_step8_keep2_q compact in L1I"
)]
fn scan_diag_step8_keep2_tail_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    first_dx: usize,
    odd_phase: bool,
    tail_start: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let strip_q = ctx.strip_q;
    let strip_stride = ctx.strip_stride;
    let view = ctx.view;
    let plane_stride = ctx.plane_stride;
    let limits = ctx.limits;
    for ci in tail_start..n_live {
        let idx = first_dx
            + if odd_phase {
                (ci >> 1) * 3 + (ci & 1) * 2
            } else {
                k2_to_diag(ci)
            };
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let col_base = ctx.strip_base + idx;
        let plane_lane_base = ctx.plane_base + idx;
        let at0 = match ctx.at0_mode {
            0 => ctx.at0_base,
            1 => (ctx.at0_base + idx).min(ctx.y_val),
            _ => ctx.y_val.min(ctx.at0_base - idx),
        };
        let mut prev = if at0 > 0 {
            view.get_q(plane_lane_base - plane_stride)
        } else {
            strip_q[col_base]
        };
        for t in 0..8 {
            let v = strip_q[col_base + t * strip_stride];
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    &mut watch[ci],
                    peer_pool,
                    peer_used,
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            } else {
                lane.take_single(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            }
            if lane.ambig {
                break;
            }
            prev = v;
        }
    }
}

/// Compacted stride-3 complement diagonal 8-lane 3-state SSE2 `PMINSW/PMAXSW` 8-row strip kernel
/// (`DIAG_SAMPLE = 4`, `d % 3 == 2` in `COV_COMP`).
/// Gathers 8 live `d % 3 == 2` pixels per row from a contiguous 22-pixel L1D-hot slice
/// (`[s[0], s[3], ..., s[21]]`) and runs with 100% live SIMD lanes and zero masking.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "compacted stride-3 8-lane SSE2 complement diagonal Tier-1 kernel with zero dead lanes"
)]
fn scan_diag_step8_stride3_q<const PAIR: bool>(
    view: PlaneView<'_>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &[i16],
    base: usize,
    strip_stride: usize,
    phase0: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    limits: FastLaneLimitsQ,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
) {
    let no_dark_cap = PAIR && limits.dark_q == i16::MAX;
    let c_m1 = limits.change_m1_i16;
    let dark_q = limits.dark_q;
    let peer_q = limits.peer_q;
    let first_dx = 2 - phase0;
    let chunks = n_live / 8;
    let n8 = chunks * 8;
    let ctx = Step8Ctx {
        view,
        plane_base,
        plane_stride,
        strip_q,
        strip_base: base,
        strip_stride,
        limits,
        at0_base,
        at0_mode,
        y_val,
        lane_offsets: OFF_STRIDE3,
    };
    if chunks > 0 {
        let span = chunks * 24 - 2;
        let b0 = base + first_dx;
        let r0s = &strip_q[b0..b0 + span];
        let r1s = &strip_q[b0 + strip_stride..b0 + strip_stride + span];
        let r2s = &strip_q[b0 + 2 * strip_stride..b0 + 2 * strip_stride + span];
        let r3s = &strip_q[b0 + 3 * strip_stride..b0 + 3 * strip_stride + span];
        let r4s = &strip_q[b0 + 4 * strip_stride..b0 + 4 * strip_stride + span];
        let r5s = &strip_q[b0 + 5 * strip_stride..b0 + 5 * strip_stride + span];
        let r6s = &strip_q[b0 + 6 * strip_stride..b0 + 6 * strip_stride + span];
        let r7s = &strip_q[b0 + 7 * strip_stride..b0 + 7 * strip_stride + span];
        let los = &mut lo[..n8];
        let his = &mut hi[..n8];
        let watchs = &mut watch[..n8];
        let gather3 = |row: &[i16], d_off: usize| -> [i16; 8] {
            let s: &[i16; 22] = row[d_off..d_off + 22].try_into().unwrap();
            [s[0], s[3], s[6], s[9], s[12], s[15], s[18], s[21]]
        };
        macro_rules! run_chunks {
            ($no_dark:expr) => {{
                for chunk in 0..chunks {
                    let off = chunk * 8;
                    let d_off = chunk * 24;
                    let init_lo: [i16; 8] = los[off..off + 8].try_into().unwrap();
                    let init_hi: [i16; 8] = his[off..off + 8].try_into().unwrap();
                    let r0 = gather3(r0s, d_off);
                    let r1 = gather3(r1s, d_off);
                    let r2 = gather3(r2s, d_off);
                    let r3 = gather3(r3s, d_off);
                    let r4 = gather3(r4s, d_off);
                    let r5 = gather3(r5s, d_off);
                    let r6 = gather3(r6s, d_off);
                    let r7 = gather3(r7s, d_off);
                    let mut lows = [0_i16; 8];
                    let mut out_lo = [0_i16; 8];
                    let mut out_hi = [0_i16; 8];
                    let mut raw_v = [0_i16; 8];
                    for k in 0..8 {
                        let l01 = r0[k].min(r1[k]);
                        let h01 = r0[k].max(r1[k]);
                        let l23 = r2[k].min(r3[k]);
                        let h23 = r2[k].max(r3[k]);
                        let l45 = r4[k].min(r5[k]);
                        let h45 = r4[k].max(r5[k]);
                        let l67 = r6[k].min(r7[k]);
                        let h67 = r6[k].max(r7[k]);
                        let l03 = l01.min(l23);
                        let h03 = h01.max(h23);
                        let l47 = l45.min(l67);
                        let h47 = h45.max(h67);
                        let smin = l03.min(l47);
                        let smax = h03.max(h47);
                        let nl = init_lo[k].min(smin);
                        let nh = init_hi[k].max(smax);
                        lows[k] = nl;
                        let is_s1 = init_lo[k] == i16::MAX;
                        let is_s2 = init_hi[k] == i16::MIN;
                        out_lo[k] = if is_s1 { i16::MAX } else { nl };
                        out_hi[k] = if is_s2 { i16::MIN } else { nh };
                        let eff_hi = if is_s1 { init_hi[k].max(h03) } else { nh };
                        let eff_lo = if is_s2 { init_lo[k].min(l03) } else { nl };
                        let c = if $no_dark {
                            (eff_hi.saturating_sub(c_m1) > eff_lo)
                                | (h47.saturating_sub(c_m1) > l47)
                        } else {
                            ((eff_hi.saturating_sub(c_m1) > eff_lo) & (eff_lo <= dark_q))
                                | ((h47.saturating_sub(c_m1) > l47) & (l47 <= dark_q))
                        };
                        raw_v[k] = if c { -1_i16 } else { 0_i16 };
                    }
                    let mut wake_mask = 0_u32;
                    if PAIR {
                        let wb: [u8; 8] = watchs[off..off + 8].try_into().unwrap();
                        if u64::from_le_bytes(wb) != 0 {
                            let mut flags = [false; 16];
                            for k in 0..8 {
                                flags[k] = (wb[k] & 2) != 0;
                                flags[8 + k] = (wb[k] & 1) != 0;
                            }
                            let packed = pack_16_bools(flags);
                            let w2 = packed & 0xFF;
                            let w1 = packed >> 8;
                            wake_mask = w2;
                            if w1 != 0 {
                                let mut le_v = [0_i16; 8];
                                for k in 0..8 {
                                    le_v[k] = if lows[k] <= peer_q { -1_i16 } else { 0_i16 };
                                }
                                wake_mask |= w1 & pack_i16_mask8(&le_v);
                            }
                        }
                    }
                    let lo8: &mut [i16; 8] = (&mut los[off..off + 8]).try_into().unwrap();
                    let hi8: &mut [i16; 8] = (&mut his[off..off + 8]).try_into().unwrap();
                    *lo8 = out_lo;
                    *hi8 = out_hi;
                    if raw_v != [0_i16; 8] || (PAIR && wake_mask != 0) {
                        let raw_mask = pack_i16_mask8(&raw_v);
                        let active_mask = raw_mask | wake_mask;
                        let ilo = init_lo;
                        let ihi = init_hi;
                        let rows8 = [&r0, &r1, &r2, &r3, &r4, &r5, &r6, &r7];
                        let r1_m = raw_mask & raw_mask.wrapping_sub(1);
                        if raw_mask == 0 || (r1_m & r1_m.wrapping_sub(1)) == 0 {
                            handle_crossings_1or2_step8_q::<PAIR>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                active_mask,
                                &ilo,
                                &ihi,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        } else {
                            tier2_crossings_step8_q::<PAIR, $no_dark>(
                                &ctx,
                                &rows8,
                                first_dx + d_off,
                                &ilo,
                                &ihi,
                                raw_mask,
                                wake_mask,
                                lo8,
                                hi8,
                                (&mut watchs[off..off + 8]).try_into().unwrap(),
                                lanes,
                                peer_pool,
                                peer_used,
                            );
                        }
                    }
                }
            }};
        }
        if no_dark_cap {
            run_chunks!(true);
        } else {
            run_chunks!(false);
        }
    }
    if n8 < n_live {
        scan_diag_step8_stride3_tail_q::<PAIR>(
            &ctx, first_dx, n8, n_live, lo, hi, watch, lanes, peer_pool, peer_used,
        );
    }
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined <8-live-diagonal scalar tail keeps scan_diag_step8_stride3_q compact in L1I"
)]
fn scan_diag_step8_stride3_tail_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    first_dx: usize,
    tail_start: usize,
    n_live: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let strip_q = ctx.strip_q;
    let strip_stride = ctx.strip_stride;
    let view = ctx.view;
    let plane_stride = ctx.plane_stride;
    let limits = ctx.limits;
    for ci in tail_start..n_live {
        let idx = first_dx + ci * 3;
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let col_base = ctx.strip_base + idx;
        let plane_lane_base = ctx.plane_base + idx;
        let at0 = match ctx.at0_mode {
            0 => ctx.at0_base,
            1 => (ctx.at0_base + idx).min(ctx.y_val),
            _ => ctx.y_val.min(ctx.at0_base - idx),
        };
        let mut prev = if at0 > 0 {
            view.get_q(plane_lane_base - plane_stride)
        } else {
            strip_q[col_base]
        };
        for t in 0..8 {
            let v = strip_q[col_base + t * strip_stride];
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    &mut watch[ci],
                    peer_pool,
                    peer_used,
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            } else {
                lane.take_single(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[ci],
                    &mut hi[ci],
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            }
            if lane.ambig {
                break;
            }
            prev = v;
        }
    }
}

/// Thin dispatcher mapping uncompacted sampling modes (`0` = full, `1` = even cols,
/// `2` = kept diags, `3` = odd cols) onto the 3 compact `SAMPLE_KIND` kernels (`0` = full,
/// `1` = even/odd cols, `2` = kept diags).
#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "zero-cost const SAMPLE dispatcher into 3 compact SAMPLE_KIND kernels"
)]
fn scan_row_slice_step8_masked_q<const PAIR: bool, const SAMPLE: u8>(
    view: PlaneView<'_>,
    plane_base: usize,
    plane_stride: usize,
    strip_q: &[i16],
    base: usize,
    strip_stride: usize,
    len: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    limits: FastLaneLimitsQ,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
    phase0: usize,
) {
    const V_ALL3: [[i16; 8]; 3] = [[-1; 8]; 3];
    const V_EVEN3: [[i16; 8]; 3] = [[-1, 0, -1, 0, -1, 0, -1, 0]; 3];
    const V_ODD3: [[i16; 8]; 3] = [[0, -1, 0, -1, 0, -1, 0, -1]; 3];
    const V_DIAG_KEEP: [[i16; 8]; 3] = [
        [-1, -1, 0, -1, -1, 0, -1, -1],
        [-1, 0, -1, -1, 0, -1, -1, 0],
        [0, -1, -1, 0, -1, -1, 0, -1],
    ];
    const DIAG_KEEP: [u32; 3] = [0xDB, 0x6D, 0xB6];
    match SAMPLE {
        0 => scan_row_slice_step8_core_q::<PAIR, 0>(
            view,
            plane_base,
            plane_stride,
            strip_q,
            base,
            strip_stride,
            len,
            lo,
            hi,
            watch,
            lanes,
            peer_pool,
            peer_used,
            limits,
            at0_base,
            at0_mode,
            y_val,
            phase0,
            &V_ALL3,
            [0xFF; 3],
            0,
        ),
        1 => scan_row_slice_step8_core_q::<PAIR, 1>(
            view,
            plane_base,
            plane_stride,
            strip_q,
            base,
            strip_stride,
            len,
            lo,
            hi,
            watch,
            lanes,
            peer_pool,
            peer_used,
            limits,
            at0_base,
            at0_mode,
            y_val,
            phase0,
            &V_EVEN3,
            [0x55; 3],
            1,
        ),
        3 => scan_row_slice_step8_core_q::<PAIR, 1>(
            view,
            plane_base,
            plane_stride,
            strip_q,
            base,
            strip_stride,
            len,
            lo,
            hi,
            watch,
            lanes,
            peer_pool,
            peer_used,
            limits,
            at0_base,
            at0_mode,
            y_val,
            phase0,
            &V_ODD3,
            [0xAA; 3],
            3,
        ),
        _ => scan_row_slice_step8_core_q::<PAIR, 2>(
            view,
            plane_base,
            plane_stride,
            strip_q,
            base,
            strip_stride,
            len,
            lo,
            hi,
            watch,
            lanes,
            peer_pool,
            peer_used,
            limits,
            at0_base,
            at0_mode,
            y_val,
            phase0,
            &V_DIAG_KEEP,
            DIAG_KEEP,
            2,
        ),
    }
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined <8-pixel scalar tail keeps scan_row_slice_step8_core_q compact in L1I"
)]
fn scan_row_slice_step8_tail_q<const PAIR: bool>(
    ctx: &Step8Ctx<'_>,
    tail_start: usize,
    len: usize,
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &mut [u8],
    lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
    sample: u8,
    phase0: usize,
) {
    let strip_q = ctx.strip_q;
    let strip_stride = ctx.strip_stride;
    let view = ctx.view;
    let plane_stride = ctx.plane_stride;
    let limits = ctx.limits;
    for idx in tail_start..len {
        let keep = match sample {
            0 => true,
            1 => (idx & 1) == 0,
            2 => (phase0 + idx) % 3 != 2,
            3 => (idx & 1) == 1,
            _ => (phase0 + idx) % 3 == 2,
        };
        if !keep {
            continue;
        }
        let lane = &mut lanes[idx];
        if lane.ambig {
            continue;
        }
        let col_base = ctx.strip_base + idx;
        let plane_lane_base = ctx.plane_base + idx;
        let at0 = match ctx.at0_mode {
            0 => ctx.at0_base,
            1 => (ctx.at0_base + idx).min(ctx.y_val),
            _ => ctx.y_val.min(ctx.at0_base - idx),
        };
        let mut prev = if at0 > 0 {
            view.get_q(plane_lane_base - plane_stride)
        } else {
            strip_q[col_base]
        };
        for t in 0..8 {
            let v = strip_q[col_base + t * strip_stride];
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[idx],
                    &mut hi[idx],
                    &mut watch[idx],
                    peer_pool,
                    peer_used,
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            } else {
                lane.take_single(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[idx],
                    &mut hi[idx],
                    view,
                    plane_lane_base + t * plane_stride,
                    plane_stride,
                    limits,
                );
            }
            if lane.ambig {
                break;
            }
            prev = v;
        }
    }
}

#[inline]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branchless SSE2 8-lane 3-state skip test across 8-16 lanes"
)]
fn can_skip_slice_q_preq<const PAIR: bool, const ALL_ACTIVE: bool>(
    bmin_q: i16,
    bmax_q: i16,
    lo_slice: &mut [i16],
    hi_slice: &mut [i16],
    watch_slice: &[u8],
    limits: FastLaneLimitsQ,
) -> bool {
    let bd = bmax_q.wrapping_sub(bmin_q).cast_unsigned();
    if bd >= limits.change_q && bmin_q <= limits.dark_q {
        return false;
    }
    if PAIR {
        let wake_any = bmin_q <= limits.peer_q;
        let (w_chunks, w_rem) = watch_slice.as_chunks::<8>();
        for &wc in w_chunks {
            let w8 = u64::from_ne_bytes(wc);
            let hit = if wake_any {
                w8 != 0
            } else {
                (w8 & 0x0202_0202_0202_0202) != 0
            };
            if hit {
                return false;
            }
        }
        let rem_hit = if wake_any {
            w_rem.iter().any(|&w| w != 0)
        } else {
            w_rem.contains(&2)
        };
        if rem_hit {
            return false;
        }
    }
    let change_q = limits.change_q;
    let c_m1 = limits.change_m1_i16;
    let dark_q = limits.dark_q;
    let mut fail = 0_i16;
    let (lo_chunks, lo_rem) = lo_slice.as_chunks::<8>();
    let (hi_chunks, hi_rem) = hi_slice.as_chunks::<8>();
    for (l8, h8) in lo_chunks.iter().zip(hi_chunks.iter()) {
        for k in 0..8 {
            let l = l8[k];
            let h = h8[k];
            let eff_l = if l == i16::MAX { bmin_q } else { l };
            let eff_h = if h == i16::MIN { bmax_q } else { h };
            let active_ok = (bmin_q >= eff_l)
                & (bmax_q <= eff_h)
                & ((eff_h.saturating_sub(c_m1) <= eff_l) | (eff_l > dark_q));
            let ok = if ALL_ACTIVE {
                active_ok
            } else {
                ((l == i16::MIN) & (h == i16::MAX)) | active_ok
            };
            fail |= if ok { 0 } else { -1 };
        }
        if fail != 0 {
            break;
        }
    }
    if fail == 0 {
        for (&l, &h) in lo_rem.iter().zip(hi_rem.iter()) {
            if !ALL_ACTIVE && l == i16::MIN && h == i16::MAX {
                continue;
            }
            let eff_l = if l == i16::MAX { bmin_q } else { l };
            let eff_h = if h == i16::MIN { bmax_q } else { h };
            let ok = (bmin_q >= eff_l)
                & (bmax_q <= eff_h)
                & ((eff_h.wrapping_sub(eff_l).cast_unsigned() < change_q) | (eff_l > dark_q));
            if !ok {
                fail = -1;
                break;
            }
        }
        if fail == 0 {
            return true;
        }
    }
    if bmin_q == bmax_q {
        for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
            if !ALL_ACTIVE && l == i16::MIN && h == i16::MAX {
                continue;
            }
            let nl = l.min(bmin_q);
            let nh = h.max(bmin_q);
            if nh.wrapping_sub(nl).cast_unsigned() >= change_q && nl <= dark_q {
                return false;
            }
        }
        for (l, h) in lo_slice.iter_mut().zip(hi_slice.iter_mut()) {
            if *l != i16::MAX {
                *l = (*l).min(bmin_q);
            }
            if *h != i16::MIN {
                *h = (*h).max(bmin_q);
            }
        }
        return true;
    }
    false
}

/// Computes the 30-bit (or fewer) active sub-slice bitmask for `DR` (`bx0_off = 1, bx1_off = 7`)
/// or `DL` (`bx0_off = 0, bx1_off = 6`) across one 8×`t_mid` tile.
///
/// 100%-sound tile-level pre-checks:
/// 1. Empty `prefix` range -> `0` immediately.
/// 2. When the entire tile's `(tile_min_q, tile_max_q)` cannot self-trigger (`tile_can_skip`),
///    runs a single contiguous 8-wide SSE2 `can_skip_slice_q_preq` across all `t_mid` lanes; if
///    all lanes pass, skips all `<= 30` sub-slice loops at once.
/// 3. When every block in the tile is hot (`tile_all_hot`) or `row_blocks_q` is `None`, skips
///    all per-sub-slice `rb_hot` / `can_skip_slice_q_preq` checks.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "shared tile-wide + per-sub-slice DR/DL skip pre-check shrinks scan_cols_and_diags_q in L1I"
)]
fn diag_tile_todo_q<const PAIR: bool>(
    tx: usize,
    t_mid: usize,
    d_tile: usize,
    bx0_off: usize,
    bx1_off: usize,
    tile_can_skip: bool,
    tile_all_hot: bool,
    tile_min_q: i16,
    tile_max_q: i16,
    row_blocks_q: Option<&[(i16, i16)]>,
    rb_hot: &[u64],
    prefix: &[u32],
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &[u8],
    limits: FastLaneLimitsQ,
) -> u32 {
    const SUB: usize = 8;
    let active_lanes = prefix[d_tile + t_mid] - prefix[d_tile];
    if active_lanes == 0 {
        return 0;
    }
    if tile_can_skip
        && can_skip_slice_q_preq::<PAIR, false>(
            tile_min_q,
            tile_max_q,
            &mut lo[d_tile..d_tile + t_mid],
            &mut hi[d_tile..d_tile + t_mid],
            &watch[d_tile..d_tile + t_mid],
            limits,
        )
    {
        return 0;
    }
    let Some(rb) = row_blocks_q.filter(|_| !tile_all_hot) else {
        if active_lanes as usize == t_mid {
            let n_subs = t_mid.div_ceil(SUB);
            return if n_subs >= 32 {
                !0_u32
            } else {
                (1_u32 << n_subs) - 1
            };
        }
        let mut todo = 0_u32;
        let mut s_idx = 0_usize;
        let mut local_off = 0_usize;
        while local_off < t_mid {
            let slen = SUB.min(t_mid - local_off);
            let d0 = d_tile + local_off;
            if prefix[d0 + slen] != prefix[d0] {
                todo |= 1_u32 << s_idx;
            }
            local_off += slen;
            s_idx += 1;
        }
        return todo;
    };
    let mut todo = 0_u32;
    let mut s_idx = 0_usize;
    let mut local_off = 0_usize;
    while local_off < t_mid {
        let slen = SUB.min(t_mid - local_off);
        let sub_off = tx + local_off;
        let d0 = d_tile + local_off;
        if prefix[d0 + slen] != prefix[d0] {
            let bx0 = (bx0_off + sub_off) / BAND_ROWS;
            let bx1 = (sub_off + slen + bx1_off) / BAND_ROWS;
            let hot = ((rb_hot[bx0 >> 6] >> (bx0 & 63)) & 1) != 0
                || ((rb_hot[bx1 >> 6] >> (bx1 & 63)) & 1) != 0;
            let skip = if hot {
                false
            } else {
                let (lo0, hi0) = rb[bx0];
                let (bmin_q, bmax_q) = if bx1 == bx0 {
                    (lo0, hi0)
                } else {
                    let (lo1, hi1) = rb[bx1];
                    (lo0.min(lo1), hi0.max(hi1))
                };
                can_skip_slice_q_preq::<PAIR, false>(
                    bmin_q,
                    bmax_q,
                    &mut lo[d0..d0 + slen],
                    &mut hi[d0..d0 + slen],
                    &watch[d0..d0 + slen],
                    limits,
                )
            };
            if !skip {
                todo |= 1_u32 << s_idx;
            }
        }
        local_off += slen;
        s_idx += 1;
    }
    todo
}

/// Computes the 20-bit (or fewer) active 12-diagonal (= 8 live `d % 3 != 2` diagonals) sub-slice
/// bitmask for `DR` (`bx0_off = 1, bx1_off = 7`) or `DL` (`bx0_off = 0, bx1_off = 6`) across one
/// 8×`t_mid` tile on compacted keep-2 diagonal scratch arrays (`n_diag - n_diag / 3` entries, 100% live).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "compacted keep-2 sampled diagonal tile/sub-slice skip pre-check (12 diag = 8 live)"
)]
fn diag_tile_todo_keep2_q<const PAIR: bool>(
    tx: usize,
    t_mid: usize,
    d_tile: usize,
    bx0_off: usize,
    bx1_off: usize,
    tile_can_skip: bool,
    tile_all_hot: bool,
    tile_min_q: i16,
    tile_max_q: i16,
    row_blocks_q: Option<&[(i16, i16)]>,
    rb_hot: &[u64],
    prefix: &[u32],
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &[u8],
    limits: FastLaneLimitsQ,
) -> u32 {
    const SUB_K2: usize = 12;
    let comp_start = diag_to_k2(d_tile);
    let comp_end = diag_to_k2(d_tile + t_mid);
    let active_lanes = prefix[comp_end] - prefix[comp_start];
    if active_lanes == 0 {
        return 0;
    }
    if tile_can_skip
        && can_skip_slice_q_preq::<PAIR, true>(
            tile_min_q,
            tile_max_q,
            &mut lo[comp_start..comp_end],
            &mut hi[comp_start..comp_end],
            &watch[comp_start..comp_end],
            limits,
        )
    {
        return 0;
    }
    let Some(rb) = row_blocks_q.filter(|_| !tile_all_hot) else {
        if active_lanes as usize == comp_end - comp_start {
            let n_subs = t_mid.div_ceil(SUB_K2);
            return if n_subs >= 32 {
                !0_u32
            } else {
                (1_u32 << n_subs) - 1
            };
        }
        let mut todo = 0_u32;
        let mut s_idx = 0_usize;
        let mut local_off = 0_usize;
        while local_off < t_mid {
            let slen = SUB_K2.min(t_mid - local_off);
            let d0 = d_tile + local_off;
            let dc0 = diag_to_k2(d0);
            let dc1 = diag_to_k2(d0 + slen);
            if prefix[dc1] != prefix[dc0] {
                todo |= 1_u32 << s_idx;
            }
            local_off += slen;
            s_idx += 1;
        }
        return todo;
    };
    let mut todo = 0_u32;
    let mut s_idx = 0_usize;
    let mut local_off = 0_usize;
    while local_off < t_mid {
        let slen = SUB_K2.min(t_mid - local_off);
        let sub_off = tx + local_off;
        let d0 = d_tile + local_off;
        let dc0 = diag_to_k2(d0);
        let dc1 = diag_to_k2(d0 + slen);
        if prefix[dc1] != prefix[dc0] {
            let bx0 = (bx0_off + sub_off) / BAND_ROWS;
            let bx1 = (sub_off + slen + bx1_off) / BAND_ROWS;
            let mut hot = false;
            let mut bmin_q = i16::MAX;
            let mut bmax_q = i16::MIN;
            for bx in bx0..=bx1 {
                if ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0 {
                    hot = true;
                    break;
                }
                let (lo_b, hi_b) = rb[bx];
                bmin_q = bmin_q.min(lo_b);
                bmax_q = bmax_q.max(hi_b);
            }
            let skip = if hot {
                false
            } else {
                can_skip_slice_q_preq::<PAIR, true>(
                    bmin_q,
                    bmax_q,
                    &mut lo[dc0..dc1],
                    &mut hi[dc0..dc1],
                    &watch[dc0..dc1],
                    limits,
                )
            };
            if !skip {
                todo |= 1_u32 << s_idx;
            }
        }
        local_off += slen;
        s_idx += 1;
    }
    todo
}

/// Computes the 10-bit (or fewer) active 24-diagonal (= 8 live `d % 3 == 2` diagonals) sub-slice
/// bitmask for `DR` (`bx0_off = 1, bx1_off = 7`) or `DL` (`bx0_off = 0, bx1_off = 6`) across one
/// 8×`t_mid` tile on compacted stride-3 diagonal scratch arrays (`n_diag / 3` entries, 100% live).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "compacted stride-3 complement diagonal tile/sub-slice skip pre-check (24 diag = 8 live)"
)]
fn diag_tile_todo_stride3_q<const PAIR: bool>(
    tx: usize,
    t_mid: usize,
    d_tile: usize,
    bx0_off: usize,
    bx1_off: usize,
    tile_can_skip: bool,
    tile_all_hot: bool,
    tile_min_q: i16,
    tile_max_q: i16,
    row_blocks_q: Option<&[(i16, i16)]>,
    rb_hot: &[u64],
    prefix: &[u32],
    lo: &mut [i16],
    hi: &mut [i16],
    watch: &[u8],
    limits: FastLaneLimitsQ,
) -> u32 {
    const SUB_3: usize = 24;
    let comp_start = d_tile / 3;
    let comp_end = (d_tile + t_mid) / 3;
    let active_lanes = prefix[comp_end] - prefix[comp_start];
    if active_lanes == 0 {
        return 0;
    }
    if tile_can_skip
        && can_skip_slice_q_preq::<PAIR, true>(
            tile_min_q,
            tile_max_q,
            &mut lo[comp_start..comp_end],
            &mut hi[comp_start..comp_end],
            &watch[comp_start..comp_end],
            limits,
        )
    {
        return 0;
    }
    let Some(rb) = row_blocks_q.filter(|_| !tile_all_hot) else {
        if active_lanes as usize == comp_end - comp_start {
            let n_subs = t_mid.div_ceil(SUB_3);
            return if n_subs >= 32 {
                !0_u32
            } else {
                (1_u32 << n_subs) - 1
            };
        }
        let mut todo = 0_u32;
        let mut s_idx = 0_usize;
        let mut local_off = 0_usize;
        while local_off < t_mid {
            let slen = SUB_3.min(t_mid - local_off);
            let d0 = d_tile + local_off;
            let dc0 = d0 / 3;
            let dc1 = (d0 + slen) / 3;
            if prefix[dc1] != prefix[dc0] {
                todo |= 1_u32 << s_idx;
            }
            local_off += slen;
            s_idx += 1;
        }
        return todo;
    };
    let mut todo = 0_u32;
    let mut s_idx = 0_usize;
    let mut local_off = 0_usize;
    while local_off < t_mid {
        let slen = SUB_3.min(t_mid - local_off);
        let sub_off = tx + local_off;
        let d0 = d_tile + local_off;
        let dc0 = d0 / 3;
        let dc1 = (d0 + slen) / 3;
        if prefix[dc1] != prefix[dc0] {
            let bx0 = (bx0_off + sub_off) / BAND_ROWS;
            let bx1 = (sub_off + slen + bx1_off) / BAND_ROWS;
            let mut hot = false;
            let mut bmin_q = i16::MAX;
            let mut bmax_q = i16::MIN;
            for bx in bx0..=bx1 {
                if ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0 {
                    hot = true;
                    break;
                }
                let (lo_b, hi_b) = rb[bx];
                bmin_q = bmin_q.min(lo_b);
                bmax_q = bmax_q.max(hi_b);
            }
            let skip = if hot {
                false
            } else {
                can_skip_slice_q_preq::<PAIR, true>(
                    bmin_q,
                    bmax_q,
                    &mut lo[dc0..dc1],
                    &mut hi[dc0..dc1],
                    &watch[dc0..dc1],
                    limits,
                )
            };
            if !skip {
                todo |= 1_u32 << s_idx;
            }
        }
        local_off += slen;
        s_idx += 1;
    }
    todo
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined scalar prologue (y=1..align_end) keeps scan_cols_and_diags_q compact in L1I"
)]
fn scan_cd_prologue_q<const PAIR: bool, const MODE: u8>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    align_end: usize,
    limits: FastLaneLimitsQ,
    strip_q: &[i16],
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    col_groups: &[bool],
    dr_prefix: &[u32],
    dl_prefix: &[u32],
    c_lo: &mut [i16],
    c_hi: &mut [i16],
    c_watch: &mut [u8],
    col_lanes: &mut [HotLaneQ],
    r_lo: &mut [i16],
    r_hi: &mut [i16],
    r_watch: &mut [u8],
    dr_lanes: &mut [HotLaneQ],
    l_lo: &mut [i16],
    l_hi: &mut [i16],
    l_watch: &mut [u8],
    dl_lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let keep_col = |x: usize| -> bool {
        match MODE {
            0 => true,
            1 => (x & 1) == 0,
            _ => (x & 1) == 1,
        }
    };
    let keep_diag = |d: usize| -> bool {
        match MODE {
            0 => true,
            1 => d % 3 != 2,
            _ => d % 3 == 2,
        }
    };
    for y in 1..align_end {
        let (prev_row, row_slice) = {
            let (a, b) = strip_q.split_at(y * width);
            (&a[(y - 1) * width..], &b[..width])
        };
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                for x in x0..x1 {
                    if !keep_col(x) {
                        continue;
                    }
                    let ci = if MODE != 0 { x >> 1 } else { x };
                    let v = row_slice[x];
                    if PAIR {
                        col_lanes[x].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut c_lo[ci],
                            &mut c_hi[ci],
                            &mut c_watch[ci],
                            peer_pool,
                            peer_used,
                            view,
                            y * width + x,
                            width,
                            limits,
                        );
                    } else {
                        col_lanes[x].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut c_lo[ci],
                            &mut c_hi[ci],
                            view,
                            y * width + x,
                            width,
                            limits,
                        );
                    }
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if MODE == 2 {
                if d0 % 3 == 2 {
                    let dc = d0 / 3;
                    let v0 = row_slice[0];
                    r_lo[dc] = v0;
                    r_hi[dc] = v0;
                }
                let mut x = 3 - ((d0 + 1) % 3);
                while x < width {
                    let d = d0 + x;
                    let dc = d / 3;
                    if dr_prefix[dc + 1] != dr_prefix[dc] {
                        let v = row_slice[x];
                        if PAIR {
                            dr_lanes[d].take_pair(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[dc],
                                &mut r_hi[dc],
                                &mut r_watch[dc],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        } else {
                            dr_lanes[d].take_single(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[dc],
                                &mut r_hi[dc],
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        }
                    }
                    x += 3;
                }
            } else if MODE == 1 {
                if d0 % 3 != 2 {
                    let dc = diag_to_k2(d0);
                    let v0 = row_slice[0];
                    r_lo[dc] = v0;
                    r_hi[dc] = v0;
                }
                for x in 1..width {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let dc = diag_to_k2(d);
                        if dr_prefix[dc + 1] != dr_prefix[dc] {
                            let v = row_slice[x];
                            if PAIR {
                                dr_lanes[d].take_pair(
                                    x.min(y),
                                    v,
                                    prev_row[x - 1],
                                    &mut r_lo[dc],
                                    &mut r_hi[dc],
                                    &mut r_watch[dc],
                                    peer_pool,
                                    peer_used,
                                    view,
                                    y * width + x,
                                    width + 1,
                                    limits,
                                );
                            } else {
                                dr_lanes[d].take_single(
                                    x.min(y),
                                    v,
                                    prev_row[x - 1],
                                    &mut r_lo[dc],
                                    &mut r_hi[dc],
                                    view,
                                    y * width + x,
                                    width + 1,
                                    limits,
                                );
                            }
                        }
                    }
                }
            } else {
                if keep_diag(d0) {
                    let v0 = row_slice[0];
                    r_lo[d0] = v0;
                    r_hi[d0] = v0;
                }
                for x in 1..width {
                    let d = d0 + x;
                    if dr_prefix[d + 1] != dr_prefix[d] {
                        let v = row_slice[x];
                        if PAIR {
                            dr_lanes[d].take_pair(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[d],
                                &mut r_hi[d],
                                &mut r_watch[d],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        } else {
                            dr_lanes[d].take_single(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[d],
                                &mut r_hi[d],
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        }
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if MODE == 2 {
                if dlast % 3 == 2 {
                    let dc = dlast / 3;
                    let vlast = row_slice[width - 1];
                    l_lo[dc] = vlast;
                    l_hi[dc] = vlast;
                }
                let mut x = 2 - (d0 % 3);
                while x + 1 < width {
                    let d = d0 + x;
                    let dc = d / 3;
                    if dl_prefix[dc + 1] != dl_prefix[dc] {
                        let v = row_slice[x];
                        if PAIR {
                            dl_lanes[d].take_pair(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[dc],
                                &mut l_hi[dc],
                                &mut l_watch[dc],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        } else {
                            dl_lanes[d].take_single(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[dc],
                                &mut l_hi[dc],
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        }
                    }
                    x += 3;
                }
            } else if MODE == 1 {
                if dlast % 3 != 2 {
                    let dc = diag_to_k2(dlast);
                    let vlast = row_slice[width - 1];
                    l_lo[dc] = vlast;
                    l_hi[dc] = vlast;
                }
                for x in 0..width - 1 {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let dc = diag_to_k2(d);
                        if dl_prefix[dc + 1] != dl_prefix[dc] {
                            let v = row_slice[x];
                            if PAIR {
                                dl_lanes[d].take_pair(
                                    y.min(width - 1 - x),
                                    v,
                                    prev_row[x + 1],
                                    &mut l_lo[dc],
                                    &mut l_hi[dc],
                                    &mut l_watch[dc],
                                    peer_pool,
                                    peer_used,
                                    view,
                                    y * width + x,
                                    width - 1,
                                    limits,
                                );
                            } else {
                                dl_lanes[d].take_single(
                                    y.min(width - 1 - x),
                                    v,
                                    prev_row[x + 1],
                                    &mut l_lo[dc],
                                    &mut l_hi[dc],
                                    view,
                                    y * width + x,
                                    width - 1,
                                    limits,
                                );
                            }
                        }
                    }
                }
            } else {
                if keep_diag(dlast) {
                    let vlast = row_slice[width - 1];
                    l_lo[dlast] = vlast;
                    l_hi[dlast] = vlast;
                }
                for x in 0..width - 1 {
                    let d = d0 + x;
                    if dl_prefix[d + 1] != dl_prefix[d] {
                        let v = row_slice[x];
                        if PAIR {
                            dl_lanes[d].take_pair(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[d],
                                &mut l_hi[d],
                                &mut l_watch[d],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        } else {
                            dl_lanes[d].take_single(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[d],
                                &mut l_hi[d],
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        }
                    }
                }
            }
        }
    }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined diagonal border triangles keeps scan_cols_and_diags_q compact in L1I"
)]
fn scan_cd_diag_borders_q<const PAIR: bool, const MODE: u8>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    y: usize,
    mid_len: usize,
    limits: FastLaneLimitsQ,
    do_dr: bool,
    do_dl: bool,
    dr_prefix: &[u32],
    dl_prefix: &[u32],
    r_lo: &mut [i16],
    r_hi: &mut [i16],
    r_watch: &mut [u8],
    dr_lanes: &mut [HotLaneQ],
    l_lo: &mut [i16],
    l_hi: &mut [i16],
    l_watch: &mut [u8],
    dl_lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let keep_diag = |d: usize| -> bool {
        match MODE {
            0 => true,
            1 => d % 3 != 2,
            _ => d % 3 == 2,
        }
    };
    let diag_bi = |d: usize| -> usize {
        match MODE {
            1 => diag_to_k2(d),
            2 => d / 3,
            _ => d,
        }
    };
    for t in 0..8 {
        let row_y = y + t;
        let row_plane = row_y * width;
        let prev_plane = (row_y - 1) * width;
        if do_dr {
            let d0 = height - 1 - row_y;
            if keep_diag(d0) {
                let bi = diag_bi(d0);
                let v0 = view.get_q(row_plane);
                r_lo[bi] = v0;
                r_hi[bi] = v0;
            }
            for x in 1..=t {
                let d = d0 + x;
                if !keep_diag(d) {
                    continue;
                }
                let bi = diag_bi(d);
                if dr_prefix[bi + 1] != dr_prefix[bi] {
                    let v = view.get_q(row_plane + x);
                    let pv = view.get_q(prev_plane + x - 1);
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(row_y),
                            v,
                            pv,
                            &mut r_lo[bi],
                            &mut r_hi[bi],
                            &mut r_watch[bi],
                            peer_pool,
                            peer_used,
                            view,
                            row_plane + x,
                            width + 1,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(row_y),
                            v,
                            pv,
                            &mut r_lo[bi],
                            &mut r_hi[bi],
                            view,
                            row_plane + x,
                            width + 1,
                            limits,
                        );
                    }
                }
            }
            for x in (mid_len + 1 + t)..width {
                let d = d0 + x;
                if !keep_diag(d) {
                    continue;
                }
                let bi = diag_bi(d);
                if dr_prefix[bi + 1] != dr_prefix[bi] {
                    let v = view.get_q(row_plane + x);
                    let pv = view.get_q(prev_plane + x - 1);
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(row_y),
                            v,
                            pv,
                            &mut r_lo[bi],
                            &mut r_hi[bi],
                            &mut r_watch[bi],
                            peer_pool,
                            peer_used,
                            view,
                            row_plane + x,
                            width + 1,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(row_y),
                            v,
                            pv,
                            &mut r_lo[bi],
                            &mut r_hi[bi],
                            view,
                            row_plane + x,
                            width + 1,
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = row_y;
            let dlast = d0 + width - 1;
            if keep_diag(dlast) {
                let bi = diag_bi(dlast);
                let vlast = view.get_q(row_plane + width - 1);
                l_lo[bi] = vlast;
                l_hi[bi] = vlast;
            }
            for x in 0..(7 - t) {
                let d = d0 + x;
                if !keep_diag(d) {
                    continue;
                }
                let bi = diag_bi(d);
                if dl_prefix[bi + 1] != dl_prefix[bi] {
                    let v = view.get_q(row_plane + x);
                    let pv = view.get_q(prev_plane + x + 1);
                    if PAIR {
                        dl_lanes[d].take_pair(
                            row_y.min(width - 1 - x),
                            v,
                            pv,
                            &mut l_lo[bi],
                            &mut l_hi[bi],
                            &mut l_watch[bi],
                            peer_pool,
                            peer_used,
                            view,
                            row_plane + x,
                            width - 1,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            row_y.min(width - 1 - x),
                            v,
                            pv,
                            &mut l_lo[bi],
                            &mut l_hi[bi],
                            view,
                            row_plane + x,
                            width - 1,
                            limits,
                        );
                    }
                }
            }
            for x in (width - 1 - t)..(width - 1) {
                let d = d0 + x;
                if !keep_diag(d) {
                    continue;
                }
                let bi = diag_bi(d);
                if dl_prefix[bi + 1] != dl_prefix[bi] {
                    let v = view.get_q(row_plane + x);
                    let pv = view.get_q(prev_plane + x + 1);
                    if PAIR {
                        dl_lanes[d].take_pair(
                            row_y.min(width - 1 - x),
                            v,
                            pv,
                            &mut l_lo[bi],
                            &mut l_hi[bi],
                            &mut l_watch[bi],
                            peer_pool,
                            peer_used,
                            view,
                            row_plane + x,
                            width - 1,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            row_y.min(width - 1 - x),
                            v,
                            pv,
                            &mut l_lo[bi],
                            &mut l_hi[bi],
                            view,
                            row_plane + x,
                            width - 1,
                            limits,
                        );
                    }
                }
            }
        }
    }
}

/// Necessary-condition 2-level alternating plateau streak tracker on L1D-hot `tile_q` (`i16`).
/// Uses 8-wide SSE2 chunk filters (`any_jump == 0` when `streak == 0`, `all_eq_last` when
/// `streak > 0`) to skip >85% of 16-pixel chunks branchlessly, rejecting >99.99% of natural
/// video odd rows (even high-contrast textured rows) with zero extra `plane` reads.
#[inline]
#[expect(
    clippy::needless_bitwise_bool,
    clippy::too_many_lines,
    reason = "8-wide baseline-SSE2 i16 jump / flat-run pre-filters on L1D-hot tile_q"
)]
fn scan_odd_plat_slice_q(
    state: &mut OddPlatState,
    prev_q: i16,
    slice: &[i16],
    init_row: bool,
    c_m1: i16,
    dark_q: i16,
) {
    const MIN_PLAT_STREAK: u8 = 11;
    if state.max_streak >= MIN_PLAT_STREAK || slice.is_empty() {
        return;
    }
    let mut last = if init_row {
        state.other_q = slice[0];
        state.streak = 0;
        slice[0]
    } else if state.streak == 0 {
        prev_q
    } else {
        state.last_q
    };
    let mut other = state.other_q;
    let mut streak = state.streak;
    let mut max_s = state.max_streak;

    let step_scalar =
        |s: &[i16], last: &mut i16, other: &mut i16, streak: &mut u8, max_s: &mut u8| -> bool {
            for &v in s {
                if v == *last {
                    continue;
                }
                if *streak > 0 && v == *other {
                    *streak = streak.saturating_add(1);
                    if *streak > *max_s {
                        *max_s = *streak;
                        if *max_s >= MIN_PLAT_STREAK {
                            return true;
                        }
                    }
                    *other = *last;
                    *last = v;
                } else {
                    let lo = (*last).min(v);
                    let hi = (*last).max(v);
                    if hi.saturating_sub(c_m1) > lo && lo <= dark_q {
                        *other = *last;
                        *last = v;
                        *streak = 1;
                        if *max_s == 0 {
                            *max_s = 1;
                        }
                    } else {
                        *last = v;
                        *streak = 0;
                    }
                }
            }
            false
        };

    let (chunks, rem) = slice.as_chunks::<16>();
    for c in chunks {
        if streak == 0 {
            let lo0 = last.min(c[0]);
            let hi0 = last.max(c[0]);
            let mut any_jump = if (hi0.saturating_sub(c_m1) > lo0) & (lo0 <= dark_q) {
                -1_i16
            } else {
                0_i16
            };
            // Check 15 interior adjacent pairs via two 8-wide SSE2 passes (`0..8` and `7..15`).
            let mut acc = [0_i16; 8];
            for k in 0..8 {
                let a0 = c[k];
                let b0 = c[k + 1];
                let lo = a0.min(b0);
                let hi = a0.max(b0);
                let h0 = (hi.saturating_sub(c_m1) > lo) & (lo <= dark_q);
                let a1 = c[k + 7];
                let b1 = c[k + 8];
                let lo1 = a1.min(b1);
                let hi1 = a1.max(b1);
                let h1 = (hi1.saturating_sub(c_m1) > lo1) & (lo1 <= dark_q);
                acc[k] = if h0 | h1 { -1 } else { 0 };
            }
            for &m in &acc {
                any_jump |= m;
            }
            if any_jump == 0 {
                last = c[15];
                continue;
            }
        } else {
            let mut diff = 0_i16;
            for k in 0..8 {
                diff |= (c[k] ^ last) | (c[k + 8] ^ last);
            }
            if diff == 0 {
                continue;
            }
        }
        if step_scalar(c, &mut last, &mut other, &mut streak, &mut max_s) {
            state.max_streak = max_s;
            return;
        }
    }
    if !rem.is_empty() && step_scalar(rem, &mut last, &mut other, &mut streak, &mut max_s) {
        state.max_streak = max_s;
        return;
    }
    state.last_q = last;
    state.other_q = other;
    state.streak = streak;
    state.max_streak = max_s;
}

#[inline]
fn step_quiet_odd_plat_block_q(
    state: &mut OddPlatState,
    row_q: &[i16],
    rb: &[(i16, i16)],
    bx: usize,
    c_m1: i16,
    dark_q: i16,
) -> bool {
    const MIN_PLAT_STREAK: u8 = 11;
    let x0 = bx * BAND_ROWS;
    let x1 = (x0 + BAND_ROWS).min(row_q.len());
    let (c_lo, c_hi) = rb[bx];
    if state.streak > 0 {
        if c_lo == state.last_q && c_hi == state.last_q {
            return false;
        }
        let a = state.last_q;
        let b = row_q[x0];
        if b != a {
            if b == state.other_q {
                state.streak = state.streak.saturating_add(1);
                if state.streak > state.max_streak {
                    state.max_streak = state.streak;
                    if state.max_streak >= MIN_PLAT_STREAK {
                        return true;
                    }
                }
                state.other_q = a;
                state.last_q = b;
            } else {
                let pl = a.min(b);
                let ph = a.max(b);
                if ph.saturating_sub(c_m1) > pl && pl <= dark_q {
                    state.other_q = a;
                    state.last_q = b;
                    state.streak = 1;
                    if state.max_streak == 0 {
                        state.max_streak = 1;
                    }
                } else {
                    state.last_q = b;
                    state.streak = 0;
                }
            }
        }
        if state.streak > 0
            && !(c_lo == state.last_q && c_hi == state.last_q)
            && (state.last_q < c_lo
                || state.last_q > c_hi
                || row_q[x0 + 1..x1].iter().any(|&v| v != state.last_q))
        {
            state.streak = 0;
        }
        return false;
    }
    let (p_lo, p_hi) = rb[bx - 1];
    let lo = p_lo.min(c_lo);
    let hi = p_hi.max(c_hi);
    if hi.saturating_sub(c_m1) > lo && lo <= dark_q {
        let a = row_q[x0 - 1];
        let b = row_q[x0];
        let pl = a.min(b);
        let ph = a.max(b);
        if ph.saturating_sub(c_m1) > pl && pl <= dark_q {
            state.other_q = a;
            state.last_q = b;
            state.streak = 1;
            if state.max_streak == 0 {
                state.max_streak = 1;
            }
            if !(c_lo == b && c_hi == b) && row_q[x0 + 1..x1].iter().any(|&v| v != b) {
                state.streak = 0;
            }
        }
    }
    false
}

/// Block-skipped 2-level alternating plateau streak filter on a pre-quantized row `row_q`.
///
/// Mathematically identical to running [`scan_odd_plat_slice_q`] across the entire row, while
/// skipping quiet 16-pixel blocks (`!rb_hot[bx]`) with zero `row_q` loads whenever `streak == 0`
/// and the `(bx - 1, bx)` block-envelope boundary cannot jump (or when `streak > 0` and block
/// `bx` is constant equal to `state.last_q`).
pub(super) fn scan_odd_plat_row_q(
    row_q: &[i16],
    rb_q: Option<&[(i16, i16)]>,
    rb_hot: &[u64],
    c_m1: i16,
    dark_q: i16,
) -> bool {
    const MIN_PLAT_STREAK: u8 = 11;
    let width = row_q.len();
    if width <= usize::from(MIN_PLAT_STREAK) {
        return false;
    }
    let Some(rb) = rb_q else {
        let mut state = OddPlatState::default();
        scan_odd_plat_slice_q(&mut state, row_q[0], row_q, true, c_m1, dark_q);
        return state.max_streak >= MIN_PLAT_STREAK;
    };
    let block_cols = rb.len().min(width.div_ceil(BAND_ROWS));
    let mut state = OddPlatState::default();
    let mut bx = 0_usize;
    while bx < block_cols {
        if ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0 {
            let start_bx = bx;
            bx += 1;
            while bx < block_cols && ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0 {
                bx += 1;
            }
            let x0 = start_bx * BAND_ROWS;
            let x1 = (bx * BAND_ROWS).min(width);
            let prev_q = if start_bx == 0 {
                row_q[0]
            } else if state.streak == 0 {
                row_q[x0 - 1]
            } else {
                state.last_q
            };
            scan_odd_plat_slice_q(
                &mut state,
                prev_q,
                &row_q[x0..x1],
                start_bx == 0,
                c_m1,
                dark_q,
            );
            if state.max_streak >= MIN_PLAT_STREAK {
                return true;
            }
            continue;
        }
        // Quiet block `bx`: no interior jump is possible, and `state.other_q` cannot appear
        // after any pixel equal to `state.last_q` inside `[x0..x1)`.
        if bx > 0 && step_quiet_odd_plat_block_q(&mut state, row_q, rb, bx, c_m1, dark_q) {
            return true;
        }
        bx += 1;
    }
    state.max_streak >= MIN_PLAT_STREAK
}

/// Exact 2-level streak update across unquantized blocks `[bx0..bx1)` for odd rows `y+1,3,5,7`.
/// If any block in `bx0..bx1` is hot (`rb_hot == 1`), sets `max_streak = 255` (fallback).
/// Otherwise (`rb_hot == 0` everywhere), no interior jump can happen: a streak can only start or
/// advance at a block boundary `(16*bx - 1, 16*bx)` whose adjacent envelopes cross `change_q`,
/// and an active streak survives a quiet block iff every pixel in that block equals `last_q`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "exact quiet-block plateau streak propagation for 4 odd rows"
)]
fn accum_unquant_odd_plat(
    view: PlaneView<'_>,
    width: usize,
    y: usize,
    rb: &[(i16, i16)],
    rb_hot: &[u64],
    bx0: usize,
    bx1: usize,
    check_left_border: bool,
    c_m1: i16,
    dark_q: i16,
    odd_row_plat: &mut [OddPlatState],
) {
    const MIN_PLAT_STREAK: u8 = 11;
    let bx1 = bx1.min(rb.len());
    for bx in bx0..bx1 {
        if ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0 {
            for t in (1..8).step_by(2) {
                odd_row_plat[y + t].max_streak = 255;
            }
            return;
        }
    }
    let mut any_boundary_pot = false;
    let start_b = if check_left_border && bx0 > 0 {
        bx0
    } else {
        bx0 + 1
    };
    for bx in start_b..bx1 {
        let (p_lo, p_hi) = rb[bx - 1];
        let (c_lo, c_hi) = rb[bx];
        let lo = p_lo.min(c_lo);
        let hi = p_hi.max(c_hi);
        if hi.saturating_sub(c_m1) > lo && lo <= dark_q {
            any_boundary_pot = true;
            break;
        }
    }
    for t in (1..8).step_by(2) {
        let ry = y + t;
        let st = &mut odd_row_plat[ry];
        if st.max_streak >= MIN_PLAT_STREAK {
            continue;
        }
        if st.streak == 0 && !any_boundary_pot {
            continue;
        }
        for bx in bx0..bx1 {
            let x0 = bx * BAND_ROWS;
            let x1 = (x0 + BAND_ROWS).min(width);
            let row_base = ry * width;
            // Step left boundary pixel `x0` if it can jump or if a streak is active.
            let check_left = bx > bx0 || check_left_border;
            if check_left && bx > 0 {
                let (p_lo, p_hi) = rb[bx - 1];
                let (c_lo, c_hi) = rb[bx];
                let lo = p_lo.min(c_lo);
                let hi = p_hi.max(c_hi);
                if st.streak > 0 || (hi.saturating_sub(c_m1) > lo && lo <= dark_q) {
                    let a = if st.streak > 0 {
                        st.last_q
                    } else {
                        view.get_q(row_base + x0 - 1)
                    };
                    let b = view.get_q(row_base + x0);
                    if b != a {
                        if st.streak > 0 && b == st.other_q {
                            st.streak = st.streak.saturating_add(1);
                            if st.streak > st.max_streak {
                                st.max_streak = st.streak;
                                if st.max_streak >= MIN_PLAT_STREAK {
                                    break;
                                }
                            }
                            st.other_q = a;
                            st.last_q = b;
                        } else {
                            let pl = a.min(b);
                            let ph = a.max(b);
                            if ph.saturating_sub(c_m1) > pl && pl <= dark_q {
                                st.other_q = a;
                                st.last_q = b;
                                st.streak = 1;
                                if st.max_streak == 0 {
                                    st.max_streak = 1;
                                }
                            } else {
                                st.last_q = b;
                                st.streak = 0;
                            }
                        }
                    }
                }
            }
            // Inside quiet block `bx` (`rb_hot == 0`): no jump can occur; an active streak
            // survives iff all pixels in `x0..x1` equal `st.last_q`.
            if st.streak > 0 {
                let (b_lo, b_hi) = rb[bx];
                if b_lo == st.last_q && b_hi == st.last_q {
                    continue;
                }
                if st.last_q < b_lo || st.last_q > b_hi {
                    st.streak = 0;
                    continue;
                }
                let start_x = if check_left && bx > 0 { x0 + 1 } else { x0 };
                for x in start_x..x1 {
                    let qv = view.get_q(row_base + x);
                    if qv != st.last_q {
                        st.streak = 0;
                        break;
                    }
                }
            }
        }
    }
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "outlined scalar epilogue (<8 bottom rows) keeps scan_cols_and_diags_q compact in L1I"
)]
fn scan_cd_epilogue_q<const PAIR: bool, const MODE: u8, const ROW_MODE: u8>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    mut y: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    strip_q: &mut [i16],
    rb_q: &mut [(i16, i16)],
    rb_hot: &mut [u64],
    cached_by: &mut usize,
    do_rows: bool,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    row_groups: &[bool],
    col_groups: &[bool],
    dr_prefix: &[u32],
    dl_prefix: &[u32],
    row_lo: &mut [i16],
    row_hi: &mut [i16],
    row_watch: &mut [u8],
    row_lanes: &mut [HotLaneQ],
    odd_row_plat: &mut [OddPlatState],
    c_lo: &mut [i16],
    c_hi: &mut [i16],
    c_watch: &mut [u8],
    col_lanes: &mut [HotLaneQ],
    r_lo: &mut [i16],
    r_hi: &mut [i16],
    r_watch: &mut [u8],
    dr_lanes: &mut [HotLaneQ],
    l_lo: &mut [i16],
    l_hi: &mut [i16],
    l_watch: &mut [u8],
    dl_lanes: &mut [HotLaneQ],
    peer_pool: &mut Vec<PeerLaneQ>,
    peer_used: &mut usize,
) {
    let keep_col = |x: usize| -> bool {
        match MODE {
            0 => true,
            1 => (x & 1) == 0,
            _ => (x & 1) == 1,
        }
    };
    let keep_diag = |d: usize| -> bool {
        match MODE {
            0 => true,
            1 => d % 3 != 2,
            _ => d % 3 == 2,
        }
    };
    if view.plane_q.is_none() && y > 0 && (do_cols || do_dr || do_dl) {
        let ExactLuminance::Plane(plane) = view.oracle else {
            unreachable!();
        };
        quantize_row(&plane[(y - 1) * width..y * width], &mut strip_q[..width]);
    }
    while y < height {
        let need_row =
            ((ROW_MODE == 1) || (ROW_MODE == 2 && (y & 1) == 0) || (ROW_MODE == 3 && (y & 1) == 1))
                && do_rows
                && row_groups[y / BAND_ROWS];
        let need_odd_plat = ROW_MODE == 2
            && view.plane_q.is_none()
            && do_rows
            && (y & 1) == 1
            && row_groups[y / BAND_ROWS];
        if !(do_cols || do_dr || do_dl || need_row) {
            if need_odd_plat {
                odd_row_plat[y] = OddPlatState {
                    max_streak: 255,
                    ..OddPlatState::default()
                };
            }
            y += 1;
            continue;
        }
        let (prev_row, row_slice): (&[i16], &[i16]) = if let Some(pq) = view.plane_q {
            let prev = if y > 0 {
                &pq[(y - 1) * width..y * width]
            } else {
                &pq[..width]
            };
            (prev, &pq[y * width..(y + 1) * width])
        } else {
            let ExactLuminance::Plane(plane) = view.oracle else {
                unreachable!();
            };
            quantize_row(
                &plane[y * width..(y + 1) * width],
                &mut strip_q[width..2 * width],
            );
            let (p, r) = strip_q.split_at(width);
            (p, &r[..width])
        };
        if need_odd_plat {
            odd_row_plat[y] = OddPlatState::default();
            scan_odd_plat_slice_q(
                &mut odd_row_plat[y],
                row_slice[0],
                row_slice,
                true,
                limits.change_m1_i16,
                limits.dark_q,
            );
        }
        if need_row {
            let by = y / BAND_ROWS;
            if *cached_by != by {
                *cached_by = by;
                if let Some(r) = block_ranges {
                    let src = &r[by * block_cols..(by + 1) * block_cols];
                    rb_hot.fill(0);
                    for (bx, &(lo_u, hi_u)) in src.iter().enumerate() {
                        let lo_q = to_q(lo_u);
                        let hi_q = to_q(hi_u);
                        rb_q[bx] = (lo_q, hi_q);
                        if hi_q.wrapping_sub(lo_q).cast_unsigned() >= limits.change_q
                            && lo_q <= limits.dark_q
                        {
                            rb_hot[bx >> 6] |= 1_u64 << (bx & 63);
                        }
                    }
                }
            }
            let row_blocks_q = block_ranges.map(|_| &rb_q[..block_cols]);
            row_lanes[y].reset_if_dirty();
            scan_row_tile_q::<PAIR>(
                view,
                y * width,
                row_slice,
                0,
                row_blocks_q,
                limits,
                &mut row_lo[y],
                &mut row_hi[y],
                &mut row_watch[y],
                &mut row_lanes[y],
                peer_pool,
                peer_used,
            );
        }
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                for x in x0..x1 {
                    if !keep_col(x) {
                        continue;
                    }
                    let ci = if MODE != 0 { x >> 1 } else { x };
                    let v = row_slice[x];
                    if PAIR {
                        col_lanes[x].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut c_lo[ci],
                            &mut c_hi[ci],
                            &mut c_watch[ci],
                            peer_pool,
                            peer_used,
                            view,
                            y * width + x,
                            width,
                            limits,
                        );
                    } else {
                        col_lanes[x].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut c_lo[ci],
                            &mut c_hi[ci],
                            view,
                            y * width + x,
                            width,
                            limits,
                        );
                    }
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if MODE == 2 {
                if d0 % 3 == 2 {
                    let dc = d0 / 3;
                    let v0 = row_slice[0];
                    r_lo[dc] = v0;
                    r_hi[dc] = v0;
                }
                let mut x = 3 - ((d0 + 1) % 3);
                while x < width {
                    let d = d0 + x;
                    let dc = d / 3;
                    if dr_prefix[dc + 1] != dr_prefix[dc] {
                        let v = row_slice[x];
                        if PAIR {
                            dr_lanes[d].take_pair(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[dc],
                                &mut r_hi[dc],
                                &mut r_watch[dc],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        } else {
                            dr_lanes[d].take_single(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[dc],
                                &mut r_hi[dc],
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        }
                    }
                    x += 3;
                }
            } else if MODE == 1 {
                if d0 % 3 != 2 {
                    let dc = diag_to_k2(d0);
                    let v0 = row_slice[0];
                    r_lo[dc] = v0;
                    r_hi[dc] = v0;
                }
                for x in 1..width {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let dc = diag_to_k2(d);
                        if dr_prefix[dc + 1] != dr_prefix[dc] {
                            let v = row_slice[x];
                            if PAIR {
                                dr_lanes[d].take_pair(
                                    x.min(y),
                                    v,
                                    prev_row[x - 1],
                                    &mut r_lo[dc],
                                    &mut r_hi[dc],
                                    &mut r_watch[dc],
                                    peer_pool,
                                    peer_used,
                                    view,
                                    y * width + x,
                                    width + 1,
                                    limits,
                                );
                            } else {
                                dr_lanes[d].take_single(
                                    x.min(y),
                                    v,
                                    prev_row[x - 1],
                                    &mut r_lo[dc],
                                    &mut r_hi[dc],
                                    view,
                                    y * width + x,
                                    width + 1,
                                    limits,
                                );
                            }
                        }
                    }
                }
            } else {
                if keep_diag(d0) {
                    let v0 = row_slice[0];
                    r_lo[d0] = v0;
                    r_hi[d0] = v0;
                }
                for x in 1..width {
                    let d = d0 + x;
                    if dr_prefix[d + 1] != dr_prefix[d] {
                        let v = row_slice[x];
                        if PAIR {
                            dr_lanes[d].take_pair(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[d],
                                &mut r_hi[d],
                                &mut r_watch[d],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        } else {
                            dr_lanes[d].take_single(
                                x.min(y),
                                v,
                                prev_row[x - 1],
                                &mut r_lo[d],
                                &mut r_hi[d],
                                view,
                                y * width + x,
                                width + 1,
                                limits,
                            );
                        }
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if MODE == 2 {
                if dlast % 3 == 2 {
                    let dc = dlast / 3;
                    let vlast = row_slice[width - 1];
                    l_lo[dc] = vlast;
                    l_hi[dc] = vlast;
                }
                let mut x = 2 - (d0 % 3);
                while x + 1 < width {
                    let d = d0 + x;
                    let dc = d / 3;
                    if dl_prefix[dc + 1] != dl_prefix[dc] {
                        let v = row_slice[x];
                        if PAIR {
                            dl_lanes[d].take_pair(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[dc],
                                &mut l_hi[dc],
                                &mut l_watch[dc],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        } else {
                            dl_lanes[d].take_single(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[dc],
                                &mut l_hi[dc],
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        }
                    }
                    x += 3;
                }
            } else if MODE == 1 {
                if dlast % 3 != 2 {
                    let dc = diag_to_k2(dlast);
                    let vlast = row_slice[width - 1];
                    l_lo[dc] = vlast;
                    l_hi[dc] = vlast;
                }
                for x in 0..width - 1 {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let dc = diag_to_k2(d);
                        if dl_prefix[dc + 1] != dl_prefix[dc] {
                            let v = row_slice[x];
                            if PAIR {
                                dl_lanes[d].take_pair(
                                    y.min(width - 1 - x),
                                    v,
                                    prev_row[x + 1],
                                    &mut l_lo[dc],
                                    &mut l_hi[dc],
                                    &mut l_watch[dc],
                                    peer_pool,
                                    peer_used,
                                    view,
                                    y * width + x,
                                    width - 1,
                                    limits,
                                );
                            } else {
                                dl_lanes[d].take_single(
                                    y.min(width - 1 - x),
                                    v,
                                    prev_row[x + 1],
                                    &mut l_lo[dc],
                                    &mut l_hi[dc],
                                    view,
                                    y * width + x,
                                    width - 1,
                                    limits,
                                );
                            }
                        }
                    }
                }
            } else {
                if keep_diag(dlast) {
                    let vlast = row_slice[width - 1];
                    l_lo[dlast] = vlast;
                    l_hi[dlast] = vlast;
                }
                for x in 0..width - 1 {
                    let d = d0 + x;
                    if dl_prefix[d + 1] != dl_prefix[d] {
                        let v = row_slice[x];
                        if PAIR {
                            dl_lanes[d].take_pair(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[d],
                                &mut l_hi[d],
                                &mut l_watch[d],
                                peer_pool,
                                peer_used,
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        } else {
                            dl_lanes[d].take_single(
                                y.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut l_lo[d],
                                &mut l_hi[d],
                                view,
                                y * width + x,
                                width - 1,
                                limits,
                            );
                        }
                    }
                }
            }
        }
        if view.plane_q.is_none() {
            strip_q.copy_within(width..2 * width, 0);
        }
        y += 1;
    }
}

/// Unified horizontally-tiled (1.66 KiB L1D `tile_q`, zero `strip_q` halo, lazy tile quantization)
/// row-major `i16` scanner with 1:1 direct lane indexing for all modes:
/// - `MODE == 0`: Full scan
/// - `MODE == 1`: Sampled Pass 1 (`x % 2 == 0` cols, `d % 3 != 2` diagonals; plus `y % 2 == 0`
///   rows when `FUSED_EVEN_ROWS == true`)
/// - `MODE == 2`: Complement Pass 2 (`x % 2 == 1` cols, `d % 3 == 2` diagonals; preserves Pass 1)
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "unified horizontally-tiled 1.66 KiB L1D row-major i16 scanner for Full/Sampled/Complement"
)]
fn scan_cols_and_diags_q<
    const PAIR: bool,
    const MODE: u8,
    const COL_SAMPLE: u8,
    const DIAG_SAMPLE: u8,
    const ROW_MODE: u8,
>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_rows: bool,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    row_groups: &[bool],
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    preserve_existing: bool,
    scratch: &mut FastRowMajorQ,
) {
    const SUB: usize = 8;
    const SUB_K2: usize = 12;
    const SUB_3: usize = 24;
    const TILE_W: usize = 240; // 15 * BAND_ROWS(16) = 30 * SUB(8) = 20 * SUB_K2(12) = 10 * SUB_3(24); +8 = 248 <= TILE_STRIDE=256 (4.0 KiB L1D)
    const TILE_STRIDE: usize = 256;
    let compact_diag3 = DIAG_SAMPLE == 4;
    let compact_diag_k2 = DIAG_SAMPLE == 2;
    let diag_sub = if compact_diag3 {
        SUB_3
    } else if compact_diag_k2 {
        SUB_K2
    } else {
        SUB
    };
    let keep_col = |x: usize| -> bool {
        match MODE {
            0 => true,
            1 => (x & 1) == 0,
            _ => (x & 1) == 1,
        }
    };
    let keep_diag = |d: usize| -> bool {
        match MODE {
            0 => true,
            1 => d % 3 != 2,
            _ => d % 3 == 2,
        }
    };

    let n_diag = width + height - 1;
    let n_diag_3 = n_diag / 3;
    let n_diag_k2 = diag_to_k2(n_diag);
    let FastRowMajorQ {
        strip_q,
        tile_q,
        row_lo,
        row_hi,
        row_watch,
        row_lanes,
        col_lo,
        col_hi,
        col_watch,
        col_lanes,
        dr_lo,
        dr_hi,
        dr_watch,
        dr_lanes,
        dl_lo,
        dl_hi,
        dl_watch,
        dl_lanes,
        comp_col_lo,
        comp_col_hi,
        comp_col_watch,
        comp_dr_lo,
        comp_dr_hi,
        comp_dr_watch,
        comp_dl_lo,
        comp_dl_hi,
        comp_dl_watch,
        comp_dr_lo_3,
        comp_dr_hi_3,
        comp_dr_watch_3,
        comp_dl_lo_3,
        comp_dl_hi_3,
        comp_dl_watch_3,
        dr_prefix,
        dl_prefix,
        rb_q,
        rb_hot,
        peer_pool,
        peer_used,
        exact_used,
        exact_index,
        odd_row_plat,
        ..
    } = scratch;

    if MODE != 2 && !preserve_existing {
        *peer_used = 0;
        *exact_used = 0;
        exact_index.clear();
    }

    let compact_col2 = MODE != 0;
    let col_first_dx = usize::from(MODE == 2);
    let n_col_2 = if MODE == 1 {
        width.div_ceil(2)
    } else {
        width / 2
    };
    let (c_lo, c_hi, c_watch) = if compact_col2 {
        (&mut *comp_col_lo, &mut *comp_col_hi, &mut *comp_col_watch)
    } else {
        (&mut *col_lo, &mut *col_hi, &mut *col_watch)
    };
    let (r_lo, r_hi, r_watch) = if compact_diag3 {
        (
            &mut *comp_dr_lo_3,
            &mut *comp_dr_hi_3,
            &mut *comp_dr_watch_3,
        )
    } else if compact_diag_k2 || MODE == 2 || preserve_existing {
        (&mut *comp_dr_lo, &mut *comp_dr_hi, &mut *comp_dr_watch)
    } else {
        (&mut *dr_lo, &mut *dr_hi, &mut *dr_watch)
    };
    let (l_lo, l_hi, l_watch) = if compact_diag3 {
        (
            &mut *comp_dl_lo_3,
            &mut *comp_dl_hi_3,
            &mut *comp_dl_watch_3,
        )
    } else if compact_diag_k2 || MODE == 2 || preserve_existing {
        (&mut *comp_dl_lo, &mut *comp_dl_hi, &mut *comp_dl_watch)
    } else {
        (&mut *dl_lo, &mut *dl_hi, &mut *dl_watch)
    };

    let align_end = height.min(8);
    let fused_rows = ROW_MODE != 0 && do_rows;
    let row0_q: &[i16] = if let Some(pq) = view.plane_q {
        &pq[..width]
    } else {
        let ExactLuminance::Plane(plane) = view.oracle else {
            unreachable!();
        };
        strip_q.resize(align_end.max(2) * width, 0);
        if do_cols || do_dr || do_dl || (fused_rows && ROW_MODE != 3 && row_groups[0]) {
            quantize_row(&plane[..width], &mut strip_q[..width]);
        }
        &strip_q[..width]
    };
    if fused_rows {
        row_lo.resize(height, 0);
        row_hi.resize(height, 0);
        row_watch.resize(height, 0);
        if ROW_MODE == 2 && view.plane_q.is_none() {
            odd_row_plat.resize(height, OddPlatState::default());
        }
        if row_lanes.len() < height {
            row_lanes.resize_with(height, HotLaneQ::default);
        }
    }

    if do_cols {
        if col_lanes.len() < width {
            col_lanes.resize_with(width, HotLaneQ::default);
        }
        if compact_col2 {
            c_lo.resize(n_col_2, i16::MIN);
            c_hi.resize(n_col_2, i16::MAX);
            c_lo[..n_col_2].fill(i16::MIN);
            c_hi[..n_col_2].fill(i16::MAX);
            c_watch.resize(n_col_2, 0);
            c_watch[..n_col_2].fill(0);
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS + col_first_dx;
                let x1 = ((bx + 1) * BAND_ROWS).min(width);
                let mut x = x0;
                while x < x1 {
                    let cx = x >> 1;
                    let v = row0_q[x];
                    c_lo[cx] = v;
                    c_hi[cx] = v;
                    col_lanes[x].reset_if_dirty();
                    x += 2;
                }
            }
        } else {
            c_lo.resize(width, i16::MIN);
            c_hi.resize(width, i16::MAX);
            c_watch.resize(width, 0);
            if !preserve_existing {
                c_watch[..width].fill(0);
            }
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                if preserve_existing {
                    c_watch[x0..x1].fill(0);
                }
                for x in x0..x1 {
                    if keep_col(x) {
                        let v = row0_q[x];
                        c_lo[x] = v;
                        c_hi[x] = v;
                        col_lanes[x].reset_if_dirty();
                    }
                }
            }
        }
    }
    if do_dr {
        if dr_lanes.len() < n_diag {
            dr_lanes.resize_with(n_diag, HotLaneQ::default);
        }
        if compact_diag3 {
            r_lo.resize(n_diag_3, i16::MIN);
            r_hi.resize(n_diag_3, i16::MAX);
            r_lo[..n_diag_3].fill(i16::MIN);
            r_hi[..n_diag_3].fill(i16::MAX);
            r_watch.resize(n_diag_3, 0);
            r_watch[..n_diag_3].fill(0);
            dr_prefix.clear();
            dr_prefix.resize(n_diag_3 + 1, 0_u32);
            if !preserve_existing {
                for dc in 0..n_diag_3 {
                    dr_lanes[3 * dc + 2].reset_if_dirty();
                }
            }
            for (gi, &active) in dr_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    let d = if line_index < width {
                        height - 1 + line_index
                    } else {
                        height - 2 - (line_index - width)
                    };
                    if d % 3 == 2 {
                        dr_prefix[d / 3 + 1] = 1;
                        if preserve_existing {
                            dr_lanes[d].reset_if_dirty();
                        }
                    }
                }
            }
            for dc in 0..n_diag_3 {
                dr_prefix[dc + 1] += dr_prefix[dc];
            }
            let d0 = height - 1;
            let mut x = 2 - (d0 % 3);
            while x < width {
                let dc = (d0 + x) / 3;
                let v = row0_q[x];
                r_lo[dc] = v;
                r_hi[dc] = v;
                x += 3;
            }
        } else if compact_diag_k2 {
            r_lo.resize(n_diag_k2, i16::MIN);
            r_hi.resize(n_diag_k2, i16::MAX);
            r_lo[..n_diag_k2].fill(i16::MIN);
            r_hi[..n_diag_k2].fill(i16::MAX);
            r_watch.resize(n_diag_k2, 0);
            r_watch[..n_diag_k2].fill(0);
            dr_prefix.clear();
            dr_prefix.resize(n_diag_k2 + 1, 0_u32);
            if !preserve_existing {
                for dc in 0..n_diag_k2 {
                    dr_lanes[k2_to_diag(dc)].reset_if_dirty();
                }
            }
            for (gi, &active) in dr_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    let d = if line_index < width {
                        height - 1 + line_index
                    } else {
                        height - 2 - (line_index - width)
                    };
                    if d % 3 != 2 {
                        dr_prefix[diag_to_k2(d) + 1] = 1;
                        if preserve_existing {
                            dr_lanes[d].reset_if_dirty();
                        }
                    }
                }
            }
            for dc in 0..n_diag_k2 {
                dr_prefix[dc + 1] += dr_prefix[dc];
            }
            let d0 = height - 1;
            for (x, &v) in row0_q.iter().enumerate() {
                let d = d0 + x;
                if d % 3 != 2 {
                    let dc = diag_to_k2(d);
                    r_lo[dc] = v;
                    r_hi[dc] = v;
                }
            }
        } else {
            r_lo.resize(n_diag, i16::MIN);
            r_hi.resize(n_diag, i16::MAX);
            r_lo[..n_diag].fill(i16::MIN);
            r_hi[..n_diag].fill(i16::MAX);
            r_watch.resize(n_diag, 0);
            r_watch[..n_diag].fill(0);
            dr_prefix.clear();
            dr_prefix.resize(n_diag + 1, 0_u32);
            if !preserve_existing {
                for (d, lane) in dr_lanes[..n_diag].iter_mut().enumerate() {
                    if keep_diag(d) {
                        lane.reset_if_dirty();
                    }
                }
            }
            for (gi, &active) in dr_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    let d = if line_index < width {
                        height - 1 + line_index
                    } else {
                        height - 2 - (line_index - width)
                    };
                    if keep_diag(d) {
                        dr_prefix[d + 1] = 1;
                        if preserve_existing {
                            dr_lanes[d].reset_if_dirty();
                        }
                    }
                }
            }
            for d in 0..n_diag {
                dr_prefix[d + 1] += dr_prefix[d];
            }
            let d0 = height - 1;
            for (x, &v) in row0_q.iter().enumerate() {
                let d = d0 + x;
                if keep_diag(d) {
                    r_lo[d] = v;
                    r_hi[d] = v;
                }
            }
        }
    }
    if do_dl {
        if dl_lanes.len() < n_diag {
            dl_lanes.resize_with(n_diag, HotLaneQ::default);
        }
        if compact_diag3 {
            l_lo.resize(n_diag_3, i16::MIN);
            l_hi.resize(n_diag_3, i16::MAX);
            l_lo[..n_diag_3].fill(i16::MIN);
            l_hi[..n_diag_3].fill(i16::MAX);
            l_watch.resize(n_diag_3, 0);
            l_watch[..n_diag_3].fill(0);
            dl_prefix.clear();
            dl_prefix.resize(n_diag_3 + 1, 0_u32);
            if !preserve_existing {
                for dc in 0..n_diag_3 {
                    dl_lanes[3 * dc + 2].reset_if_dirty();
                }
            }
            for (gi, &active) in dl_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    if line_index % 3 == 2 {
                        dl_prefix[line_index / 3 + 1] = 1;
                        if preserve_existing {
                            dl_lanes[line_index].reset_if_dirty();
                        }
                    }
                }
            }
            for dc in 0..n_diag_3 {
                dl_prefix[dc + 1] += dl_prefix[dc];
            }
            let mut x = 2_usize;
            while x < width {
                let dc = x / 3;
                let v = row0_q[x];
                l_lo[dc] = v;
                l_hi[dc] = v;
                x += 3;
            }
        } else if compact_diag_k2 {
            l_lo.resize(n_diag_k2, i16::MIN);
            l_hi.resize(n_diag_k2, i16::MAX);
            l_lo[..n_diag_k2].fill(i16::MIN);
            l_hi[..n_diag_k2].fill(i16::MAX);
            l_watch.resize(n_diag_k2, 0);
            l_watch[..n_diag_k2].fill(0);
            dl_prefix.clear();
            dl_prefix.resize(n_diag_k2 + 1, 0_u32);
            if !preserve_existing {
                for dc in 0..n_diag_k2 {
                    dl_lanes[k2_to_diag(dc)].reset_if_dirty();
                }
            }
            for (gi, &active) in dl_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    if line_index % 3 != 2 {
                        dl_prefix[diag_to_k2(line_index) + 1] = 1;
                        if preserve_existing {
                            dl_lanes[line_index].reset_if_dirty();
                        }
                    }
                }
            }
            for dc in 0..n_diag_k2 {
                dl_prefix[dc + 1] += dl_prefix[dc];
            }
            for (x, &v) in row0_q.iter().enumerate() {
                if x % 3 != 2 {
                    let dc = diag_to_k2(x);
                    l_lo[dc] = v;
                    l_hi[dc] = v;
                }
            }
        } else {
            l_lo.resize(n_diag, i16::MIN);
            l_hi.resize(n_diag, i16::MAX);
            l_lo[..n_diag].fill(i16::MIN);
            l_hi[..n_diag].fill(i16::MAX);
            l_watch.resize(n_diag, 0);
            l_watch[..n_diag].fill(0);
            dl_prefix.clear();
            dl_prefix.resize(n_diag + 1, 0_u32);
            if !preserve_existing {
                for (d, lane) in dl_lanes[..n_diag].iter_mut().enumerate() {
                    if keep_diag(d) {
                        lane.reset_if_dirty();
                    }
                }
            }
            for (gi, &active) in dl_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    if keep_diag(line_index) {
                        dl_prefix[line_index + 1] = 1;
                        if preserve_existing {
                            dl_lanes[line_index].reset_if_dirty();
                        }
                    }
                }
            }
            for d in 0..n_diag {
                dl_prefix[d + 1] += dl_prefix[d];
            }
            for (x, &v) in row0_q.iter().enumerate() {
                if keep_diag(x) {
                    l_lo[x] = v;
                    l_hi[x] = v;
                }
            }
        }
    }

    let mut cached_by = usize::MAX;
    let hot_words = block_cols.div_ceil(64);
    if block_ranges.is_some() {
        rb_q.resize(block_cols, (0, 0));
        rb_hot.resize(hot_words, 0);
    }
    let prequant_band =
        |by: usize, cached_by: &mut usize, rb_q: &mut [(i16, i16)], rb_hot: &mut [u64]| {
            if *cached_by == by {
                return;
            }
            *cached_by = by;
            if let Some(r) = block_ranges {
                let src = &r[by * block_cols..(by + 1) * block_cols];
                rb_hot.fill(0);
                for (bx, &(lo_u, hi_u)) in src.iter().enumerate() {
                    let lo_q = to_q(lo_u);
                    let hi_q = to_q(hi_u);
                    rb_q[bx] = (lo_q, hi_q);
                    if hi_q.wrapping_sub(lo_q).cast_unsigned() >= limits.change_q
                        && lo_q <= limits.dark_q
                    {
                        rb_hot[bx >> 6] |= 1_u64 << (bx & 63);
                    }
                }
            }
        };

    let row_start: usize = usize::from(ROW_MODE == 3);
    let row_step: usize = if ROW_MODE == 2 || ROW_MODE == 3 { 2 } else { 1 };
    let mut y = 1_usize;
    let need_prologue = do_cols || do_dr || do_dl || (fused_rows && row_groups[0]);
    if need_prologue {
        let prologue_q: &[i16] = if let Some(pq) = view.plane_q {
            &pq[..align_end * width]
        } else {
            let ExactLuminance::Plane(plane) = view.oracle else {
                unreachable!();
            };
            if do_cols || do_dr || do_dl || ROW_MODE == 1 {
                for row in 1..align_end {
                    quantize_row(
                        &plane[row * width..(row + 1) * width],
                        &mut strip_q[row * width..(row + 1) * width],
                    );
                }
            } else if ROW_MODE == 3 {
                for row in (1..align_end).step_by(2) {
                    quantize_row(
                        &plane[row * width..(row + 1) * width],
                        &mut strip_q[row * width..(row + 1) * width],
                    );
                }
            } else {
                for row in (2..align_end).step_by(2) {
                    quantize_row(
                        &plane[row * width..(row + 1) * width],
                        &mut strip_q[row * width..(row + 1) * width],
                    );
                }
            }
            &strip_q[..align_end * width]
        };
        if fused_rows && row_groups[0] {
            prequant_band(0, &mut cached_by, rb_q, rb_hot);
            let row_blocks_0 = block_ranges.map(|_| &rb_q[..block_cols]);
            for ry in (row_start..align_end).step_by(row_step) {
                row_lanes[ry].reset_if_dirty();
                scan_row_tile_q::<PAIR>(
                    view,
                    ry * width,
                    &prologue_q[ry * width..(ry + 1) * width],
                    0,
                    row_blocks_0,
                    limits,
                    &mut row_lo[ry],
                    &mut row_hi[ry],
                    &mut row_watch[ry],
                    &mut row_lanes[ry],
                    peer_pool,
                    peer_used,
                );
            }
            if ROW_MODE == 2 && view.plane_q.is_none() {
                for ry in (1..align_end).step_by(2) {
                    odd_row_plat[ry] = OddPlatState::default();
                    if do_cols || do_dr || do_dl {
                        let row_q = &prologue_q[ry * width..(ry + 1) * width];
                        scan_odd_plat_slice_q(
                            &mut odd_row_plat[ry],
                            row_q[0],
                            row_q,
                            true,
                            limits.change_m1_i16,
                            limits.dark_q,
                        );
                    } else {
                        odd_row_plat[ry].max_streak = 255;
                    }
                }
            }
        }
        if !(do_cols || do_dr || do_dl) {
            y = align_end;
        }
        if y < align_end {
            scan_cd_prologue_q::<PAIR, MODE>(
                view, width, height, align_end, limits, prologue_q, do_cols, do_dr, do_dl,
                col_groups, dr_prefix, dl_prefix, c_lo, c_hi, c_watch, col_lanes, r_lo, r_hi,
                r_watch, dr_lanes, l_lo, l_hi, l_watch, dl_lanes, peer_pool, peer_used,
            );
            y = align_end;
        }
    } else {
        y = align_end;
    }

    if view.plane_q.is_none() && y + 8 <= height && width >= 16 {
        tile_q.resize(8 * TILE_STRIDE, 0);
    }
    while y + 8 <= height && width >= 16 {
        let mid_len = width - 8;
        let d_dr_base = height - 1 - y + 1;
        let d_dl_base = y + 7;
        let by = y / BAND_ROWS;
        prequant_band(by, &mut cached_by, rb_q, rb_hot);
        let row_blocks_q = block_ranges.map(|_| &rb_q[..block_cols]);
        let rows_active_strip = fused_rows && row_groups[by];
        if rows_active_strip {
            for t in (row_start..8).step_by(row_step) {
                row_lanes[y + t].reset_if_dirty();
            }
            if ROW_MODE == 2 && view.plane_q.is_none() {
                for t in (1..8).step_by(2) {
                    odd_row_plat[y + t] = OddPlatState::default();
                }
            }
        }

        // Horizontally tiled 8-row pass: zero-copy on pre-quantized `plane_q`, or 4.0 KiB L1D
        // lazy-quantized `tile_q` when scanning a raw `u32` plane.
        let mut tx = 0_usize;
        while tx < mid_len {
            let t_mid = TILE_W.min(mid_len - tx);
            let t_span = (t_mid + 8).min(width - tx);
            let is_last_tile = tx + t_mid == mid_len;
            let row_seg_len = if is_last_tile { t_span } else { t_mid };

            let bx_start = tx / BAND_ROWS;
            let bx_end = if is_last_tile {
                col_groups.len()
            } else {
                ((tx + t_mid) / BAND_ROWS).min(col_groups.len())
            };
            let r_bx1_tile = ((tx + row_seg_len).div_ceil(BAND_ROWS)).min(block_cols);
            let diag_bx1 = (tx + t_mid + 7) / BAND_ROWS;
            let (
                row_tbmin_q,
                row_tbmax_q,
                diag_tbmin_q,
                diag_tbmax_q,
                diag_tile_can_skip,
                diag_all_hot,
            ) = if let Some(rb) = row_blocks_q {
                let mut r_min = i16::MAX;
                let mut r_max = i16::MIN;
                let mut all_hot = true;
                for bx in bx_start..r_bx1_tile {
                    let (lo_q, hi_q) = rb[bx];
                    r_min = r_min.min(lo_q);
                    r_max = r_max.max(hi_q);
                    all_hot &= ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0;
                }
                let mut d_min = r_min;
                let mut d_max = r_max;
                for bx in r_bx1_tile..=diag_bx1 {
                    let (lo_q, hi_q) = rb[bx];
                    d_min = d_min.min(lo_q);
                    d_max = d_max.max(hi_q);
                    all_hot &= ((rb_hot[bx >> 6] >> (bx & 63)) & 1) != 0;
                }
                let d_hot = d_max.wrapping_sub(d_min).cast_unsigned() >= limits.change_q
                    && d_min <= limits.dark_q;
                (r_min, r_max, d_min, d_max, !d_hot, all_hot)
            } else {
                (i16::MAX, i16::MIN, i16::MAX, i16::MIN, false, true)
            };

            let mut col_todo = 0_u16;
            if do_cols {
                for bx in bx_start..bx_end {
                    if !col_groups[bx] {
                        continue;
                    }
                    let x0 = bx * BAND_ROWS;
                    let x1 = (x0 + BAND_ROWS).min(width);
                    if compact_col2 {
                        let cx0 = bx * (BAND_ROWS / 2);
                        let cx1 = if MODE == 1 { x1.div_ceil(2) } else { x1 >> 1 };
                        if cx0 >= cx1 {
                            continue;
                        }
                        let skip = row_blocks_q.is_some_and(|rb| {
                            if (rb_hot[bx >> 6] >> (bx & 63)) & 1 != 0 {
                                return false;
                            }
                            let (bmin_q, bmax_q) = rb[bx];
                            can_skip_slice_q_preq::<PAIR, true>(
                                bmin_q,
                                bmax_q,
                                &mut c_lo[cx0..cx1],
                                &mut c_hi[cx0..cx1],
                                &c_watch[cx0..cx1],
                                limits,
                            )
                        });
                        if !skip {
                            col_todo |= 1_u16 << (bx - bx_start);
                        }
                    } else {
                        let skip = row_blocks_q.is_some_and(|rb| {
                            if (rb_hot[bx >> 6] >> (bx & 63)) & 1 != 0 {
                                return false;
                            }
                            let (bmin_q, bmax_q) = rb[bx];
                            can_skip_slice_q_preq::<PAIR, false>(
                                bmin_q,
                                bmax_q,
                                &mut c_lo[x0..x1],
                                &mut c_hi[x0..x1],
                                &c_watch[x0..x1],
                                limits,
                            )
                        });
                        if !skip {
                            col_todo |= 1_u16 << (bx - bx_start);
                        }
                    }
                }
            }
            let dr_todo = if do_dr {
                if compact_diag3 {
                    diag_tile_todo_stride3_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dr_base + tx,
                        1,
                        7,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dr_prefix,
                        r_lo,
                        r_hi,
                        r_watch,
                        limits,
                    )
                } else if compact_diag_k2 {
                    diag_tile_todo_keep2_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dr_base + tx,
                        1,
                        7,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dr_prefix,
                        r_lo,
                        r_hi,
                        r_watch,
                        limits,
                    )
                } else {
                    diag_tile_todo_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dr_base + tx,
                        1,
                        7,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dr_prefix,
                        r_lo,
                        r_hi,
                        r_watch,
                        limits,
                    )
                }
            } else {
                0
            };
            let dl_todo = if do_dl {
                if compact_diag3 {
                    diag_tile_todo_stride3_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dl_base + tx,
                        0,
                        6,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dl_prefix,
                        l_lo,
                        l_hi,
                        l_watch,
                        limits,
                    )
                } else if compact_diag_k2 {
                    diag_tile_todo_keep2_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dl_base + tx,
                        0,
                        6,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dl_prefix,
                        l_lo,
                        l_hi,
                        l_watch,
                        limits,
                    )
                } else {
                    diag_tile_todo_q::<PAIR>(
                        tx,
                        t_mid,
                        d_dl_base + tx,
                        0,
                        6,
                        diag_tile_can_skip,
                        diag_all_hot,
                        diag_tbmin_q,
                        diag_tbmax_q,
                        row_blocks_q,
                        rb_hot,
                        dl_prefix,
                        l_lo,
                        l_hi,
                        l_watch,
                        limits,
                    )
                }
            } else {
                0
            };
            let rows_need_tile = if rows_active_strip {
                if tx == 0 || row_blocks_q.is_none() {
                    true
                } else {
                    let tbmin_q = row_tbmin_q;
                    let tbmax_q = row_tbmax_q;
                    let mut need = false;
                    for t in (row_start..8).step_by(row_step) {
                        let ry = y + t;
                        let lo = row_lo[ry];
                        let hi = row_hi[ry];
                        let skip_r = (!PAIR || row_lanes[ry].is_synced())
                            && if lo == i16::MAX {
                                tbmax_q <= hi
                                    && (hi.wrapping_sub(tbmin_q).cast_unsigned() < limits.change_q
                                        || tbmin_q > limits.dark_q)
                            } else if hi == i16::MIN {
                                tbmin_q >= lo
                                    && (tbmax_q.wrapping_sub(lo).cast_unsigned() < limits.change_q
                                        || lo > limits.dark_q)
                            } else {
                                (hi.wrapping_sub(lo).cast_unsigned() < limits.change_q
                                    || lo > limits.dark_q)
                                    && tbmin_q >= lo
                                    && tbmax_q <= hi
                            };
                        if !skip_r {
                            need = true;
                            break;
                        }
                    }
                    need
                }
            } else {
                false
            };

            let cd_todo = u32::from(col_todo) | dr_todo | dl_todo;
            if !rows_need_tile && cd_todo == 0 {
                if ROW_MODE == 2 && view.plane_q.is_none() && rows_active_strip {
                    if let Some(rb) = row_blocks_q {
                        accum_unquant_odd_plat(
                            view,
                            width,
                            y,
                            rb,
                            rb_hot,
                            bx_start,
                            r_bx1_tile,
                            tx > 0,
                            limits.change_m1_i16,
                            limits.dark_q,
                            odd_row_plat,
                        );
                    } else {
                        for t in (1..8).step_by(2) {
                            odd_row_plat[y + t].max_streak = 255;
                        }
                    }
                }
                tx += t_mid;
                continue;
            }
            if cd_todo == 0 {
                for t in (row_start..8).step_by(row_step) {
                    let ry = y + t;
                    let row_q: &[i16] = if let Some(pq) = view.plane_q {
                        &pq[ry * width + tx..][..row_seg_len]
                    } else {
                        let ExactLuminance::Plane(plane) = view.oracle else {
                            unreachable!();
                        };
                        quantize_row(
                            &plane[ry * width + tx..][..row_seg_len],
                            &mut tile_q[t * TILE_STRIDE..][..row_seg_len],
                        );
                        &tile_q[t * TILE_STRIDE..t * TILE_STRIDE + row_seg_len]
                    };
                    scan_row_tile_q::<PAIR>(
                        view,
                        ry * width,
                        row_q,
                        tx,
                        row_blocks_q,
                        limits,
                        &mut row_lo[ry],
                        &mut row_hi[ry],
                        &mut row_watch[ry],
                        &mut row_lanes[ry],
                        peer_pool,
                        peer_used,
                    );
                }
                if ROW_MODE == 2 && view.plane_q.is_none() && rows_active_strip {
                    if let Some(rb) = row_blocks_q {
                        accum_unquant_odd_plat(
                            view,
                            width,
                            y,
                            rb,
                            rb_hot,
                            bx_start,
                            r_bx1_tile,
                            tx > 0,
                            limits.change_m1_i16,
                            limits.dark_q,
                            odd_row_plat,
                        );
                    } else {
                        for t in (1..8).step_by(2) {
                            odd_row_plat[y + t].max_streak = 255;
                        }
                    }
                }
                tx += t_mid;
                continue;
            }
            let (q_start, q_end) = if rows_need_tile {
                (0_usize, t_span)
            } else {
                let mut qs = t_span;
                let mut qe = 0_usize;
                if col_todo != 0 {
                    let lo_b = col_todo.trailing_zeros() as usize;
                    let hi_b = 15 - col_todo.leading_zeros() as usize;
                    qs = qs.min(lo_b * BAND_ROWS);
                    qe = qe.max(((hi_b + 1) * BAND_ROWS).min(t_span));
                }
                if dr_todo != 0 {
                    let lo_s = dr_todo.trailing_zeros() as usize;
                    let hi_s = 31 - dr_todo.leading_zeros() as usize;
                    qs = qs.min(1 + lo_s * diag_sub);
                    qe = qe.max((1 + (hi_s + 1) * diag_sub + 7).min(t_span));
                }
                if dl_todo != 0 {
                    let lo_s = dl_todo.trailing_zeros() as usize;
                    let hi_s = 31 - dl_todo.leading_zeros() as usize;
                    qs = qs.min(lo_s * diag_sub);
                    qe = qe.max((7 + (hi_s + 1) * diag_sub).min(t_span));
                }
                let qs = qs & !7;
                let qe = t_span.min((qe + 7) & !7);
                (qs, qe)
            };
            if view.plane_q.is_none() {
                let ExactLuminance::Plane(plane) = view.oracle else {
                    unreachable!();
                };
                let q_len = q_end.saturating_sub(q_start);
                for t in 0..8 {
                    quantize_row(
                        &plane[(y + t) * width + tx + q_start..][..q_len],
                        &mut tile_q[t * TILE_STRIDE + q_start..][..q_len],
                    );
                }
            }
            if ROW_MODE == 2 && view.plane_q.is_none() && rows_active_strip {
                let cover_end = q_end.min(row_seg_len);
                if q_start == 0 && cover_end == row_seg_len {
                    for t in (1..8).step_by(2) {
                        let ry = y + t;
                        if odd_row_plat[ry].max_streak < 11 {
                            let seg = &tile_q[t * TILE_STRIDE..t * TILE_STRIDE + row_seg_len];
                            let prev_q = if tx > 0 && odd_row_plat[ry].streak == 0 {
                                view.get_q(ry * width + tx - 1)
                            } else {
                                seg[0]
                            };
                            scan_odd_plat_slice_q(
                                &mut odd_row_plat[ry],
                                prev_q,
                                seg,
                                tx == 0,
                                limits.change_m1_i16,
                                limits.dark_q,
                            );
                        }
                    }
                } else if let Some(rb) = row_blocks_q {
                    if q_start > 0 {
                        accum_unquant_odd_plat(
                            view,
                            width,
                            y,
                            rb,
                            rb_hot,
                            bx_start,
                            bx_start + q_start.div_ceil(BAND_ROWS),
                            tx > 0,
                            limits.change_m1_i16,
                            limits.dark_q,
                            odd_row_plat,
                        );
                    }
                    if q_start < cover_end {
                        for t in (1..8).step_by(2) {
                            let ry = y + t;
                            if odd_row_plat[ry].max_streak < 11 {
                                let seg =
                                    &tile_q[t * TILE_STRIDE + q_start..t * TILE_STRIDE + cover_end];
                                let prev_q = if tx + q_start > 0 && odd_row_plat[ry].streak == 0 {
                                    view.get_q(ry * width + tx + q_start - 1)
                                } else {
                                    seg[0]
                                };
                                scan_odd_plat_slice_q(
                                    &mut odd_row_plat[ry],
                                    prev_q,
                                    seg,
                                    tx + q_start == 0,
                                    limits.change_m1_i16,
                                    limits.dark_q,
                                );
                            }
                        }
                    }
                    if cover_end < row_seg_len {
                        accum_unquant_odd_plat(
                            view,
                            width,
                            y,
                            rb,
                            rb_hot,
                            bx_start + cover_end / BAND_ROWS,
                            r_bx1_tile,
                            (cover_end % BAND_ROWS == 0) && (cover_end > 0 || tx > 0),
                            limits.change_m1_i16,
                            limits.dark_q,
                            odd_row_plat,
                        );
                    }
                } else {
                    for t in (1..8).step_by(2) {
                        odd_row_plat[y + t].max_streak = 255;
                    }
                }
            }
            if rows_need_tile {
                for t in (row_start..8).step_by(row_step) {
                    let ry = y + t;
                    let row_q = if let Some(pq) = view.plane_q {
                        &pq[ry * width + tx..][..row_seg_len]
                    } else {
                        &tile_q[t * TILE_STRIDE..t * TILE_STRIDE + row_seg_len]
                    };
                    scan_row_tile_q::<PAIR>(
                        view,
                        ry * width,
                        row_q,
                        tx,
                        row_blocks_q,
                        limits,
                        &mut row_lo[ry],
                        &mut row_hi[ry],
                        &mut row_watch[ry],
                        &mut row_lanes[ry],
                        peer_pool,
                        peer_used,
                    );
                }
            }
            if col_todo != 0 {
                let mut m = col_todo;
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    let run = (m >> bit).trailing_ones() as usize;
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "col_todo is u16 so bit + run <= 16"
                    )]
                    let clear_bits = (((1_u32 << run) - 1) << bit) as u16;
                    m &= !clear_bits;
                    let bx0 = bx_start + bit;
                    let x0 = bx0 * BAND_ROWS;
                    let x1 = ((bx0 + run) * BAND_ROWS).min(width);
                    let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                        if let Some(pq) = view.plane_q {
                            (pq, y * width + x0, width)
                        } else {
                            (tile_q.as_slice(), x0 - tx, TILE_STRIDE)
                        };
                    if compact_col2 {
                        let cx0 = bx0 * (BAND_ROWS / 2);
                        let cx1 = if MODE == 1 { x1.div_ceil(2) } else { x1 >> 1 };
                        if cx0 < cx1 {
                            scan_col_step8_stride2_q::<PAIR>(
                                view,
                                y * width + x0,
                                width,
                                src_q,
                                s_base,
                                s_stride,
                                col_first_dx,
                                cx1 - cx0,
                                &mut c_lo[cx0..cx1],
                                &mut c_hi[cx0..cx1],
                                &mut c_watch[cx0..cx1],
                                &mut col_lanes[x0..x1],
                                peer_pool,
                                peer_used,
                                limits,
                                y,
                            );
                        }
                    } else {
                        scan_row_slice_step8_masked_q::<PAIR, COL_SAMPLE>(
                            view,
                            y * width + x0,
                            width,
                            src_q,
                            s_base,
                            s_stride,
                            x1 - x0,
                            &mut c_lo[x0..x1],
                            &mut c_hi[x0..x1],
                            &mut c_watch[x0..x1],
                            &mut col_lanes[x0..x1],
                            peer_pool,
                            peer_used,
                            limits,
                            y,
                            0,
                            y,
                            0,
                        );
                    }
                }
            }
            if dr_todo != 0 {
                let mut m = dr_todo;
                while m != 0 {
                    let s_idx = m.trailing_zeros() as usize;
                    let run = (m >> s_idx).trailing_ones() as usize;
                    let clear_mask = if run >= 32 {
                        u32::MAX
                    } else {
                        ((1_u32 << run) - 1) << s_idx
                    };
                    m &= !clear_mask;
                    let local_off = s_idx * diag_sub;
                    let slen = (run * diag_sub).min(t_mid - local_off);
                    let sub_off = tx + local_off;
                    let d0 = d_dr_base + sub_off;
                    if compact_diag3 {
                        let dc0 = d0 / 3;
                        let dc1 = (d0 + slen) / 3;
                        if dc0 < dc1 {
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 1 + sub_off, width + 1)
                                } else {
                                    (tile_q.as_slice(), 1 + local_off, TILE_STRIDE + 1)
                                };
                            scan_diag_step8_stride3_q::<PAIR>(
                                view,
                                y * width + 1 + sub_off,
                                width + 1,
                                src_q,
                                s_base,
                                s_stride,
                                d0 % 3,
                                dc1 - dc0,
                                &mut r_lo[dc0..dc1],
                                &mut r_hi[dc0..dc1],
                                &mut r_watch[dc0..dc1],
                                &mut dr_lanes[d0..d0 + slen],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 1,
                                1,
                                y,
                            );
                        }
                        continue;
                    }
                    if compact_diag_k2 {
                        let dc0 = diag_to_k2(d0);
                        let dc1 = diag_to_k2(d0 + slen);
                        if dc0 < dc1 {
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 1 + sub_off, width + 1)
                                } else {
                                    (tile_q.as_slice(), 1 + local_off, TILE_STRIDE + 1)
                                };
                            scan_diag_step8_keep2_q::<PAIR>(
                                view,
                                y * width + 1 + sub_off,
                                width + 1,
                                src_q,
                                s_base,
                                s_stride,
                                d0 % 3,
                                dc1 - dc0,
                                &mut r_lo[dc0..dc1],
                                &mut r_hi[dc0..dc1],
                                &mut r_watch[dc0..dc1],
                                &mut dr_lanes[d0..d0 + slen],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 1,
                                1,
                                y,
                            );
                        }
                        continue;
                    }
                    let active_in_run = (dr_prefix[d0 + slen] - dr_prefix[d0]) as usize;
                    if !preserve_existing || active_in_run == slen {
                        let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                            if let Some(pq) = view.plane_q {
                                (pq, y * width + 1 + sub_off, width + 1)
                            } else {
                                (tile_q.as_slice(), 1 + local_off, TILE_STRIDE + 1)
                            };
                        scan_row_slice_step8_masked_q::<PAIR, DIAG_SAMPLE>(
                            view,
                            y * width + 1 + sub_off,
                            width + 1,
                            src_q,
                            s_base,
                            s_stride,
                            slen,
                            &mut r_lo[d0..d0 + slen],
                            &mut r_hi[d0..d0 + slen],
                            &mut r_watch[d0..d0 + slen],
                            &mut dr_lanes[d0..d0 + slen],
                            peer_pool,
                            peer_used,
                            limits,
                            sub_off + 1,
                            1,
                            y,
                            d0 % 3,
                        );
                    } else {
                        let mut delta = 0_usize;
                        while delta < slen {
                            while delta < slen && dr_prefix[d0 + delta + 1] == dr_prefix[d0 + delta]
                            {
                                delta += 1;
                            }
                            if delta >= slen {
                                break;
                            }
                            let start_d = delta;
                            while delta < slen && dr_prefix[d0 + delta + 1] != dr_prefix[d0 + delta]
                            {
                                delta += 1;
                            }
                            let sub_len = delta - start_d;
                            let d_sub = d0 + start_d;
                            let sub_off_s = sub_off + start_d;
                            let local_off_s = local_off + start_d;
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 1 + sub_off_s, width + 1)
                                } else {
                                    (tile_q.as_slice(), 1 + local_off_s, TILE_STRIDE + 1)
                                };
                            scan_row_slice_step8_masked_q::<PAIR, DIAG_SAMPLE>(
                                view,
                                y * width + 1 + sub_off_s,
                                width + 1,
                                src_q,
                                s_base,
                                s_stride,
                                sub_len,
                                &mut r_lo[d_sub..d_sub + sub_len],
                                &mut r_hi[d_sub..d_sub + sub_len],
                                &mut r_watch[d_sub..d_sub + sub_len],
                                &mut dr_lanes[d_sub..d_sub + sub_len],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off_s + 1,
                                1,
                                y,
                                d_sub % 3,
                            );
                        }
                    }
                }
            }
            if dl_todo != 0 {
                let mut m = dl_todo;
                while m != 0 {
                    let s_idx = m.trailing_zeros() as usize;
                    let run = (m >> s_idx).trailing_ones() as usize;
                    let clear_mask = if run >= 32 {
                        u32::MAX
                    } else {
                        ((1_u32 << run) - 1) << s_idx
                    };
                    m &= !clear_mask;
                    let local_off = s_idx * diag_sub;
                    let slen = (run * diag_sub).min(t_mid - local_off);
                    let sub_off = tx + local_off;
                    let d0 = d_dl_base + sub_off;
                    if compact_diag3 {
                        let dc0 = d0 / 3;
                        let dc1 = (d0 + slen) / 3;
                        if dc0 < dc1 {
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 7 + sub_off, width - 1)
                                } else {
                                    (tile_q.as_slice(), 7 + local_off, TILE_STRIDE - 1)
                                };
                            scan_diag_step8_stride3_q::<PAIR>(
                                view,
                                y * width + 7 + sub_off,
                                width - 1,
                                src_q,
                                s_base,
                                s_stride,
                                d0 % 3,
                                dc1 - dc0,
                                &mut l_lo[dc0..dc1],
                                &mut l_hi[dc0..dc1],
                                &mut l_watch[dc0..dc1],
                                &mut dl_lanes[d0..d0 + slen],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 8 - sub_off,
                                2,
                                y,
                            );
                        }
                        continue;
                    }
                    if compact_diag_k2 {
                        let dc0 = diag_to_k2(d0);
                        let dc1 = diag_to_k2(d0 + slen);
                        if dc0 < dc1 {
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 7 + sub_off, width - 1)
                                } else {
                                    (tile_q.as_slice(), 7 + local_off, TILE_STRIDE - 1)
                                };
                            scan_diag_step8_keep2_q::<PAIR>(
                                view,
                                y * width + 7 + sub_off,
                                width - 1,
                                src_q,
                                s_base,
                                s_stride,
                                d0 % 3,
                                dc1 - dc0,
                                &mut l_lo[dc0..dc1],
                                &mut l_hi[dc0..dc1],
                                &mut l_watch[dc0..dc1],
                                &mut dl_lanes[d0..d0 + slen],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 8 - sub_off,
                                2,
                                y,
                            );
                        }
                        continue;
                    }
                    let active_in_run = (dl_prefix[d0 + slen] - dl_prefix[d0]) as usize;
                    if !preserve_existing || active_in_run == slen {
                        let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                            if let Some(pq) = view.plane_q {
                                (pq, y * width + 7 + sub_off, width - 1)
                            } else {
                                (tile_q.as_slice(), 7 + local_off, TILE_STRIDE - 1)
                            };
                        scan_row_slice_step8_masked_q::<PAIR, DIAG_SAMPLE>(
                            view,
                            y * width + 7 + sub_off,
                            width - 1,
                            src_q,
                            s_base,
                            s_stride,
                            slen,
                            &mut l_lo[d0..d0 + slen],
                            &mut l_hi[d0..d0 + slen],
                            &mut l_watch[d0..d0 + slen],
                            &mut dl_lanes[d0..d0 + slen],
                            peer_pool,
                            peer_used,
                            limits,
                            width - 8 - sub_off,
                            2,
                            y,
                            d0 % 3,
                        );
                    } else {
                        let mut delta = 0_usize;
                        while delta < slen {
                            while delta < slen && dl_prefix[d0 + delta + 1] == dl_prefix[d0 + delta]
                            {
                                delta += 1;
                            }
                            if delta >= slen {
                                break;
                            }
                            let start_d = delta;
                            while delta < slen && dl_prefix[d0 + delta + 1] != dl_prefix[d0 + delta]
                            {
                                delta += 1;
                            }
                            let sub_len = delta - start_d;
                            let d_sub = d0 + start_d;
                            let sub_off_s = sub_off + start_d;
                            let local_off_s = local_off + start_d;
                            let (src_q, s_base, s_stride): (&[i16], usize, usize) =
                                if let Some(pq) = view.plane_q {
                                    (pq, y * width + 7 + sub_off_s, width - 1)
                                } else {
                                    (tile_q.as_slice(), 7 + local_off_s, TILE_STRIDE - 1)
                                };
                            scan_row_slice_step8_masked_q::<PAIR, DIAG_SAMPLE>(
                                view,
                                y * width + 7 + sub_off_s,
                                width - 1,
                                src_q,
                                s_base,
                                s_stride,
                                sub_len,
                                &mut l_lo[d_sub..d_sub + sub_len],
                                &mut l_hi[d_sub..d_sub + sub_len],
                                &mut l_watch[d_sub..d_sub + sub_len],
                                &mut dl_lanes[d_sub..d_sub + sub_len],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 8 - sub_off_s,
                                2,
                                y,
                                d_sub % 3,
                            );
                        }
                    }
                }
            }
            tx += t_mid;
        }

        if do_dr || do_dl {
            scan_cd_diag_borders_q::<PAIR, MODE>(
                view, width, height, y, mid_len, limits, do_dr, do_dl, dr_prefix, dl_prefix, r_lo,
                r_hi, r_watch, dr_lanes, l_lo, l_hi, l_watch, dl_lanes, peer_pool, peer_used,
            );
        }
        y += 8;
    }

    if y < height {
        scan_cd_epilogue_q::<PAIR, MODE, ROW_MODE>(
            view,
            width,
            height,
            y,
            limits,
            block_ranges,
            block_cols,
            strip_q,
            rb_q,
            rb_hot,
            &mut cached_by,
            do_rows,
            do_cols,
            do_dr,
            do_dl,
            row_groups,
            col_groups,
            dr_prefix,
            dl_prefix,
            row_lo,
            row_hi,
            row_watch,
            row_lanes,
            odd_row_plat,
            c_lo,
            c_hi,
            c_watch,
            col_lanes,
            r_lo,
            r_hi,
            r_watch,
            dr_lanes,
            l_lo,
            l_hi,
            l_watch,
            dl_lanes,
            peer_pool,
            peer_used,
        );
    }

    if compact_col2 && do_cols {
        col_lo.resize(width, 0);
        col_hi.resize(width, 0);
        if preserve_existing {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS + col_first_dx;
                let x1 = ((bx + 1) * BAND_ROWS).min(width);
                let mut x = x0;
                while x < x1 {
                    let cx = x >> 1;
                    col_lo[x] = comp_col_lo[cx];
                    col_hi[x] = comp_col_hi[cx];
                    x += 2;
                }
            }
        } else {
            for cx in 0..n_col_2 {
                let x = (cx << 1) + col_first_dx;
                col_lo[x] = comp_col_lo[cx];
                col_hi[x] = comp_col_hi[cx];
            }
        }
    }
    if compact_diag_k2 {
        if do_dr {
            dr_lo.resize(n_diag, 0);
            dr_hi.resize(n_diag, 0);
            for dc in 0..n_diag_k2 {
                let d = k2_to_diag(dc);
                dr_lo[d] = comp_dr_lo[dc];
                dr_hi[d] = comp_dr_hi[dc];
            }
        }
        if do_dl {
            dl_lo.resize(n_diag, 0);
            dl_hi.resize(n_diag, 0);
            for dc in 0..n_diag_k2 {
                let d = k2_to_diag(dc);
                dl_lo[d] = comp_dl_lo[dc];
                dl_hi[d] = comp_dl_hi[dc];
            }
        }
    } else if MODE == 2 {
        if compact_diag3 {
            if do_dr {
                dr_lo.resize(n_diag, 0);
                dr_hi.resize(n_diag, 0);
                for dc in 0..n_diag_3 {
                    let d = 3 * dc + 2;
                    dr_lo[d] = comp_dr_lo_3[dc];
                    dr_hi[d] = comp_dr_hi_3[dc];
                }
            }
            if do_dl {
                dl_lo.resize(n_diag, 0);
                dl_hi.resize(n_diag, 0);
                for dc in 0..n_diag_3 {
                    let d = 3 * dc + 2;
                    dl_lo[d] = comp_dl_lo_3[dc];
                    dl_hi[d] = comp_dl_hi_3[dc];
                }
            }
        } else {
            if do_dr {
                dr_lo.resize(n_diag, 0);
                dr_hi.resize(n_diag, 0);
                let mut d = 2_usize;
                while d < n_diag {
                    dr_lo[d] = comp_dr_lo[d];
                    dr_hi[d] = comp_dr_hi[d];
                    d += 3;
                }
            }
            if do_dl {
                dl_lo.resize(n_diag, 0);
                dl_hi.resize(n_diag, 0);
                let mut d = 2_usize;
                while d < n_diag {
                    dl_lo[d] = comp_dl_lo[d];
                    dl_hi[d] = comp_dl_hi[d];
                    d += 3;
                }
            }
        }
    } else if preserve_existing {
        if do_dr {
            dr_lo.resize(n_diag, 0);
            dr_hi.resize(n_diag, 0);
            for (gi, &active) in dr_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    let d = if line_index < width {
                        height - 1 + line_index
                    } else {
                        height - 2 - (line_index - width)
                    };
                    if keep_diag(d) {
                        dr_lo[d] = comp_dr_lo[d];
                        dr_hi[d] = comp_dr_hi[d];
                    }
                }
            }
        }
        if do_dl {
            dl_lo.resize(n_diag, 0);
            dl_hi.resize(n_diag, 0);
            for (gi, &active) in dl_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let start = gi * BAND_ROWS;
                let end = (start + BAND_ROWS).min(n_diag);
                for line_index in start..end {
                    if keep_diag(line_index) {
                        dl_lo[line_index] = comp_dl_lo[line_index];
                        dl_hi[line_index] = comp_dl_hi[line_index];
                    }
                }
            }
        }
    }
}

/// Full row-major L1D-strip `i16` scanner (used by `frame_map_cached` and non-sampled `covered_union`).
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "thin wrapper dispatching MODE=0"
)]
pub(super) fn scan_cols_and_diags_row_major_q<const PAIR: bool>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    preserve_existing: bool,
    scratch: &mut FastRowMajorQ,
) {
    scan_cols_and_diags_q::<PAIR, 0, 0, 0, 0>(
        view,
        width,
        height,
        limits,
        block_ranges,
        block_cols,
        false,
        do_cols,
        do_dr,
        do_dl,
        &[],
        col_groups,
        dr_groups,
        dl_groups,
        preserve_existing,
        scratch,
    );
}

/// Single-pass fused full all-4 L1D-strip `i16` scanner (ALL rows + cols + DR + DL).
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "thin wrapper dispatching MODE=0 fused all-4"
)]
pub(super) fn scan_all4_full_q<const PAIR: bool>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_rows: bool,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    row_groups: &[bool],
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    preserve_existing: bool,
    scratch: &mut FastRowMajorQ,
) {
    scan_cols_and_diags_q::<PAIR, 0, 0, 0, 1>(
        view,
        width,
        height,
        limits,
        block_ranges,
        block_cols,
        do_rows,
        do_cols,
        do_dr,
        do_dl,
        row_groups,
        col_groups,
        dr_groups,
        dl_groups,
        preserve_existing,
        scratch,
    );
}

/// Single-pass fused sampled L1D-strip `i16` scanner (`y % 2 == 0` rows, `x % 2 == 0` cols,
/// `d % 3 != 2` diagonals).
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "thin wrapper dispatching MODE=1 fused all-4"
)]
pub(super) fn scan_all4_sampled_q<const PAIR: bool>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_rows: bool,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    row_groups: &[bool],
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    scratch: &mut FastRowMajorQ,
) {
    scan_cols_and_diags_q::<PAIR, 1, 1, 2, 2>(
        view,
        width,
        height,
        limits,
        block_ranges,
        block_cols,
        do_rows,
        do_cols,
        do_dr,
        do_dl,
        row_groups,
        col_groups,
        dr_groups,
        dl_groups,
        false,
        scratch,
    );
}

/// Complement L1D-strip `i16` scanner (`y % 2 == 1` odd rows, `x % 2 == 1` cols,
/// `d % 3 == 2` diagonals). Preserves even rows (`y % 2 == 0`) from the sampled pass.
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "thin wrapper dispatching MODE=2 ROW_MODE=3"
)]
pub(super) fn scan_cols_and_diags_complement_q<const PAIR: bool>(
    view: PlaneView<'_>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_rows: bool,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    row_groups: &[bool],
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    scratch: &mut FastRowMajorQ,
) {
    scan_cols_and_diags_q::<PAIR, 2, 3, 4, 3>(
        view,
        width,
        height,
        limits,
        block_ranges,
        block_cols,
        do_rows,
        do_cols,
        do_dr,
        do_dl,
        row_groups,
        col_groups,
        dr_groups,
        dl_groups,
        false,
        scratch,
    );
}

/// Dispatches `frame_map_cached` directly on `EdgeQ` (ZERO rescan for `!ambig`!), falling back
/// to `rescan_line_exact_u32` ONLY for the rare `< 0.5%` of lines where `ambig == true`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "dispatches EdgeQ or ambig exact fallback to compact-chain writer"
)]
pub(super) fn probe_q_and_write_compact_chains(
    edges_q: &mut Vec<EdgeQ>,
    ambig: bool,
    bounds_q: (i16, i16),
    view: PlaneView<'_>,
    base: usize,
    stride: usize,
    len: usize,
    change: i32,
    dark: i32,
    limits: ChainLimits,
    weak_least: u8,
    least: u8,
    mut mode: CompactWriteMode<'_>,
    exact_scratch: &mut Vec<FastEdge>,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
    recorder: Option<&mut StrongRunRecorder<'_>>,
) -> Option<(usize, usize)> {
    if !ambig {
        return probe_and_write_compact_chains_q_impl(
            edges_q, view, base, stride, len, bounds_q, limits, weak_least, least, mode, target,
            out_base, out_step, recorder,
        );
    }
    if let Some(rec) = recorder {
        rec.overflow = true;
    }
    let mut line_buf = Vec::new();
    let mut rgb_buf = Vec::new();
    let (ex_plane, ex_base, ex_stride) =
        view.oracle
            .line_slice(base, stride, len, &mut line_buf, &mut rgb_buf);
    let exact_bounds = rescan_line_exact_u32(
        ex_plane,
        ex_base,
        ex_stride,
        len,
        change,
        dark,
        exact_scratch,
    );
    let active_least = match mode {
        CompactWriteMode::StrongOnly { .. } | CompactWriteMode::StrongOnlyNoMask => least,
        CompactWriteMode::All
        | CompactWriteMode::AllWithFineMask { .. }
        | CompactWriteMode::StrongPlusWeakMasked { .. }
        | CompactWriteMode::WeakMasked { .. } => weak_least,
    };
    let hit = super::scan_fast::probe_and_write_compact_chains_fast(
        exact_scratch,
        ex_plane,
        ex_base,
        ex_stride,
        len,
        exact_bounds,
        limits,
        active_least,
        least,
        target,
        out_base,
        out_step,
    );
    if hit
        && let CompactWriteMode::StrongOnly {
            min_fine_period,
            tile_side,
            tile_cols,
            dir,
            line_row,
            line_col,
            fine_tile_mask,
            any_fine,
        }
        | CompactWriteMode::AllWithFineMask {
            min_fine_period,
            tile_side,
            tile_cols,
            dir,
            line_row,
            line_col,
            fine_tile_mask,
            any_fine,
        } = &mut mode
    {
        let mut p = out_base;
        for pos in 0..len {
            let v = target[p];
            if v >= 32768 && (v & 0x3fff) >= *min_fine_period {
                **any_fine = true;
                mark_fine_tiles_segment(
                    pos,
                    pos + 1,
                    *dir,
                    *line_row,
                    *line_col,
                    *tile_side,
                    *tile_cols,
                    fine_tile_mask,
                );
            }
            p += out_step;
        }
    }
    (hit && len > 0).then_some((0, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::{BAND_ROWS, Bands};
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use crate::pattern::band::Band;
    use crate::pattern::detector::{
        PreScanScratch, PreScanned, pre_scan_bound_pair, pre_scan_bound_single, witness_frame,
    };
    use crate::pattern::scan::{ChainLimits, Direction};
    use crate::photometry::{LUMINANCE_UNITS_PER_CD_M2, Photometer, PhotometricModel};
    use crate::rule_set::CriticalDifference;
    use crate::viewing_condition::ViewingCondition;

    #[expect(clippy::too_many_arguments, reason = "test frame builder helper")]
    fn make_ycbcr8_frame(
        width: usize,
        height: usize,
        subsampling: ChromaSubsampling,
        matrix: Matrix,
        range: Range,
        y: Vec<u8>,
        cb: Vec<u8>,
        cr: Vec<u8>,
    ) -> Arc<Frame> {
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix,
                range,
            },
            field_order: FieldOrder::Progressive,
        };
        let ts = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 30).unwrap(),
        };
        Arc::new(
            Frame::new(
                format,
                ts,
                Pixels::PlanarYCbCr8 {
                    subsampling,
                    y,
                    cb,
                    cr,
                },
            )
            .unwrap(),
        )
    }

    fn compute_blocks_and_range(
        lum: &[u32],
        width: usize,
        height: usize,
    ) -> (Vec<(u32, u32)>, (u32, u32)) {
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut blocks = vec![(u32::MAX, 0_u32); block_rows * block_cols];
        let mut lo = u32::MAX;
        let mut hi = 0_u32;
        for y in 0..height {
            let by = y / BAND_ROWS;
            for x in 0..width {
                let v = lum[y * width + x];
                lo = lo.min(v);
                hi = hi.max(v);
                let b = &mut blocks[by * block_cols + x / BAND_ROWS];
                b.0 = b.0.min(v);
                b.1 = b.1.max(v);
            }
        }
        (blocks, (lo, hi))
    }

    #[expect(
        clippy::similar_names,
        reason = "paired pattern bindings compare quantized vs exact PreScanned fields"
    )]
    fn assert_prescanned_eq(a: &PreScanned, b: &PreScanned, label: &str) {
        match (a, b) {
            (PreScanned::Empty, PreScanned::Empty) => {}
            (
                PreScanned::UnderCovered { present: ma, .. },
                PreScanned::UnderCovered { present: mb, .. },
            ) => {
                assert_eq!(ma, mb, "{label}: UnderCovered mismatch");
            }
            (PreScanned::MappedZero(da), PreScanned::MappedZero(db)) => {
                assert_eq!(da, db, "{label}: MappedZero mismatch");
            }
            (
                PreScanned::UnderMapped {
                    dropped: da,
                    presence: pa,
                },
                PreScanned::UnderMapped {
                    dropped: db,
                    presence: pb,
                },
            ) => {
                assert_eq!(da, db, "{label}: UnderMapped dropped mismatch");
                assert_eq!(
                    pa.as_slice(),
                    pb.as_slice(),
                    "{label}: UnderMapped presence mismatch"
                );
            }
            (
                PreScanned::LargePresence {
                    dropped: da,
                    mapped: ma,
                    presence: pa,
                },
                PreScanned::LargePresence {
                    dropped: db,
                    mapped: mb,
                    presence: pb,
                },
            ) => {
                assert_eq!(da, db, "{label}: LargePresence dropped mismatch");
                assert_eq!(ma, mb, "{label}: LargePresence mapped mismatch");
                assert_eq!(
                    pa.as_slice(),
                    pb.as_slice(),
                    "{label}: LargePresence presence mismatch"
                );
            }
            (
                PreScanned::OverMapped {
                    dropped: da,
                    mapped: ma,
                    map: mapa,
                    roles: ra,
                    active_rows: ara,
                    active_cols: aca,
                    needs_cross_check: nca,
                },
                PreScanned::OverMapped {
                    dropped: db,
                    mapped: mb,
                    map: mapb,
                    roles: rb,
                    active_rows: arb,
                    active_cols: acb,
                    needs_cross_check: ncb,
                },
            ) => {
                assert_eq!(da, db, "{label}: OverMapped dropped mismatch");
                assert_eq!(ma, mb, "{label}: OverMapped mapped mismatch");
                assert_eq!(mapa, mapb, "{label}: OverMapped map mismatch");
                assert_eq!(ra, rb, "{label}: OverMapped roles mismatch");
                assert_eq!(ara, arb, "{label}: OverMapped active_rows mismatch");
                assert_eq!(aca, acb, "{label}: OverMapped active_cols mismatch");
                assert_eq!(nca, ncb, "{label}: OverMapped needs_cross_check mismatch");
            }
            (PreScanned::Unresolved(ma), PreScanned::Unresolved(mb)) => {
                assert_eq!(ma, mb, "{label}: Unresolved mismatch");
            }
            _ => panic!(
                "{label}: PreScanned variant mismatch:\n  quantized = {a:?}\n  exact     = {b:?}"
            ),
        }
    }

    #[test]
    fn exact_luminance_oracle_matches_witness_frame_bit_for_bit() {
        let (width, height) = (48, 32);
        let bands = Bands::new(width);
        for subsampling in [
            ChromaSubsampling::Cs420,
            ChromaSubsampling::Cs422,
            ChromaSubsampling::Cs444,
        ] {
            let cw = width >> subsampling.horizontal_shift();
            let ch = height >> subsampling.vertical_shift();
            let mut y = vec![0_u8; width * height];
            for r in 0..height {
                for c in 0..width {
                    y[r * width + c] = u8::try_from((r * 17 + c * 11 + 16) % 256).unwrap();
                }
            }
            let mut cb = vec![128_u8; cw * ch];
            let mut cr = vec![128_u8; cw * ch];
            for r in 0..ch {
                for c in 0..cw {
                    cb[r * cw + c] = u8::try_from((r * 23 + c * 13 + 32) % 256).unwrap();
                    cr[r * cw + c] = u8::try_from((r * 29 + c * 7 + 64) % 256).unwrap();
                }
            }
            for matrix in [Matrix::Bt709, Matrix::Bt601, Matrix::Bt2020NonConstant] {
                for range in [Range::Narrow, Range::Full] {
                    let frame = make_ycbcr8_frame(
                        width,
                        height,
                        subsampling,
                        matrix,
                        range,
                        y.clone(),
                        cb.clone(),
                        cr.clone(),
                    );
                    for model in [PhotometricModel::Bt1886, PhotometricModel::Srgb] {
                        let photometer = Photometer::new(
                            model,
                            BitDepth::new(8).unwrap(),
                            range,
                            Primaries::Bt709,
                        );
                        let expected = witness_frame(&frame, &photometer, &bands);
                        let oracle = ExactLuminance::Frame {
                            frame: &frame,
                            photometer: &photometer,
                            width,
                            height,
                        };
                        for (idx, &exp) in expected.iter().enumerate() {
                            assert_eq!(
                                oracle.get(idx),
                                exp,
                                "pixel mismatch at idx={idx} for {subsampling:?} {matrix:?} {range:?} {model:?}"
                            );
                        }
                        let mut row_buf = Vec::new();
                        let mut rgb_buf = Vec::new();
                        for r in 0..height {
                            let row = oracle.row_slice(r, width, &mut row_buf, &mut rgb_buf);
                            assert_eq!(
                                row,
                                &expected[r * width..(r + 1) * width],
                                "row_slice mismatch at row={r}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "differential test comparing u32 vs i16 refinement across ramps and ties"
    )]
    fn i16_refine_matches_u32_refine_across_ramps_and_ties() {
        // Test sharp steps, ramps, odd/even `s`, rising/falling, and exact midpoint ties
        // where `2*u == s` and `2*u == s + 1`.
        let width = 256_usize;
        let change = 20 * LUMINANCE_UNITS_PER_CD_M2;
        let dark = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let ql =
            FastLaneLimitsQ::try_new(FastLaneLimits::new(change, dark, u32::MAX), width, 16, true)
                .unwrap();
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let limits = ChainLimits::new(Direction::Rows, &band);

        let cases: &[(&str, Vec<u32>)] = &[
            ("sharp_stripes", {
                (0..width)
                    .map(|x| {
                        if (x / 6).is_multiple_of(2) {
                            10 << 16
                        } else {
                            180 << 16
                        }
                    })
                    .collect()
            }),
            ("ramps_with_odd_even_midpoints_and_ties", {
                let mut row = vec![0_u32; width];
                for (x, slot) in row.iter_mut().enumerate() {
                    let cyc = x % 16;
                    let base_lo: u32 = if (x / 16).is_multiple_of(2) {
                        (20 << 16) + 120 // even q
                    } else {
                        (20 << 16) + (1 << 8) + 200 // odd q
                    };
                    let base_hi: u32 =
                        (140 << 16) + u32::try_from((x / 16) % 3).unwrap() * 256 + 170;
                    let mid = u32::midpoint(base_lo, base_hi);
                    *slot = match cyc {
                        0..=3 => base_lo,
                        5 | 14 => mid - 1, // just below exact midpoint, same q as mid!
                        6 | 13 => mid,     // exact tie!
                        7 | 12 => mid + 1, // just above exact midpoint, same q as mid!
                        8..=11 => base_hi,
                        _ => u32::midpoint(base_lo, mid),
                    };
                }
                row
            }),
            ("extreme_sdr_bounds", {
                let mut row = vec![0_u32; width];
                let max_sdr = (255_u32 << 16) - 1;
                let mid = max_sdr / 2;
                for (x, slot) in row.iter_mut().enumerate() {
                    *slot = match x % 10 {
                        0..=2 => 0,
                        4 | 8 => mid + 1,
                        5..=7 => max_sdr,
                        _ => mid,
                    };
                }
                row
            }),
        ];

        for (name, plane) in cases {
            let mut pq = vec![0_i16; width];
            quantize_row(plane, &mut pq);
            let view_u32 = PlaneView::exact(plane);
            let view_i16 = PlaneView {
                oracle: ExactLuminance::Plane(plane),
                plane_q: Some(&pq),
            };

            let mut lane_u32 = HotLaneQ::default();
            let mut lane_i16 = HotLaneQ::default();
            let mut pp_u32 = Vec::new();
            let mut pp_i16 = Vec::new();
            let b_u32 =
                scan_row_q::<false>(view_u32, 0, width, None, ql, &mut lane_u32, &mut pp_u32);
            let b_i16 =
                scan_row_q::<false>(view_i16, 0, width, None, ql, &mut lane_i16, &mut pp_i16);
            assert_eq!(lane_u32.ambig, lane_i16.ambig, "{name}: ambig mismatch");
            assert_eq!(lane_u32.edges, lane_i16.edges, "{name}: raw edges mismatch");
            assert_eq!(b_u32, b_i16, "{name}: bounds mismatch");

            if !lane_u32.ambig {
                let mut e_u32 = lane_u32.edges.clone();
                let mut e_i16 = lane_i16.edges.clone();
                let mut runs_u32 = Vec::new();
                let mut runs_i16 = Vec::new();
                let mut ext_u32 = (usize::MAX, 0);
                let mut ext_i16 = (usize::MAX, 0);
                let r_u32 = probe_and_collect_runs_q(
                    &mut e_u32,
                    view_u32,
                    0,
                    1,
                    width,
                    (b_u32.0, b_u32.1),
                    limits,
                    5,
                    &band,
                    false,
                    &mut ext_u32,
                    &mut runs_u32,
                );
                let r_i16 = probe_and_collect_runs_q(
                    &mut e_i16,
                    view_i16,
                    0,
                    1,
                    width,
                    (b_i16.0, b_i16.1),
                    limits,
                    5,
                    &band,
                    false,
                    &mut ext_i16,
                    &mut runs_i16,
                );
                assert_eq!(r_u32, r_i16, "{name}: probe_and_collect_runs_q mismatch");
                assert_eq!(ext_u32, ext_i16, "{name}: extent mismatch");
                assert_eq!(runs_u32, runs_i16, "{name}: runs mismatch");

                finish_unrefined_q(&mut e_u32, view_u32, 0, 1);
                finish_unrefined_q(&mut e_i16, view_i16, 0, 1);
                assert_eq!(e_u32, e_i16, "{name}: refined edges mismatch");
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "end-to-end differential test comparing quantized vs exact BoundPlane"
    )]
    fn bound_plane_quantized_matches_exact_across_patterns() {
        let (width, height) = (192, 128);
        let bands = Bands::new(width);
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let photometer = Arc::new(Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        ));
        let crit_itu = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_nhk = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let cutoff = 160 * LUMINANCE_UNITS_PER_CD_M2;

        let make_frame = |mut gen_y: Box<dyn FnMut(usize, usize) -> u8>| -> Arc<Frame> {
            let mut y = vec![16_u8; width * height];
            for r in 0..height {
                for c in 0..width {
                    y[r * width + c] = gen_y(c, r);
                }
            }
            let cb = vec![128_u8; (width / 2) * (height / 2)];
            let cr = vec![128_u8; (width / 2) * (height / 2)];
            make_ycbcr8_frame(
                width,
                height,
                ChromaSubsampling::Cs420,
                Matrix::Bt709,
                Range::Narrow,
                y,
                cb,
                cr,
            )
        };

        let frames: Vec<(&str, Arc<Frame>)> = vec![
            (
                "sharp_stripes",
                make_frame(Box::new(|x, y| {
                    if y < 64 && (x / 4).is_multiple_of(2) {
                        220
                    } else {
                        24
                    }
                })),
            ),
            (
                "diagonal_ramps_and_ties",
                make_frame(Box::new(|x, y| {
                    let phase = (x + y) % 10;
                    match phase {
                        0..=2 => 32,
                        4 | 8 => 145,
                        5..=7 => 218,
                        _ => 100,
                    }
                })),
            ),
            (
                "cross_active_plateau_checker",
                make_frame(Box::new(|x, y| {
                    let h = (x / 5).is_multiple_of(2);
                    let v = (y / 5).is_multiple_of(2);
                    if h ^ v { 225 } else { 20 }
                })),
            ),
            (
                "turned_dot_lattice",
                make_frame(Box::new(|x, y| {
                    // Turned square lattice with pitch (dx=8, dy=3): dots at (8a - 3b, 3a + 8b).
                    let dx = 8_isize;
                    let dy = 3_isize;
                    let det = dx * dx + dy * dy; // 73
                    let xi = isize::try_from(x).unwrap();
                    let yi = isize::try_from(y).unwrap();
                    let u = (dx * xi + dy * yi).rem_euclid(det);
                    let v = (-dy * xi + dx * yi).rem_euclid(det);
                    let du = u.min(det - u);
                    let dv = v.min(det - v);
                    if du <= 10 && dv <= 10 { 230 } else { 24 }
                })),
            ),
            (
                "bright_peer_divergent_stripes",
                make_frame(Box::new(|x, y| {
                    if y < 96 {
                        if (x / 4).is_multiple_of(2) { 235 } else { 215 }
                    } else if (x / 4).is_multiple_of(2) {
                        200
                    } else {
                        30
                    }
                })),
            ),
        ];

        let exceeds = |count: u64| count > (width * height) as u64 / 16;

        for (name, frame) in &frames {
            let exact_vec = witness_frame(frame, &photometer, &bands);
            let (blocks, range) = compute_blocks_and_range(&exact_vec, width, height);
            let mut q_vec = vec![0_i16; width * height];
            quantize_row(&exact_vec, &mut q_vec);

            let bp_exact = BoundPlane::Exact(Arc::new(exact_vec));
            let bp_quant = BoundPlane::Quantized {
                q: Arc::new(q_vec),
                frame: Arc::clone(frame),
                photometer: Arc::clone(&photometer),
                width,
                height,
            };

            let mut sc_exact = PreScanScratch::default();
            let mut sc_quant = PreScanScratch::default();

            for allow_sampled in [false, true] {
                for prefer_direct in [false, true] {
                    let (r_e, _) = pre_scan_bound_single(
                        &bp_exact,
                        width,
                        crit_itu,
                        &band,
                        6,
                        true,
                        &blocks,
                        range,
                        true,
                        allow_sampled,
                        prefer_direct,
                        None,
                        &bands,
                        &mut sc_exact,
                        &exceeds,
                    );
                    let (r_q, _) = pre_scan_bound_single(
                        &bp_quant,
                        width,
                        crit_itu,
                        &band,
                        6,
                        true,
                        &blocks,
                        range,
                        true,
                        allow_sampled,
                        prefer_direct,
                        None,
                        &bands,
                        &mut sc_quant,
                        &exceeds,
                    );
                    assert_prescanned_eq(
                        &r_q,
                        &r_e,
                        &format!("{name} single sampled={allow_sampled} direct={prefer_direct}"),
                    );

                    let (pa_e, pb_e, _, _) = pre_scan_bound_pair(
                        &bp_exact,
                        width,
                        crit_itu,
                        crit_nhk,
                        cutoff,
                        &band,
                        6,
                        true,
                        true,
                        &blocks,
                        range,
                        true,
                        allow_sampled,
                        prefer_direct,
                        None,
                        &bands,
                        &mut sc_exact,
                        false,
                        &exceeds,
                    );
                    let (pa_q, pb_q, _, _) = pre_scan_bound_pair(
                        &bp_quant,
                        width,
                        crit_itu,
                        crit_nhk,
                        cutoff,
                        &band,
                        6,
                        true,
                        true,
                        &blocks,
                        range,
                        true,
                        allow_sampled,
                        prefer_direct,
                        None,
                        &bands,
                        &mut sc_quant,
                        false,
                        &exceeds,
                    );
                    assert_prescanned_eq(
                        &pa_q,
                        &pa_e,
                        &format!("{name} pair_a sampled={allow_sampled} direct={prefer_direct}"),
                    );
                    assert_prescanned_eq(
                        &pb_q,
                        &pb_e,
                        &format!("{name} pair_b sampled={allow_sampled} direct={prefer_direct}"),
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "differential test for WeakMasked vs All across windows and step sizes"
    )]
    fn weak_masked_matches_full_all_across_windows_and_overlaps() {
        let len = 512_usize;
        let change = 20 * LUMINANCE_UNITS_PER_CD_M2;
        let dark = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let ql =
            FastLaneLimitsQ::try_new(FastLaneLimits::new(change, dark, u32::MAX), len, 16, true)
                .unwrap();
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let limits = ChainLimits::new(Direction::Rows, &band);

        // Build a line containing:
        // - a 5-pair weak run (period 12) at x=20..80
        // - an immediately adjacent/overlapping 7-pair strong run (period 24) at x=74..242
        // - a 5-pair weak run with 2-px ramps & exact midpoint ties at x=260..320
        // - an isolated 6-pair strong run at x=360..432
        let mut line = vec![20_u32 << 16; len];
        let lo = (20_u32 << 16) + 123;
        let hi = (190_u32 << 16) + 211;
        let mid = u32::midpoint(lo, hi);
        // Weak 5-pair run (10 stripes of width 6)
        for s in 0..10 {
            let v = if s % 2 == 0 { hi } else { lo };
            line[(20 + s * 6)..(20 + (s + 1) * 6)].fill(v);
        }
        // Overlapping 7-pair strong run (14 stripes of width 12) sharing transition boundary
        for s in 0..14 {
            let v = if s % 2 == 0 { hi } else { lo };
            let start = (74 + s * 12).min(len);
            let end = (74 + (s + 1) * 12).min(len);
            line[start..end].fill(v);
        }
        // Ramped 5-pair weak run with exact midpoint ties
        for s in 0..10 {
            let base_x = 260 + s * 6;
            let is_hi = s % 2 == 0;
            line[base_x] = if is_hi { mid - 1 } else { mid + 1 };
            line[base_x + 1] = mid;
            line[base_x + 2] = if is_hi { mid + 1 } else { mid - 1 };
            for dx in 3..6 {
                line[base_x + dx] = if is_hi { hi } else { lo };
            }
        }
        // Trailing strong run
        for s in 0..12 {
            let v = if s % 2 == 0 { hi } else { lo };
            let start = (360 + s * 6).min(len);
            let end = (360 + (s + 1) * 6).min(len);
            line[start..end].fill(v);
        }

        let mut pq = vec![0_i16; len];
        quantize_row(&line, &mut pq);
        let view = PlaneView {
            oracle: ExactLuminance::Plane(&line),
            plane_q: Some(&pq),
        };
        let mut lane = HotLaneQ::default();
        let mut pp = Vec::new();
        let bounds = scan_row_q::<false>(view, 0, len, None, ql, &mut lane, &mut pp);
        assert!(!lane.ambig);

        // Reference: single-pass `CompactWriteMode::All` with step=1.
        let mut ref_edges = lane.edges.clone();
        let mut ref_out = vec![0_u16; len];
        probe_and_write_compact_chains_q(
            &mut ref_edges,
            view,
            0,
            1,
            len,
            (bounds.0, bounds.1),
            limits,
            5,
            6,
            CompactWriteMode::All,
            &mut ref_out,
            0,
            1,
        );

        // Compare `StrongOnly` + `WeakMasked` across many windows and both step=1 and step=3.
        let windows = [
            (0, len),
            (0, 64),
            (48, 112),
            (64, 96),
            (128, 192),
            (240, 336),
            (272, 304),
            (320, 448),
            (400, len),
        ];
        for step in [1_usize, 3_usize] {
            for &(active_lo, active_hi) in &windows {
                let mut edges = lane.edges.clone();
                let mut out = vec![0_u16; len * step];
                let mut fine_mask = vec![0_u64; 8];
                let mut any_fine = false;
                probe_and_write_compact_chains_q(
                    &mut edges,
                    view,
                    0,
                    1,
                    len,
                    (bounds.0, bounds.1),
                    limits,
                    5,
                    6,
                    CompactWriteMode::StrongOnly {
                        min_fine_period: 1,
                        tile_side: 16,
                        tile_cols: 32,
                        dir: 0,
                        line_row: 0,
                        line_col: 0,
                        fine_tile_mask: &mut fine_mask,
                        any_fine: &mut any_fine,
                    },
                    &mut out,
                    0,
                    step,
                );
                probe_and_write_compact_chains_q(
                    &mut edges,
                    view,
                    0,
                    1,
                    len,
                    (bounds.0, bounds.1),
                    limits,
                    5,
                    6,
                    CompactWriteMode::WeakMasked {
                        active_lo,
                        active_hi,
                        seg_mask: None,
                    },
                    &mut out,
                    0,
                    step,
                );
                for x in active_lo..active_hi {
                    assert_eq!(
                        out[x * step],
                        ref_out[x],
                        "WeakMasked mismatch at x={x} for window [{active_lo},{active_hi}) step={step}"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "matrix test comparing quantized vs exact covered_union across modes"
    )]
    fn all4_bucketed_covered_union_matches_exact_across_modes_and_skip_masks() {
        let (width, height) = (192, 128);
        let bands = Bands::new(width);
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let photometer = Arc::new(Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        ));
        let crit_itu = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_nhk = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let cutoff = 160 * LUMINANCE_UNITS_PER_CD_M2;

        let make_frame = |mut gen_y: Box<dyn FnMut(usize, usize) -> u8>| -> Arc<Frame> {
            let mut y = vec![16_u8; width * height];
            for r in 0..height {
                for c in 0..width {
                    y[r * width + c] = gen_y(c, r);
                }
            }
            let cb = vec![128_u8; (width / 2) * (height / 2)];
            let cr = vec![128_u8; (width / 2) * (height / 2)];
            make_ycbcr8_frame(
                width,
                height,
                ChromaSubsampling::Cs420,
                Matrix::Bt709,
                Range::Narrow,
                y,
                cb,
                cr,
            )
        };

        let frames: Vec<(&str, Arc<Frame>)> = vec![
            (
                "sparse_under_covered_single_patch",
                make_frame(Box::new(|x, y| {
                    if x < 64 && y < 24 && (x / 4).is_multiple_of(2) {
                        220
                    } else {
                        24
                    }
                })),
            ),
            (
                "cols_only_single_dir_bust",
                make_frame(Box::new(|x, y| {
                    if x >= 96 && (y / 4).is_multiple_of(2) {
                        220
                    } else {
                        24
                    }
                })),
            ),
            (
                "cross_dir_bitmap_bust",
                make_frame(Box::new(|x, y| {
                    if (y < 24 && (x / 4).is_multiple_of(2))
                        || (x >= 152 && (y / 4).is_multiple_of(2))
                    {
                        220
                    } else {
                        24
                    }
                })),
            ),
            ("empty_flat_frame", make_frame(Box::new(|_, _| 40))),
            (
                "sparse_divergent_bright_patch",
                make_frame(Box::new(|x, y| {
                    if x < 80 && y < 48 {
                        if (x / 4).is_multiple_of(2) { 236 } else { 212 }
                    } else if x >= 112 && y >= 80 {
                        if (y / 4).is_multiple_of(2) { 215 } else { 28 }
                    } else {
                        32
                    }
                })),
            ),
        ];

        let exceeds = |count: u64| count > (width * height) as u64 / 8;

        for (name, frame) in &frames {
            let exact_vec = witness_frame(frame, &photometer, &bands);
            let (blocks, range) = compute_blocks_and_range(&exact_vec, width, height);
            let mut q_vec = vec![0_i16; width * height];
            quantize_row(&exact_vec, &mut q_vec);

            let bp_exact = BoundPlane::Exact(Arc::new(exact_vec));
            let bp_quant = BoundPlane::Quantized {
                q: Arc::new(q_vec),
                frame: Arc::clone(frame),
                photometer: Arc::clone(&photometer),
                width,
                height,
            };

            let mut sc_exact = PreScanScratch::default();
            let mut sc_quant = PreScanScratch::default();

            for least_pairs in [5_u8, 6_u8] {
                for needs_empty_proof in [false, true] {
                    for allow_sampled in [false, true] {
                        for checkerboards_exempt in [false, true] {
                            let (pa_e, pb_e, _, _) = pre_scan_bound_pair(
                                &bp_exact,
                                width,
                                crit_itu,
                                crit_nhk,
                                cutoff,
                                &band,
                                least_pairs,
                                checkerboards_exempt,
                                checkerboards_exempt,
                                &blocks,
                                range,
                                needs_empty_proof,
                                allow_sampled,
                                false,
                                None,
                                &bands,
                                &mut sc_exact,
                                false,
                                &exceeds,
                            );
                            let (pa_q, pb_q, _, _) = pre_scan_bound_pair(
                                &bp_quant,
                                width,
                                crit_itu,
                                crit_nhk,
                                cutoff,
                                &band,
                                least_pairs,
                                checkerboards_exempt,
                                checkerboards_exempt,
                                &blocks,
                                range,
                                needs_empty_proof,
                                allow_sampled,
                                false,
                                None,
                                &bands,
                                &mut sc_quant,
                                false,
                                &exceeds,
                            );
                            assert_prescanned_eq(
                                &pa_q,
                                &pa_e,
                                &format!(
                                    "{name} pair_a least={least_pairs} empty={needs_empty_proof} sampled={allow_sampled} cb={checkerboards_exempt}"
                                ),
                            );
                            assert_prescanned_eq(
                                &pb_q,
                                &pb_e,
                                &format!(
                                    "{name} pair_b least={least_pairs} empty={needs_empty_proof} sampled={allow_sampled} cb={checkerboards_exempt}"
                                ),
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "comprehensive differential matrix across PAIR, dark_q, SAMPLE 0..5, phase0 0..3, and tail"
    )]
    fn step8_1or2_lane_fast_path_matches_reference_bit_for_bit() {
        // Exercises 0, 1, 2, 3, 4, and 8 crossing lanes per 8-pixel chunk, single & multi
        // crossings, exact `d == change_q` ties, Tier-1 false-positive ramps, and diverged
        // peer wakes across PAIR={false,true}, no_dark={false,true}, all 5 SAMPLE modes,
        // all 3 phase0 values, and non-multiple-of-8 tail lengths.
        let width = 61_usize; // 7 full 8-pixel chunks + 5-pixel tail
        let height = 41_usize; // row 0 init + 5 full 8-row strips
        let change = 20 * LUMINANCE_UNITS_PER_CD_M2;
        let dark_cap = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let peer_cap = 150 * LUMINANCE_UNITS_PER_CD_M2 - 1;

        let mut plane = vec![40_u32 << 16; width * height];
        for y in 0..height {
            let y_u32 = u32::try_from(y).unwrap();
            for x in 0..width {
                let chunk = x / 8;
                let lane = x % 8;
                let v: u32 = match chunk {
                    // Chunk 0: 0 crossings (quiet gradient below change)
                    0 => (40 << 16) + (y_u32 * 1200) % (10 << 16),
                    // Chunk 1: exactly 1 crossing lane (lane 3), including multi-crossing & exact d==change_q
                    1 => {
                        if lane == 3 {
                            match y % 8 {
                                0 => 30 << 16,
                                1 => (50 << 16) - 1, // exact d == change_q tie (below)
                                2 => 50 << 16,       // exact d == change_q tie (hit)
                                3 => 190 << 16,
                                4 => 25 << 16, // multi-crossing inside same 8-row strip
                                5 => 185 << 16,
                                6 => 170 << 16, // bright zone for peer divergence
                                _ => 210 << 16,
                            }
                        } else {
                            45 << 16
                        }
                    }
                    // Chunk 2: exactly 2 crossing lanes (lanes 1 and 6), with bright peer divergence + wake
                    2 => {
                        if lane == 1 {
                            if y < 17 {
                                if y % 3 == 0 { 220 << 16 } else { 175 << 16 }
                            } else if y < 25 {
                                120 << 16 // drops below peer_cap -> wakes dormant peer!
                            } else if y % 2 == 0 {
                                215 << 16
                            } else {
                                30 << 16
                            }
                        } else if lane == 6 {
                            if (y / 2).is_multiple_of(2) {
                                200 << 16
                            } else {
                                35 << 16
                            }
                        } else {
                            60 << 16
                        }
                    }
                    // Chunk 3: exactly 3 crossing lanes (lanes 0, 4, 7) -> triggers Tier-2
                    3 => {
                        if lane == 0 || lane == 4 || lane == 7 {
                            match (y + lane) % 6 {
                                0 => 25 << 16,
                                1 => 180 << 16,
                                2 => 220 << 16,
                                3 => 175 << 16,
                                4 => 40 << 16,
                                _ => 195 << 16,
                            }
                        } else {
                            50 << 16
                        }
                    }
                    // Chunk 4: all 8 lanes crossing simultaneously + multi-crossings + Tier-1 false positives
                    4 => {
                        if lane == 2 {
                            // Monotonic dip then rise in first/second half without crossing in order
                            let ramp = [100_u32, 95, 90, 88, 92, 96, 102, 108];
                            ramp[y % 8] << 16
                        } else if usize::midpoint(y, lane).is_multiple_of(2) {
                            225 << 16
                        } else {
                            20 << 16
                        }
                    }
                    // Chunk 5: bright divergent across 4 lanes (0, 2, 5, 7) then wake on strip 3
                    5 => {
                        if lane == 0 || lane == 2 || lane == 5 || lane == 7 {
                            if y < 17 {
                                if y % 4 < 2 { 230 << 16 } else { 170 << 16 }
                            } else if y < 25 {
                                180 << 16
                            } else if y % 3 == 0 {
                                40 << 16
                            } else {
                                210 << 16
                            }
                        } else {
                            185 << 16
                        }
                    }
                    // Chunk 6 + tail: mixed 1-lane, 2-lane, and tail crossings
                    _ => {
                        if (x + y) % 5 == 0 {
                            210 << 16
                        } else if (x + y) % 5 == 2 {
                            25 << 16
                        } else {
                            110 << 16
                        }
                    }
                };
                plane[y * width + x] = v;
            }
        }

        let mut pq = vec![0_i16; width * height];
        quantize_row(&plane, &mut pq);
        let view = PlaneView {
            oracle: ExactLuminance::Plane(&plane),
            plane_q: Some(&pq),
        };

        let check_case = |pair: bool, dark: u32, peer: u32, sample: u8, phase0: usize| {
            let limits = FastLaneLimitsQ::try_new(
                FastLaneLimits::new(change, dark, peer),
                width,
                height,
                true,
            )
            .unwrap();
            let keep = |x: usize| -> bool {
                match sample {
                    0 => true,
                    1 => (x & 1) == 0,
                    2 => (phase0 + x) % 3 != 2,
                    3 => (x & 1) == 1,
                    _ => (phase0 + x) % 3 == 2,
                }
            };

            let compact_diag = sample == 4;
            let n_fast = if compact_diag {
                (phase0 + width) / 3
            } else {
                width
            };
            let mut lo_fast = vec![i16::MIN; n_fast];
            let mut hi_fast = vec![i16::MAX; n_fast];
            let mut watch_fast = vec![0_u8; n_fast];
            let mut lanes_fast: Vec<HotLaneQ> = (0..width)
                .map(|_| {
                    let mut l = HotLaneQ::default();
                    l.reset();
                    l
                })
                .collect();
            let mut peers_fast = Vec::new();
            let mut peer_count_fast = 0_usize;

            let mut lo_ref = vec![i16::MIN; width];
            let mut hi_ref = vec![i16::MAX; width];
            let mut watch_ref = vec![0_u8; width];
            let mut lanes_ref: Vec<HotLaneQ> = (0..width)
                .map(|_| {
                    let mut l = HotLaneQ::default();
                    l.reset();
                    l
                })
                .collect();
            let mut peers_ref = Vec::new();
            let mut peer_count_ref = 0_usize;

            for x in 0..width {
                if keep(x) {
                    let v0 = pq[x];
                    let fi = if compact_diag { (phase0 + x) / 3 } else { x };
                    lo_fast[fi] = v0;
                    hi_fast[fi] = v0;
                    lo_ref[x] = v0;
                    hi_ref[x] = v0;
                }
            }

            for strip in 0..5 {
                let y = 1 + strip * 8;
                match (pair, sample) {
                    (false, 0) => scan_row_slice_step8_masked_q::<false, 0>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (false, 1) => scan_row_slice_step8_masked_q::<false, 1>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (false, 2) => scan_row_slice_step8_masked_q::<false, 2>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (false, 3) => scan_row_slice_step8_masked_q::<false, 3>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (false, _) => scan_diag_step8_stride3_q::<false>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        phase0,
                        n_fast,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                    ),
                    (true, 0) => scan_row_slice_step8_masked_q::<true, 0>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (true, 1) => scan_row_slice_step8_masked_q::<true, 1>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (true, 2) => scan_row_slice_step8_masked_q::<true, 2>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (true, 3) => scan_row_slice_step8_masked_q::<true, 3>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        width,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                        phase0,
                    ),
                    (true, _) => scan_diag_step8_stride3_q::<true>(
                        view,
                        y * width,
                        width,
                        &pq,
                        y * width,
                        width,
                        phase0,
                        n_fast,
                        &mut lo_fast,
                        &mut hi_fast,
                        &mut watch_fast,
                        &mut lanes_fast,
                        &mut peers_fast,
                        &mut peer_count_fast,
                        limits,
                        y,
                        0,
                        y,
                    ),
                }

                // Reference per-sample scan over the exact same 8 rows
                for x in 0..width {
                    if !keep(x) {
                        continue;
                    }
                    for t in 0..8 {
                        let ry = y + t;
                        let v = pq[ry * width + x];
                        let pv = pq[(ry - 1) * width + x];
                        if pair {
                            lanes_ref[x].take_pair(
                                ry,
                                v,
                                pv,
                                &mut lo_ref[x],
                                &mut hi_ref[x],
                                &mut watch_ref[x],
                                &mut peers_ref,
                                &mut peer_count_ref,
                                view,
                                ry * width + x,
                                width,
                                limits,
                            );
                        } else {
                            lanes_ref[x].take_single(
                                ry,
                                v,
                                pv,
                                &mut lo_ref[x],
                                &mut hi_ref[x],
                                view,
                                ry * width + x,
                                width,
                                limits,
                            );
                        }
                    }
                }
            }

            for x in 0..width {
                if !keep(x) {
                    continue;
                }
                let fi = if compact_diag { (phase0 + x) / 3 } else { x };
                let fb_fast = lanes_fast[x].final_bounds(lo_fast[fi], hi_fast[fi], &peers_fast);
                let fb_ref = lanes_ref[x].final_bounds(lo_ref[x], hi_ref[x], &peers_ref);
                assert_eq!(
                    fb_fast, fb_ref,
                    "final_bounds mismatch x={x} pair={pair} dark={dark} sample={sample} phase0={phase0}"
                );
                assert_eq!(
                    lanes_fast[x].edges, lanes_ref[x].edges,
                    "wide edges mismatch x={x} pair={pair} dark={dark} sample={sample} phase0={phase0}"
                );
                if pair {
                    let peer_edges_fast: &[EdgeQ] = if lanes_fast[x].peer_idx == u32::MAX {
                        &lanes_fast[x].edges
                    } else {
                        &peers_fast[lanes_fast[x].peer_idx as usize].edges
                    };
                    let peer_edges_ref: &[EdgeQ] = if lanes_ref[x].peer_idx == u32::MAX {
                        &lanes_ref[x].edges
                    } else {
                        &peers_ref[lanes_ref[x].peer_idx as usize].edges
                    };
                    assert_eq!(
                        peer_edges_fast, peer_edges_ref,
                        "peer edges mismatch x={x} pair={pair} dark={dark} sample={sample} phase0={phase0}"
                    );
                }
            }
        };

        for sample in 0..5_u8 {
            let phases: &[usize] = if sample == 2 || sample == 4 {
                &[0, 1, 2]
            } else {
                &[0]
            };
            for &phase0 in phases {
                check_case(false, dark_cap, u32::MAX, sample, phase0);
                check_case(true, u32::MAX, dark_cap, sample, phase0);
                check_case(true, dark_cap, peer_cap, sample, phase0);
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "adversarial differential test of tile-level DR/DL pre-check vs unskipped reference"
    )]
    fn diag_tile_precheck_matches_unskipped_reference_adversarial() {
        let width = 528_usize; // > 2 * TILE_W(240), exercises non-last + overhang + last tile
        let height = 64_usize;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let change = 20 * LUMINANCE_UNITS_PER_CD_M2;
        let dark_cap = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let peer_cap = 120 * LUMINANCE_UNITS_PER_CD_M2 - 1;

        let build_block_ranges = |plane: &[u32]| -> Vec<(u32, u32)> {
            let mut ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            for y in 0..height {
                let by = y / BAND_ROWS;
                for x in 0..width {
                    let bx = x / BAND_ROWS;
                    let v = plane[y * width + x];
                    let slot = &mut ranges[by * block_cols + bx];
                    slot.0 = slot.0.min(v);
                    slot.1 = slot.1.max(v);
                }
            }
            ranges
        };

        // 5 adversarial frames covering:
        // 0: bright top strip -> all-dark lower tiles (bright diagonals entering dark 8x240 tile!)
        // 1: dark top strip -> bright-sky (> dark_q) middle tiles -> dark bottom
        // 2: all-hot checkerboard/stripes (exercises tile_all_hot fast path)
        // 3: mixed tile (1 hot block surrounded by constant cold blocks)
        // 4: pseudo-random with constant bands and sharp diagonal stripes
        let mut frames: Vec<Vec<u32>> = Vec::new();
        {
            let mut p = vec![0_u32; width * height];
            for y in 0..16 {
                for x in 0..width {
                    p[y * width + x] = 200 * LUMINANCE_UNITS_PER_CD_M2;
                }
            }
            frames.push(p);
        }
        {
            let mut p = vec![0_u32; width * height];
            for y in 16..48 {
                for x in 0..width {
                    let rem = u32::try_from((x + y) % 30).expect("fits");
                    p[y * width + x] = (180 + rem) * LUMINANCE_UNITS_PER_CD_M2;
                }
            }
            frames.push(p);
        }
        {
            let mut p = vec![0_u32; width * height];
            for y in 0..height {
                for x in 0..width {
                    p[y * width + x] = if (x + y) % 4 < 2 {
                        5 * LUMINANCE_UNITS_PER_CD_M2
                    } else {
                        100 * LUMINANCE_UNITS_PER_CD_M2
                    };
                }
            }
            frames.push(p);
        }
        {
            let mut p = vec![40 * LUMINANCE_UNITS_PER_CD_M2; width * height];
            for y in 16..32 {
                for x in 240..256 {
                    // Hot overhang block straddling tile 0 / tile 1 boundary!
                    p[y * width + x] = if (x ^ y) & 1 != 0 {
                        0
                    } else {
                        120 * LUMINANCE_UNITS_PER_CD_M2
                    };
                }
            }
            frames.push(p);
        }
        {
            let mut seed = 0x5CA1_1730_u32;
            let mut p = vec![0_u32; width * height];
            for y in 0..height {
                for x in 0..width {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    p[y * width + x] = if y / 16 == 2 {
                        // Constant low-noise tile entered by random diagonals
                        ((seed % 5) * LUMINANCE_UNITS_PER_CD_M2) / 2
                    } else {
                        (seed % 230) * LUMINANCE_UNITS_PER_CD_M2
                    };
                }
            }
            frames.push(p);
        }

        let row_groups = vec![true; block_rows];
        let col_groups = vec![true; block_cols];
        let n_diag = width + height - 1;
        let diag_groups_all = vec![true; n_diag.div_ceil(BAND_ROWS)];
        let diag_groups_partial: Vec<bool> = (0..n_diag.div_ceil(BAND_ROWS))
            .map(|gi| gi % 3 != 1)
            .collect();

        for (fi, plane) in frames.iter().enumerate() {
            let ranges = build_block_ranges(plane);
            let mut plane_q = vec![0_i16; plane.len()];
            quantize_row(plane, &mut plane_q);
            let view = PlaneView {
                oracle: ExactLuminance::Plane(plane),
                plane_q: Some(&plane_q),
            };
            for (pair, dark, peer) in [
                (false, dark_cap, u32::MAX),
                (true, u32::MAX, dark_cap),
                (true, dark_cap, peer_cap),
            ] {
                let limits = FastLaneLimitsQ::try_new(
                    FastLaneLimits::new(change, dark, peer),
                    width,
                    height,
                    true,
                )
                .expect("SDR limits");
                for dg in [&diag_groups_all, &diag_groups_partial] {
                    let mut fast = FastRowMajorQ::default();
                    let mut reference = FastRowMajorQ::default();
                    if pair {
                        scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            limits,
                            Some(&ranges),
                            block_cols,
                            true,
                            true,
                            true,
                            true,
                            &row_groups,
                            &col_groups,
                            dg,
                            dg,
                            false,
                            &mut fast,
                        );
                        scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            limits,
                            None,
                            block_cols,
                            true,
                            true,
                            true,
                            true,
                            &row_groups,
                            &col_groups,
                            dg,
                            dg,
                            false,
                            &mut reference,
                        );
                    } else {
                        scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            limits,
                            Some(&ranges),
                            block_cols,
                            true,
                            true,
                            true,
                            true,
                            &row_groups,
                            &col_groups,
                            dg,
                            dg,
                            false,
                            &mut fast,
                        );
                        scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            limits,
                            None,
                            block_cols,
                            true,
                            true,
                            true,
                            true,
                            &row_groups,
                            &col_groups,
                            dg,
                            dg,
                            false,
                            &mut reference,
                        );
                    }

                    for y in 0..height {
                        assert_eq!(
                            fast.row_lanes[y].edges, reference.row_lanes[y].edges,
                            "row edges mismatch frame={fi} pair={pair} y={y}"
                        );
                    }
                    for x in 0..width {
                        assert_eq!(
                            fast.col_lanes[x].edges, reference.col_lanes[x].edges,
                            "col edges mismatch frame={fi} pair={pair} x={x}"
                        );
                    }
                    for d in 0..n_diag {
                        assert_eq!(
                            fast.dr_lanes[d].edges, reference.dr_lanes[d].edges,
                            "dr edges mismatch frame={fi} pair={pair} d={d}"
                        );
                        assert_eq!(
                            fast.dl_lanes[d].edges, reference.dl_lanes[d].edges,
                            "dl edges mismatch frame={fi} pair={pair} d={d}"
                        );
                        if pair {
                            let fast_right_peer: &[EdgeQ] = if fast.dr_lanes[d].peer_idx == u32::MAX
                            {
                                &fast.dr_lanes[d].edges
                            } else {
                                &fast.peer_pool[fast.dr_lanes[d].peer_idx as usize].edges
                            };
                            let ref_right_peer: &[EdgeQ] = if reference.dr_lanes[d].peer_idx
                                == u32::MAX
                            {
                                &reference.dr_lanes[d].edges
                            } else {
                                &reference.peer_pool[reference.dr_lanes[d].peer_idx as usize].edges
                            };
                            assert_eq!(
                                fast_right_peer, ref_right_peer,
                                "dr peer mismatch frame={fi} d={d}"
                            );
                            let fast_left_peer: &[EdgeQ] = if fast.dl_lanes[d].peer_idx == u32::MAX
                            {
                                &fast.dl_lanes[d].edges
                            } else {
                                &fast.peer_pool[fast.dl_lanes[d].peer_idx as usize].edges
                            };
                            let ref_left_peer: &[EdgeQ] = if reference.dl_lanes[d].peer_idx
                                == u32::MAX
                            {
                                &reference.dl_lanes[d].edges
                            } else {
                                &reference.peer_pool[reference.dl_lanes[d].peer_idx as usize].edges
                            };
                            assert_eq!(
                                fast_left_peer, ref_left_peer,
                                "dl peer mismatch frame={fi} d={d}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "differential test comparing incremental preserve_existing vs full diagonal scan"
    )]
    fn preserve_existing_diags_matches_full_rescan_bit_for_bit() {
        let cases: &[(usize, usize)] = &[(192, 108), (160, 113), (128, 96)];
        let change = 20_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let dark_w = 200_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let dark_p = 160_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;

        for &(width, height) in cases {
            let n_diag = width + height - 1;
            let dr_gcount = n_diag.div_ceil(BAND_ROWS);
            let dl_gcount = n_diag.div_ceil(BAND_ROWS);
            let mut plane = vec![0_u32; width * height];
            let mut rng = 0x9E37_79B9_7F4A_7C15_u64;
            for y in 0..height {
                for x in 0..width {
                    rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let stripe = if ((x + y) / 3) & 1 == 0 {
                        220_u32
                    } else if ((x.wrapping_sub(y)) / 4) & 1 == 0 {
                        175_u32
                    } else {
                        10_u32
                    };
                    let jitter = ((rng >> 56) as u32) % 15;
                    plane[y * width + x] = (stripe + jitter) * LUMINANCE_UNITS_PER_CD_M2;
                }
            }
            let mut pq = vec![0_i16; plane.len()];
            quantize_row(&plane, &mut pq);

            let block_cols = width.div_ceil(BAND_ROWS);
            let block_rows = height.div_ceil(BAND_ROWS);
            let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    block_ranges[b].0 = block_ranges[b].0.min(v);
                    block_ranges[b].1 = block_ranges[b].1.max(v);
                }
            }

            // Interleaved active/inactive diagonal group subsets so active and inactive diagonals
            // share the same 8-wide SIMD sub-slices!
            let dr_a: Vec<bool> = (0..dr_gcount).map(|g| (g & 1) == 0).collect();
            let dr_b: Vec<bool> = (0..dr_gcount).map(|g| (g & 1) == 1).collect();
            let dl_a: Vec<bool> = (0..dl_gcount).map(|g| (g % 3) != 0).collect();
            let dl_b: Vec<bool> = (0..dl_gcount).map(|g| (g % 3) == 0).collect();
            let dr_all = vec![true; dr_gcount];
            let dl_all = vec![true; dl_gcount];

            for use_pq in [false, true] {
                let view = PlaneView {
                    oracle: ExactLuminance::Plane(&plane),
                    plane_q: use_pq.then_some(pq.as_slice()),
                };
                for pair in [false, true] {
                    let ql = FastLaneLimitsQ::try_new(
                        FastLaneLimits::new(change, dark_w, if pair { dark_p } else { u32::MAX }),
                        width,
                        height,
                        true,
                    )
                    .expect("SDR limits");

                    let mut ref_rm = FastRowMajorQ::default();
                    let mut split_rm = FastRowMajorQ::default();
                    if pair {
                        scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_all,
                            &dl_all,
                            false,
                            &mut ref_rm,
                        );
                        scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_a,
                            &dl_a,
                            false,
                            &mut split_rm,
                        );
                        scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_b,
                            &dl_b,
                            true,
                            &mut split_rm,
                        );
                    } else {
                        scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_all,
                            &dl_all,
                            false,
                            &mut ref_rm,
                        );
                        scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_a,
                            &dl_a,
                            false,
                            &mut split_rm,
                        );
                        scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            ql,
                            Some(&block_ranges),
                            block_cols,
                            false,
                            false,
                            true,
                            true,
                            &[],
                            &[],
                            &dr_b,
                            &dl_b,
                            true,
                            &mut split_rm,
                        );
                    }

                    for d in 0..n_diag {
                        assert_eq!(
                            split_rm.dr_lanes[d].ambig, ref_rm.dr_lanes[d].ambig,
                            "dr ambig mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        assert_eq!(
                            split_rm.dr_lanes[d].edges, ref_rm.dr_lanes[d].edges,
                            "dr edges mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        assert_eq!(
                            (split_rm.dr_lo[d], split_rm.dr_hi[d]),
                            (ref_rm.dr_lo[d], ref_rm.dr_hi[d]),
                            "dr bounds mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        assert_eq!(
                            split_rm.dl_lanes[d].ambig, ref_rm.dl_lanes[d].ambig,
                            "dl ambig mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        assert_eq!(
                            split_rm.dl_lanes[d].edges, ref_rm.dl_lanes[d].edges,
                            "dl edges mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        assert_eq!(
                            (split_rm.dl_lo[d], split_rm.dl_hi[d]),
                            (ref_rm.dl_lo[d], ref_rm.dl_hi[d]),
                            "dl bounds mismatch {width}x{height} use_pq={use_pq} pair={pair} d={d}"
                        );
                        if pair {
                            let s_dr_p: &[EdgeQ] = if split_rm.dr_lanes[d].peer_idx == u32::MAX {
                                &split_rm.dr_lanes[d].edges
                            } else {
                                &split_rm.peer_pool[split_rm.dr_lanes[d].peer_idx as usize].edges
                            };
                            let r_dr_p: &[EdgeQ] = if ref_rm.dr_lanes[d].peer_idx == u32::MAX {
                                &ref_rm.dr_lanes[d].edges
                            } else {
                                &ref_rm.peer_pool[ref_rm.dr_lanes[d].peer_idx as usize].edges
                            };
                            assert_eq!(s_dr_p, r_dr_p, "dr peer edges mismatch d={d}");
                            let s_dl_p: &[EdgeQ] = if split_rm.dl_lanes[d].peer_idx == u32::MAX {
                                &split_rm.dl_lanes[d].edges
                            } else {
                                &split_rm.peer_pool[split_rm.dl_lanes[d].peer_idx as usize].edges
                            };
                            let r_dl_p: &[EdgeQ] = if ref_rm.dl_lanes[d].peer_idx == u32::MAX {
                                &ref_rm.dl_lanes[d].edges
                            } else {
                                &ref_rm.peer_pool[ref_rm.dl_lanes[d].peer_idx as usize].edges
                            };
                            assert_eq!(s_dl_p, r_dl_p, "dl peer edges mismatch d={d}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "adversarial boundary and seg_mask gap-skip test for WeakMasked"
    )]
    fn zero_pad_weak_masked_and_seg_mask_gap_skip_match_full_all_bit_exact() {
        let len = 512_usize;
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let limits = ChainLimits::new(Direction::Rows, &band);
        let change = 20_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let dark = 160_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let hi = 240_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let lo = 10_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let ql =
            FastLaneLimitsQ::try_new(FastLaneLimits::new(change, dark, u32::MAX), len, 1, true)
                .expect("SDR limits");

        // Build an adversarial 512-pixel line combining:
        // - weak runs right at chunk boundaries (x=16, 32, 48, 256, 400)
        // - a strong coarse run in the middle gap (x=112..224) overlapping adjacent weak runs
        // - noise edges inside the gap
        // - overlapping weak->strong and strong->weak transitions
        let mut line = vec![lo; len];
        // Weak 3-pair run at x=12..36 (period 8, crosses x=16 and x=32)
        for (d, slot) in line[12..36].iter_mut().enumerate() {
            if (d / 4) & 1 == 1 {
                *slot = hi;
            }
        }
        // Strong 6-pair run at x=36..84 (period 8, adjacent to weak run)
        for (d, slot) in line[36..84].iter_mut().enumerate() {
            if (d / 4) & 1 == 1 {
                *slot = hi;
            }
        }
        // Noise edges in gap x=88..112
        for x in [90, 95, 103, 108] {
            line[x] = hi;
        }
        // Strong coarse 6-pair run in gap x=112..208 (period 16) + overlapping weak run at 208..244
        for (d, slot) in line[112..208].iter_mut().enumerate() {
            if (d / 8) & 1 == 1 {
                *slot = hi;
            }
        }
        for (d, slot) in line[208..244].iter_mut().enumerate() {
            if (d / 6) & 1 == 1 {
                *slot = hi;
            }
        }
        // Weak 2-pair run at x=255..279 (starts at active_lo - 1 when active_lo=256!)
        for (d, slot) in line[255..279].iter_mut().enumerate() {
            if (d / 6) & 1 == 1 {
                *slot = hi;
            }
        }
        // Strong 7-pair fine run at x=368..424 (period 8) + weak run at x=424..456
        for (d, slot) in line[368..424].iter_mut().enumerate() {
            if (d / 4) & 1 == 1 {
                *slot = hi;
            }
        }
        for (d, slot) in line[424..456].iter_mut().enumerate() {
            if (d / 5) & 1 == 1 {
                *slot = hi;
            }
        }

        let mut pq = vec![0_i16; len];
        quantize_row(&line, &mut pq);
        let view = PlaneView {
            oracle: ExactLuminance::Plane(&line),
            plane_q: Some(&pq),
        };
        let scan_base = || {
            let mut lane = HotLaneQ::default();
            let mut peer_pool = Vec::new();
            let bounds = scan_row_q::<false>(view, 0, len, None, ql, &mut lane, &mut peer_pool);
            assert!(!lane.ambig);
            (lane.edges, (bounds.0, bounds.1))
        };

        let (mut ref_edges, ref_bounds) = scan_base();
        let mut ref_all = vec![0_u16; len];
        probe_and_write_compact_chains_q(
            &mut ref_edges,
            view,
            0,
            1,
            len,
            ref_bounds,
            limits,
            2,
            5,
            CompactWriteMode::All,
            &mut ref_all,
            0,
            1,
        );

        let (mut strong_edges, strong_bounds) = scan_base();
        let mut ref_strong = vec![0_u16; len];
        let mut fine_mask = vec![0_u64; 4];
        let mut any_fine = false;
        probe_and_write_compact_chains_q(
            &mut strong_edges,
            view,
            0,
            1,
            len,
            strong_bounds,
            limits,
            2,
            5,
            CompactWriteMode::StrongOnly {
                min_fine_period: 1,
                tile_side: 16,
                tile_cols: 32,
                dir: 0,
                line_row: 0,
                line_col: 0,
                fine_tile_mask: &mut fine_mask,
                any_fine: &mut any_fine,
            },
            &mut ref_strong,
            0,
            1,
        );

        // 1. Exhaustive boundary sweeps for zero-pad `WeakMasked` (`seg_mask: None`).
        let boundary_windows: &[(usize, usize)] = &[
            (0, 16),
            (11, 13),
            (12, 13),
            (16, 32),
            (32, 48),
            (35, 37),
            (36, 37),
            (83, 85),
            (207, 245),
            (255, 256),
            (256, 272),
            (256, 280),
            (278, 280),
            (423, 457),
            (455, 457),
            (456, 512),
        ];
        for &(active_lo, active_hi) in boundary_windows {
            let (mut edges, bounds) = scan_base();
            let mut out = ref_strong.clone();
            probe_and_write_compact_chains_q(
                &mut edges,
                view,
                0,
                1,
                len,
                bounds,
                limits,
                2,
                5,
                CompactWriteMode::WeakMasked {
                    active_lo,
                    active_hi,
                    seg_mask: None,
                },
                &mut out,
                0,
                1,
            );
            for x in active_lo..active_hi {
                assert_eq!(
                    out[x], ref_all[x],
                    "zero-pad WeakMasked mismatch at x={x} for [{active_lo},{active_hi})"
                );
            }
            for x in 0..len {
                if x < active_lo || x >= active_hi {
                    assert_eq!(
                        out[x], ref_strong[x],
                        "WeakMasked mutated outside [{active_lo},{active_hi}) at x={x}"
                    );
                }
            }
        }

        // 2. Disjoint multi-tile `seg_mask` with gap skipping: active chunks at {1, 16, 27}
        //    (pixels 16..32, 256..272, 432..448) separated by a strong-coarse run in chunks 7..13!
        let sm_cases: &[[u64; 2]] = &[
            [(1_u64 << 1) | (1_u64 << 16) | (1_u64 << 27), 0],
            [
                (1_u64 << 0) | (1_u64 << 2) | (1_u64 << 15) | (1_u64 << 26),
                0,
            ],
            [(1_u64 << 1) | (1_u64 << 28), 0],
        ];
        for &sm in sm_cases {
            let lo_c = sm[0].trailing_zeros() as usize;
            let hi_c = 64 - sm[0].leading_zeros() as usize;
            let active_lo = lo_c * 16;
            let active_hi = (hi_c * 16).min(len);
            let (mut edges, bounds) = scan_base();
            let mut out = ref_strong.clone();
            probe_and_write_compact_chains_q(
                &mut edges,
                view,
                0,
                1,
                len,
                bounds,
                limits,
                2,
                5,
                CompactWriteMode::WeakMasked {
                    active_lo,
                    active_hi,
                    seg_mask: Some(sm),
                },
                &mut out,
                0,
                1,
            );
            for x in 0..len {
                let c = x >> 4;
                let active_chunk = ((sm[0] >> c) & 1) != 0;
                if active_chunk {
                    assert_eq!(
                        out[x], ref_all[x],
                        "seg_mask WeakMasked mismatch in active chunk c={c} x={x} sm={sm:#x?}"
                    );
                } else {
                    // Inactive gap chunk must NEVER clobber Phase-1 strong pixels!
                    if ref_strong[x] >= 32768 {
                        assert_eq!(
                            out[x], ref_strong[x],
                            "seg_mask WeakMasked clobbered strong pixel in gap chunk c={c} x={x}"
                        );
                    }
                }
            }

            // Verify single-pass `StrongPlusWeakMasked` matches `StrongOnly + WeakMasked` bit-for-bit.
            let (mut edges_fused, bounds_fused) = scan_base();
            let mut out_fused = vec![0_u16; len];
            probe_and_write_compact_chains_q(
                &mut edges_fused,
                view,
                0,
                1,
                len,
                bounds_fused,
                limits,
                2,
                5,
                CompactWriteMode::StrongPlusWeakMasked {
                    active_lo,
                    active_hi,
                    seg_mask: Some(sm),
                },
                &mut out_fused,
                0,
                1,
            );
            assert_eq!(
                out_fused, out,
                "StrongPlusWeakMasked mismatch vs StrongOnly+WeakMasked for sm={sm:#x?}"
            );
        }

        // 3. `StrongOnlyNoMask` matches `StrongOnly` bit-for-bit.
        let (mut edges_nm, bounds_nm) = scan_base();
        let mut out_nm = vec![0_u16; len];
        probe_and_write_compact_chains_q(
            &mut edges_nm,
            view,
            0,
            1,
            len,
            bounds_nm,
            limits,
            2,
            5,
            CompactWriteMode::StrongOnlyNoMask,
            &mut out_nm,
            0,
            1,
        );
        assert_eq!(
            out_nm, ref_strong,
            "StrongOnlyNoMask mismatch vs StrongOnly"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "fuzz test comparing block-pruned odd plateau row scan against full slice"
    )]
    fn scan_odd_plat_row_q_matches_full_slice_including_block_boundaries() {
        let change = 20_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let dark = 160_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let ql =
            FastLaneLimitsQ::try_new(FastLaneLimits::new(change, dark, u32::MAX), 512, 32, true)
                .expect("SDR limits");
        let lo_u = 10_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let hi_u = 240_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let mid_u = 120_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_lo_u = 170_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_hi_u = 250_u32 * LUMINANCE_UNITS_PER_CD_M2;

        let check_row = |row_u32: &[u32], extra_band_hi: Option<&[(u32, u32)]>, label: &str| {
            let width = row_u32.len();
            let block_cols = width.div_ceil(BAND_ROWS);
            let mut row_q = vec![0_i16; width];
            quantize_row(row_u32, &mut row_q);
            let mut ref_state = OddPlatState::default();
            scan_odd_plat_slice_q(
                &mut ref_state,
                row_q[0],
                &row_q,
                true,
                ql.change_m1_i16,
                ql.dark_q,
            );
            let expected = ref_state.max_streak >= 11;

            let mut band_ranges = vec![(u32::MAX, 0_u32); block_cols];
            for (x, &v) in row_u32.iter().enumerate() {
                let bx = x / BAND_ROWS;
                band_ranges[bx].0 = band_ranges[bx].0.min(v);
                band_ranges[bx].1 = band_ranges[bx].1.max(v);
            }
            if let Some(extra) = extra_band_hi {
                for (dst, &(elo, ehi)) in band_ranges.iter_mut().zip(extra) {
                    dst.0 = dst.0.min(elo);
                    dst.1 = dst.1.max(ehi);
                }
            }
            let mut rm = FastRowMajorQ::default();
            rm.prequant_band_plateau(&band_ranges, ql.change_q, ql.dark_q);
            let got = scan_odd_plat_row_q(
                &row_q,
                Some(&rm.rb_q[..block_cols]),
                &rm.rb_hot,
                ql.change_m1_i16,
                ql.dark_q,
            );
            assert_eq!(got, expected, "scan_odd_plat_row_q mismatch on {label}");
            let got_no_rb = scan_odd_plat_row_q(&row_q, None, &[], ql.change_m1_i16, ql.dark_q);
            assert_eq!(
                got_no_rb, expected,
                "scan_odd_plat_row_q(None) mismatch on {label}"
            );
        };

        // 1. Exact 16-pixel block-aligned alternating stripes (EVERY block quiet; jumps only on
        //    16*bx boundaries!). Both 10 jumps (false) and 11 jumps (true).
        for n_blocks in [11_usize, 12, 13] {
            let mut row = vec![lo_u; n_blocks * 16 + 3];
            for bx in 0..n_blocks {
                let v = if (bx & 1) == 1 { hi_u } else { lo_u };
                row[bx * 16..(bx + 1) * 16].fill(v);
            }
            row[n_blocks * 16..].fill(if (n_blocks & 1) == 1 { hi_u } else { lo_u });
            check_row(&row, None, &format!("aligned_blocks_{n_blocks}"));
        }

        // 2. Block-aligned stripes broken by a single interior pixel in quiet block 5.
        let mut broken = vec![lo_u; 14 * 16];
        for bx in 0..14 {
            let v = if (bx & 1) == 1 { hi_u } else { lo_u };
            broken[bx * 16..(bx + 1) * 16].fill(v);
        }
        broken[5 * 16 + 7] = hi_u - 5 * LUMINANCE_UNITS_PER_CD_M2; // small dip inside quiet block
        check_row(&broken, None, "broken_interior_quiet");

        // 3. Hot blocks interleaved with quiet blocks, plus bright-only (> dark_q) jumps.
        let mut mixed = vec![bright_lo_u; 255];
        for bx in 0..4 {
            let v = if (bx & 1) == 1 {
                bright_hi_u
            } else {
                bright_lo_u
            };
            mixed[bx * 16..(bx + 1) * 16].fill(v);
        }
        // Start a real 11-jump alternating streak spanning hot block 4, quiet blocks 5..10, hot 11
        for (i, slot) in mixed[64..74].iter_mut().enumerate() {
            *slot = if (i & 1) == 0 { lo_u } else { hi_u };
        }
        mixed[74..80].fill(lo_u);
        mixed[80..96].fill(hi_u);
        mixed[96..112].fill(lo_u);
        mixed[112..128].fill(hi_u);
        check_row(&mixed, None, "mixed_hot_quiet_odd_width");

        // 4. Pseudo-random fuzz across widths and band-envelope widenings (simulating other rows
        //    in the 16-row band widening `block_ranges`).
        let mut rng = 0x5EED_CAFE_1234_5678_u64;
        let mut next = || {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            rng
        };
        let palette = [lo_u, mid_u, hi_u, bright_lo_u, bright_hi_u];
        for case in 0..400_usize {
            let width = 16 + ((next() as usize) % 240);
            let mut row = Vec::with_capacity(width);
            let mut cur = palette[(next() as usize) % palette.len()];
            let mut alt = palette[(next() as usize) % palette.len()];
            while row.len() < width {
                let run = 1 + ((next() as usize) % 20);
                let pick = next() % 10;
                if pick < 7 {
                    core::mem::swap(&mut cur, &mut alt);
                } else {
                    cur = palette[(next() as usize) % palette.len()];
                }
                for _ in 0..run.min(width - row.len()) {
                    row.push(cur);
                }
            }
            let block_cols = width.div_ceil(BAND_ROWS);
            let extra: Vec<(u32, u32)> = (0..block_cols)
                .map(|_| {
                    if next().trailing_zeros() >= 2 {
                        let a = palette[(next() as usize) % palette.len()];
                        let b = palette[(next() as usize) % palette.len()];
                        (a.min(b), a.max(b))
                    } else {
                        (u32::MAX, 0)
                    }
                })
                .collect();
            check_row(&row, Some(&extra), &format!("fuzz_{case}_w{width}"));
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "PRNG fuzz test comparing plane_q filtered tie-breakers against exact oracle"
    )]
    fn plane_q_filtered_tie_breakers_match_oracle_exact() {
        let change_q = 20_u32;
        let change_u32 = change_q << 8;
        let mut rng = 0x1234_5678_9ABC_DEF0_u64;
        let mut next = || {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            rng
        };

        // 1. Differential test for `resolve_d_eq_change_q` with `plane_q: Some` vs `None`.
        for stride in [1_usize, 3, 17] {
            let steps = 40_usize;
            let len = (steps + 2) * stride;
            let mut plane = vec![0_u32; len];
            let mut pq = vec![0_i16; len];
            for case in 0..300_usize {
                let rising = (case & 1) == 0;
                let base_q = 100_u32 + ((next() as u32) % 40_000);
                let cur_rem = match case % 6 {
                    0 => 0,
                    1 => 1,
                    2 => 127,
                    3 => 128,
                    4 => 254,
                    _ => 255,
                };
                let cur_u = (base_q << 8) | cur_rem;
                let target_q_u = if rising {
                    base_q - change_q
                } else {
                    base_q + change_q
                };
                let plane_cur = steps * stride;
                plane[plane_cur] = cur_u;
                for s in 1..=steps {
                    let idx = plane_cur - s * stride;
                    let mode = next() % 5;
                    let q_u = if mode == 0 {
                        target_q_u
                    } else if rising {
                        target_q_u + 1 + ((next() as u32) % change_q)
                    } else {
                        target_q_u - 1 - ((next() as u32) % change_q)
                    };
                    let rem = (next() as u32) & 255;
                    plane[idx] = (q_u << 8) | rem;
                }
                // Guarantee at least one pixel hits exact `target_q_u` (matching `d == change_q`).
                let forced_s = 1 + ((next() as usize) % steps);
                let forced_rem = (next() as u32) & 255;
                plane[plane_cur - forced_s * stride] = (target_q_u << 8) | forced_rem;
                quantize_row(&plane, &mut pq);

                let view_q = PlaneView {
                    oracle: ExactLuminance::Plane(&plane),
                    plane_q: Some(&pq),
                };
                let view_no_q = PlaneView {
                    oracle: ExactLuminance::Plane(&plane),
                    plane_q: None,
                };
                let got_q =
                    resolve_d_eq_change_q(view_q, plane_cur, stride, steps, rising, change_u32);
                let got_no_q =
                    resolve_d_eq_change_q(view_no_q, plane_cur, stride, steps, rising, change_u32);
                assert_eq!(
                    got_q, got_no_q,
                    "resolve_d_eq_change_q mismatch stride={stride} case={case} rising={rising}"
                );
            }
        }

        // 2. Differential test for `stripe_extreme_u32` and `refine_single_edge_q_tie`.
        for stride in [1_usize, 5, 19] {
            let n = 48_usize;
            let len = n * stride + 7;
            let mut plane = vec![0_u32; len];
            let mut pq = vec![0_i16; len];
            let base = 3_usize;
            for case in 0..200_usize {
                let rising = (case & 1) == 0;
                let lo_base = (400_u32 + ((next() as u32) % 2000)) << 8;
                let hi_base = lo_base + ((30 + ((next() as u32) % 100)) << 8);
                let raw_at = 22_usize;
                for i in 0..n {
                    let v = if i < 16 {
                        if rising {
                            lo_base + ((next() as u32) % 512)
                        } else {
                            hi_base - ((next() as u32) % 512)
                        }
                    } else if i >= 30 {
                        if rising {
                            hi_base - ((next() as u32) % 512)
                        } else {
                            lo_base + ((next() as u32) % 512)
                        }
                    } else {
                        // Ramp through midpoint tie band
                        let frac = i - 16;
                        let span = hi_base - lo_base;
                        let ramp = if rising {
                            lo_base + (span * frac as u32) / 14
                        } else {
                            hi_base - (span * frac as u32) / 14
                        };
                        ramp ^ ((next() as u32) & 255)
                    };
                    plane[base + i * stride] = v;
                }
                quantize_row(&plane, &mut pq);
                let view_q = PlaneView {
                    oracle: ExactLuminance::Plane(&plane),
                    plane_q: Some(&pq),
                };
                let view_no_q = PlaneView {
                    oracle: ExactLuminance::Plane(&plane),
                    plane_q: None,
                };
                for is_light in [false, true] {
                    let a = stripe_extreme_u32(view_q, base, stride, 2, 24, is_light);
                    let b = stripe_extreme_u32(view_no_q, base, stride, 2, 24, is_light);
                    assert_eq!(
                        a, b,
                        "stripe_extreme_u32 mismatch stride={stride} case={case}"
                    );
                }
                let mk_edges = || {
                    let mut end_edge = EdgeQ::new(n, !rising, i16::MIN, i16::MIN);
                    end_edge.mark_refined();
                    let mut e = vec![
                        EdgeQ::sentinel_start(),
                        EdgeQ::new(
                            raw_at,
                            rising,
                            pq[base + raw_at * stride],
                            pq[base + (raw_at - 1) * stride],
                        ),
                        end_edge,
                    ];
                    e[0].set_at_refined(0);
                    e
                };
                let mut e_q = mk_edges();
                let mut e_no_q = mk_edges();
                refine_single_edge_q_tie(&mut e_q, view_q, base, stride, 1);
                refine_single_edge_q_tie(&mut e_no_q, view_no_q, base, stride, 1);
                assert_eq!(
                    e_q[1].at(),
                    e_no_q[1].at(),
                    "refine_single_edge_q_tie mismatch stride={stride} case={case} rising={rising}"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "verifies Tier-2 raw_mask gate on diverged lanes against scalar scan"
    )]
    fn tier2_raw_mask_gate_diverged_lanes_bit_exact() {
        // Construct a PAIR=true frame where 5..8 columns in an 8-column chunk are STATE_DIVERGED
        // (wake_mask has many bits set) while raw_mask has 0, 1, 2, 3, or 4 bits set, and verify
        // 100% bit-exactness against scalar `scan_line_pair_fast`.
        let width = 64_usize;
        let height = 96_usize;
        let change = 20_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let wide_dark = 160_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let peer_dark = 80_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let limits = FastLaneLimits::new(change, wide_dark, peer_dark);
        let ql = FastLaneLimitsQ::try_new(limits, width, height, true).expect("SDR limits");

        let mut plane = vec![100_u32 * LUMINANCE_UNITS_PER_CD_M2; width * height];
        let mut rng = 0xD1AE_46ED_5555_AAAA_u64;
        let mut next = || {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            rng
        };
        // Drive columns into STATE_DIVERGED early (between peer_dark=80 and wide_dark=160),
        // then create chunks with varying raw_mask popcount (0..8) alongside diverged wake_mask.
        for x in 0..width {
            let group_mode = (x / 8) % 4;
            for y in 0..height {
                let v = if y < 12 {
                    // Diverge lanes 0..6 of each 8-col group on wide-only crossings (100 <-> 140)
                    if (x & 7) < 6 && ((y / 2) & 1) == 1 {
                        140_u32 * LUMINANCE_UNITS_PER_CD_M2
                    } else {
                        100_u32 * LUMINANCE_UNITS_PER_CD_M2
                    }
                } else {
                    // Trigger varying subsets of raw crossings + peer wakeups (< 80)
                    let trigger_lane = (x & 7) < (group_mode + 1) * 2;
                    let phase = (y / 3 + x) & 3;
                    if trigger_lane && phase == 0 {
                        30_u32 * LUMINANCE_UNITS_PER_CD_M2
                    } else if trigger_lane && phase == 2 {
                        150_u32 * LUMINANCE_UNITS_PER_CD_M2
                    } else {
                        (90 + ((next() as u32) % 60)) * LUMINANCE_UNITS_PER_CD_M2
                    }
                };
                plane[y * width + x] = v;
            }
        }
        let mut pq = vec![0_i16; width * height];
        quantize_row(&plane, &mut pq);

        for use_pq in [false, true] {
            let view = PlaneView {
                oracle: ExactLuminance::Plane(&plane),
                plane_q: use_pq.then_some(pq.as_slice()),
            };
            let row_g = vec![true; height.div_ceil(BAND_ROWS)];
            let col_g = vec![true; width.div_ceil(BAND_ROWS)];
            let diag_g = vec![true; (width + height - 1).div_ceil(BAND_ROWS)];
            let mut rm = FastRowMajorQ::default();
            scan_all4_full_q::<true>(
                view, width, height, ql, None, 0, true, true, true, true, &row_g, &col_g, &diag_g,
                &diag_g, false, &mut rm,
            );

            // Compare every column's wide & peer edges against scalar `scan_row_q::<true>`.
            let mut col_buf = vec![0_u32; height];
            let mut ref_lane = HotLaneQ::default();
            let mut ref_peer_pool = Vec::new();
            for x in 0..width {
                for y in 0..height {
                    col_buf[y] = plane[y * width + x];
                }
                let col_view = PlaneView {
                    oracle: ExactLuminance::Plane(&col_buf),
                    plane_q: None,
                };
                ref_lane.reset_if_dirty();
                ref_peer_pool.clear();
                let _ = scan_row_q::<true>(
                    col_view,
                    0,
                    height,
                    None,
                    ql,
                    &mut ref_lane,
                    &mut ref_peer_pool,
                );
                let lane = &rm.col_lanes[x];
                assert!(!lane.ambig && !ref_lane.ambig, "unexpected ambig col {x}");
                let got_w: Vec<(usize, bool)> = lane
                    .edges
                    .iter()
                    .skip(1)
                    .map(|e| (e.at(), e.rising()))
                    .collect();
                let exp_w: Vec<(usize, bool)> = ref_lane
                    .edges
                    .iter()
                    .skip(1)
                    .map(|e| (e.at(), e.rising()))
                    .collect();
                assert_eq!(got_w, exp_w, "wide col {x} mismatch use_pq={use_pq}");

                let peer_edges = if lane.peer_idx == u32::MAX {
                    &lane.edges
                } else {
                    &rm.peer_pool[lane.peer_idx as usize].edges
                };
                let exp_peer_edges = if ref_lane.peer_idx == u32::MAX {
                    &ref_lane.edges
                } else {
                    &ref_peer_pool[ref_lane.peer_idx as usize].edges
                };
                let got_p: Vec<(usize, bool)> = peer_edges
                    .iter()
                    .skip(1)
                    .map(|e| (e.at(), e.rising()))
                    .collect();
                let exp_p: Vec<(usize, bool)> = exp_peer_edges
                    .iter()
                    .skip(1)
                    .map(|e| (e.at(), e.rising()))
                    .collect();
                assert_eq!(got_p, exp_p, "peer col {x} mismatch use_pq={use_pq}");
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        reason = "differential test for compact stride-3 complement diagonals across frame sizes"
    )]
    fn compact_stride3_comp_diags_match_full_reference_bit_exact() {
        let change = 20_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let peer_dark = 160_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;
        let wide_dark_capped = 220_u32 * LUMINANCE_UNITS_PER_CD_M2 - 1;

        let build_block_ranges =
            |plane: &[u32], width: usize, height: usize| -> (Vec<(u32, u32)>, usize) {
                let block_cols = width.div_ceil(BAND_ROWS);
                let block_rows = height.div_ceil(BAND_ROWS);
                let mut ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
                for y in 0..height {
                    let by = y / BAND_ROWS;
                    for x in 0..width {
                        let bx = x / BAND_ROWS;
                        let v = plane[y * width + x];
                        let slot = &mut ranges[by * block_cols + bx];
                        slot.0 = slot.0.min(v);
                        slot.1 = slot.1.max(v);
                    }
                }
                (ranges, block_cols)
            };

        let mut rng = 0x225B_D1A6_5721_DE03_u64;
        let mut next = || {
            rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            rng
        };

        // Include full 1920x1080, 320x180, 113x79, and small/edge dimensions.
        let cases: &[(usize, usize, bool)] = &[
            (1920, 1080, true),
            (320, 180, false),
            (113, 79, false),
            (41, 37, false),
            (16, 17, false),
            (15, 19, false),
        ];

        for &(width, height, is_full_hd) in cases {
            let n_diag = width + height - 1;
            let diag_groups_len = n_diag.div_ceil(BAND_ROWS);
            let mut plane = vec![0_u32; width * height];
            for y in 0..height {
                for x in 0..width {
                    let bx = x / BAND_ROWS;
                    let by = y / BAND_ROWS;
                    // Mix flat quiet blocks, non-flat quiet blocks (including isolated hot blocks
                    // in the middle of a 24-diag 3-block span), bright (> 160) diverged oscillations,
                    // exact `d == change_q` quantized tie-breaks, and dense multi-crossing strips.
                    let v = match (bx * 3 + by * 5) % 6 {
                        0 => 55_u32 * LUMINANCE_UNITS_PER_CD_M2,
                        1 => (55 + ((next() as u32) % 10)) * LUMINANCE_UNITS_PER_CD_M2,
                        2 => {
                            // Bright (> 160) oscillation that diverges wide vs peer, then drops < 160.
                            if y < height / 2 {
                                if (usize::midpoint(x, y) & 1) == 0 {
                                    170_u32 * LUMINANCE_UNITS_PER_CD_M2
                                } else {
                                    215_u32 * LUMINANCE_UNITS_PER_CD_M2
                                }
                            } else if (((x + y) / 3) & 1) == 0 {
                                35_u32 * LUMINANCE_UNITS_PER_CD_M2
                            } else {
                                205_u32 * LUMINANCE_UNITS_PER_CD_M2
                            }
                        }
                        3 => {
                            // Exact `d == change_q` tie-break boundaries along both DR and DL.
                            let base =
                                48_u32 * LUMINANCE_UNITS_PER_CD_M2 + (((x + y) as u32 * 41) & 255);
                            match (x.wrapping_sub(y)) % 4 {
                                0 => base,
                                1 => base + change - 1,
                                2 => base + change,
                                _ => base + change + 1,
                            }
                        }
                        4 => {
                            // Sharp alternating stripes crossing both DR and DL diagonals.
                            if ((x ^ y) & 2) == 0 {
                                25_u32 * LUMINANCE_UNITS_PER_CD_M2
                            } else {
                                195_u32 * LUMINANCE_UNITS_PER_CD_M2
                            }
                        }
                        _ => {
                            let step = ((next() as u32) % 240) * LUMINANCE_UNITS_PER_CD_M2;
                            step + ((next() as u32) & 255)
                        }
                    };
                    plane[y * width + x] = v;
                }
            }
            let mut pq = vec![0_i16; width * height];
            quantize_row(&plane, &mut pq);
            let (block_ranges, block_cols) = build_block_ranges(&plane, width, height);

            let dr_patterns: Vec<Vec<bool>> = if is_full_hd {
                vec![
                    vec![true; diag_groups_len],
                    (0..diag_groups_len).map(|g| g % 3 != 1).collect(),
                ]
            } else {
                vec![
                    vec![true; diag_groups_len],
                    (0..diag_groups_len).map(|g| g % 2 == 0).collect(),
                    (0..diag_groups_len)
                        .map(|g| g % 3 == 2 || g + 1 == diag_groups_len)
                        .collect(),
                ]
            };
            let dl_patterns: Vec<Vec<bool>> = if is_full_hd {
                vec![
                    vec![true; diag_groups_len],
                    (0..diag_groups_len).map(|g| g % 2 == 1).collect(),
                ]
            } else {
                vec![
                    vec![true; diag_groups_len],
                    (0..diag_groups_len).map(|g| g % 2 == 1).collect(),
                    (0..diag_groups_len).map(|g| g % 3 == 0 || g == 0).collect(),
                ]
            };

            let limit_configs: Vec<(bool, FastLaneLimits)> = if is_full_hd {
                vec![
                    (false, FastLaneLimits::new(change, peer_dark, u32::MAX)),
                    (
                        true,
                        FastLaneLimits::new(change, wide_dark_capped, peer_dark),
                    ),
                ]
            } else {
                vec![
                    (false, FastLaneLimits::new(change, peer_dark, u32::MAX)),
                    (
                        true,
                        FastLaneLimits::new(change, wide_dark_capped, peer_dark),
                    ),
                    (true, FastLaneLimits::new(change, u32::MAX, peer_dark)),
                ]
            };

            for (pair, raw_lim) in limit_configs {
                let ql =
                    FastLaneLimitsQ::try_new(raw_lim, width, height, true).expect("SDR limits");
                let mut split_rm = FastRowMajorQ::default();
                let mut ref_rm = FastRowMajorQ::default();

                for (gi, (dr_g, dl_g)) in dr_patterns.iter().zip(dl_patterns.iter()).enumerate() {
                    let dr_active: Vec<bool> = (0..n_diag)
                        .map(|d| {
                            let line_index = if d >= height - 1 {
                                d - (height - 1)
                            } else {
                                width + (height - 2 - d)
                            };
                            dr_g[line_index / BAND_ROWS]
                        })
                        .collect();
                    let dl_active: Vec<bool> = (0..n_diag).map(|d| dl_g[d / BAND_ROWS]).collect();

                    let pq_modes: &[bool] = if is_full_hd { &[true] } else { &[false, true] };
                    let br_modes: &[bool] = if is_full_hd { &[true] } else { &[false, true] };
                    for &use_pq in pq_modes {
                        let view = PlaneView {
                            oracle: ExactLuminance::Plane(&plane),
                            plane_q: use_pq.then_some(pq.as_slice()),
                        };
                        for &use_blocks in br_modes {
                            let br = use_blocks.then_some(block_ranges.as_slice());
                            let bc = if use_blocks { block_cols } else { 0 };
                            if pair {
                                scan_all4_full_q::<true>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    false,
                                    &mut ref_rm,
                                );
                                scan_all4_sampled_q::<true>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    &mut split_rm,
                                );
                                scan_cols_and_diags_complement_q::<true>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    &mut split_rm,
                                );
                            } else {
                                scan_all4_full_q::<false>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    false,
                                    &mut ref_rm,
                                );
                                scan_all4_sampled_q::<false>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    &mut split_rm,
                                );
                                scan_cols_and_diags_complement_q::<false>(
                                    view,
                                    width,
                                    height,
                                    ql,
                                    br,
                                    bc,
                                    false,
                                    false,
                                    true,
                                    true,
                                    &[],
                                    &[],
                                    dr_g,
                                    dl_g,
                                    &mut split_rm,
                                );
                            }

                            for d in 0..n_diag {
                                if dr_active[d] {
                                    assert_eq!(
                                        split_rm.dr_lanes[d].ambig, ref_rm.dr_lanes[d].ambig,
                                        "dr ambig {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    assert_eq!(
                                        split_rm.dr_lanes[d].edges, ref_rm.dr_lanes[d].edges,
                                        "dr edges {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    assert_eq!(
                                        (split_rm.dr_lo[d], split_rm.dr_hi[d]),
                                        (ref_rm.dr_lo[d], ref_rm.dr_hi[d]),
                                        "dr bounds {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    if pair {
                                        let s_p: &[EdgeQ] =
                                            if split_rm.dr_lanes[d].peer_idx == u32::MAX {
                                                &split_rm.dr_lanes[d].edges
                                            } else {
                                                &split_rm.peer_pool
                                                    [split_rm.dr_lanes[d].peer_idx as usize]
                                                    .edges
                                            };
                                        let r_p: &[EdgeQ] = if ref_rm.dr_lanes[d].peer_idx
                                            == u32::MAX
                                        {
                                            &ref_rm.dr_lanes[d].edges
                                        } else {
                                            &ref_rm.peer_pool[ref_rm.dr_lanes[d].peer_idx as usize]
                                                .edges
                                        };
                                        assert_eq!(
                                            s_p, r_p,
                                            "dr peer {width}x{height} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                        );
                                    }
                                }
                                if dl_active[d] {
                                    assert_eq!(
                                        split_rm.dl_lanes[d].ambig, ref_rm.dl_lanes[d].ambig,
                                        "dl ambig {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    assert_eq!(
                                        split_rm.dl_lanes[d].edges, ref_rm.dl_lanes[d].edges,
                                        "dl edges {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    assert_eq!(
                                        (split_rm.dl_lo[d], split_rm.dl_hi[d]),
                                        (ref_rm.dl_lo[d], ref_rm.dl_hi[d]),
                                        "dl bounds {width}x{height} pair={pair} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                    );
                                    if pair {
                                        let s_p: &[EdgeQ] =
                                            if split_rm.dl_lanes[d].peer_idx == u32::MAX {
                                                &split_rm.dl_lanes[d].edges
                                            } else {
                                                &split_rm.peer_pool
                                                    [split_rm.dl_lanes[d].peer_idx as usize]
                                                    .edges
                                            };
                                        let r_p: &[EdgeQ] = if ref_rm.dl_lanes[d].peer_idx
                                            == u32::MAX
                                        {
                                            &ref_rm.dl_lanes[d].edges
                                        } else {
                                            &ref_rm.peer_pool[ref_rm.dl_lanes[d].peer_idx as usize]
                                                .edges
                                        };
                                        assert_eq!(
                                            s_p, r_p,
                                            "dl peer {width}x{height} gi={gi} pq={use_pq} br={use_blocks} d={d}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive parity test for div_q16_by_intervals and in_band_fine_q"
    )]
    fn div_q16_by_intervals_and_in_band_fine_q_exact_parity() {
        const FINE_UNIT: u64 = PERIOD_UNITS / (CHAIN_PERIOD_UNITS as u64);
        assert_eq!(FINE_UNIT, 16);

        // 1. Verify `div_q16_by_intervals` (using `RECIP_U32`) against exact `q16 / intervals`
        // for all `intervals in 1..=64` and boundary `q16` values.
        for intervals in 1_u64..=64 {
            for q16 in 0_u64..=256 {
                assert_eq!(
                    div_q16_by_intervals(q16, intervals),
                    q16 / intervals,
                    "q16={q16} intervals={intervals}"
                );
            }
            let anchors = [
                1_u64,
                16,
                255,
                256,
                4096,
                65_535,
                65_536,
                1 << 20,
                (1_u64 << 26) / intervals,
                ((1_u64 << 26) - 1) / intervals,
                (1_u64 << 26) - 1,
                1_u64 << 26,
                (1_u64 << 26) + 1,
                u64::from(u32::MAX),
                u64::MAX / 2,
                u64::MAX,
            ];
            for &a in &anchors {
                for delta in [-2_i64, -1, 0, 1, 2] {
                    let q16 = if delta < 0 {
                        a.saturating_sub(delta.unsigned_abs())
                    } else {
                        a.saturating_add(delta.cast_unsigned())
                    };
                    assert_eq!(
                        div_q16_by_intervals(q16, intervals),
                        q16 / intervals,
                        "anchor q16={q16} intervals={intervals}"
                    );
                }
                if let Some(m) = a.checked_mul(intervals) {
                    for delta in [-2_i64, -1, 0, 1, 2] {
                        let q16 = if delta < 0 {
                            m.saturating_sub(delta.unsigned_abs())
                        } else {
                            m.saturating_add(delta.cast_unsigned())
                        };
                        assert_eq!(
                            div_q16_by_intervals(q16, intervals),
                            q16 / intervals,
                            "multiple q16={q16} intervals={intervals}"
                        );
                    }
                }
            }
        }

        // 2. Verify division-free `in_band_fine_q` against `in_band_q` + `FINE_UNIT * (period + 1) > band_finest`.
        let step_values = [PERIOD_UNITS, 362_u64];
        let finest_values = [
            0_u64,
            1,
            15,
            16,
            17,
            31,
            32,
            33,
            255,
            256,
            257,
            1024,
            4095,
            4096,
            16 * u64::from(u16::MAX),
            16 * (u64::from(u16::MAX) + 1) - 1,
            16 * (u64::from(u16::MAX) + 1),
            u64::MAX,
        ];
        let min_intervals = 2 * crate::pattern::scan::LEAST_PAIRS - 1;
        for intervals in min_intervals..=64 {
            let length = intervals + 1;
            for &step in &step_values {
                for &band_finest in &finest_values {
                    // Build spans around the exact fine threshold and coarsest boundary.
                    let fine_thresh = band_finest >> 4;
                    let approx_span = usize::try_from(
                        fine_thresh
                            .saturating_mul(intervals as u64)
                            .saturating_mul(8)
                            / step,
                    )
                    .unwrap_or(10_000)
                    .min(16_000);
                    let spans = [
                        1_usize,
                        2,
                        intervals,
                        approx_span.saturating_sub(2).max(1),
                        approx_span.saturating_sub(1).max(1),
                        approx_span.max(1),
                        approx_span.saturating_add(1).min(16_383),
                        approx_span.saturating_add(2).min(16_383),
                        16_383,
                    ];
                    let limits = ChainLimits {
                        step,
                        coarsest: 16 * 1000 * PERIOD_UNITS,
                        longest: 16_383,
                    };
                    for &span in &spans {
                        for cut in [[false, false], [true, false], [false, true], [true, true]] {
                            let start = 0_usize;
                            let end = length - 1 + usize::from(cut[0]) + usize::from(cut[1]);
                            let first = start + usize::from(cut[0]);
                            let last = end - usize::from(cut[1]);
                            let mut edges = vec![EdgeQ::new(0, false, 0, 0); end + 1];
                            edges[first] = EdgeQ::new(0, true, 0, 0);
                            edges[last] = EdgeQ::new(span, false, 0, 0);
                            let expected = in_band_q(&edges, start, end, cut, limits).map(
                                |(pairs, period)| {
                                    (pairs, FINE_UNIT * (u64::from(period) + 1) > band_finest)
                                },
                            );
                            let got = in_band_fine_q(&edges, start, end, cut, limits, band_finest);
                            assert_eq!(
                                got, expected,
                                "intervals={intervals} step={step} finest={band_finest} span={span} cut={cut:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mark_fine_tiles_segment_side16_matches_general() {
        for (width, height) in [(64_usize, 64_usize), (97, 73), (1920, 1080)] {
            let tile_cols = width.div_ceil(16);
            let tile_rows = height.div_ceil(16);
            let words = (tile_cols * tile_rows).div_ceil(64);
            let mut fast = vec![0_u64; words];
            let mut general = vec![0_u64; words];
            let mut check = |pos_start: usize,
                             pos_end: usize,
                             dir: u8,
                             line_row: usize,
                             line_col: usize| {
                fast.fill(0);
                general.fill(0);
                mark_fine_tiles_segment(
                    pos_start, pos_end, dir, line_row, line_col, 16, tile_cols, &mut fast,
                );
                if pos_start < pos_end {
                    mark_fine_tiles_segment_general(
                        pos_start,
                        pos_end,
                        dir,
                        line_row,
                        line_col,
                        16,
                        tile_cols,
                        &mut general,
                    );
                }
                assert_eq!(
                    fast, general,
                    "{width}x{height} dir={dir} row={line_row} col={line_col} [{pos_start}..{pos_end})"
                );
            };
            // Rows (dir = 0) & Columns (dir = 1)
            for &r in &[0, 1, 15, 16, 17, height / 2, height - 1] {
                for &(a, b) in &[(0, 0), (5, 5), (0, 1), (15, 16), (15, 17), (3, width)] {
                    check(a, b, 0, r, 0);
                }
            }
            for &c in &[0, 1, 15, 16, 17, width / 2, width - 1] {
                for &(a, b) in &[(0, 0), (5, 5), (0, 1), (15, 16), (15, 17), (3, height)] {
                    check(a, b, 1, 0, c);
                }
            }
            // DownRight (dir = 2)
            for &(r0, c0) in &[(0, 0), (0, 15), (0, 16), (15, 0), (16, 0), (13, 19)] {
                if r0 < height && c0 < width {
                    let max_len = (height - r0).min(width - c0);
                    for &(a, b) in &[
                        (0, 0),
                        (0, 1),
                        (0, max_len),
                        (1.min(max_len), (17).min(max_len)),
                        (15.min(max_len), max_len),
                    ] {
                        check(a, b, 2, r0, c0);
                    }
                }
            }
            // DownLeft (dir = 3)
            for &(r0, c0) in &[
                (0, width - 1),
                (0, 15),
                (0, 16),
                (0, 31),
                (15, width - 1),
                (16, width - 1),
                (13, 35.min(width - 1)),
            ] {
                if r0 < height && c0 < width {
                    let max_len = (height - r0).min(c0 + 1);
                    for &(a, b) in &[
                        (0, 0),
                        (0, 1),
                        (0, max_len),
                        (1.min(max_len), (17).min(max_len)),
                        (15.min(max_len), max_len),
                    ] {
                        check(a, b, 3, r0, c0);
                    }
                }
            }
        }
    }

    #[test]
    fn pack_16_bools_watch_unpack_parity() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        for iter in 0..512_u32 {
            let mut wb = [0_u8; 8];
            if iter < 8 {
                wb[iter as usize] = 1;
            } else if iter < 16 {
                wb[(iter - 8) as usize] = 2;
            } else if iter < 24 {
                wb[(iter - 16) as usize] = 3;
            } else if iter == 24 {
                wb = [0; 8];
            } else if iter == 25 {
                wb = [0xFF; 8];
            } else {
                for b in &mut wb {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    *b = ((seed >> 56) & 3) as u8;
                }
            }
            let mut flags = [false; 16];
            let mut exp_w2 = 0_u32;
            let mut exp_w1 = 0_u32;
            for k in 0..8 {
                flags[k] = (wb[k] & 2) != 0;
                flags[8 + k] = (wb[k] & 1) != 0;
                exp_w2 |= u32::from((wb[k] & 2) != 0) << k;
                exp_w1 |= u32::from((wb[k] & 1) != 0) << k;
            }
            let packed = pack_16_bools(flags);
            assert_eq!(packed & 0xFF, exp_w2, "w2 mismatch iter={iter} wb={wb:?}");
            assert_eq!(packed >> 8, exp_w1, "w1 mismatch iter={iter} wb={wb:?}");
        }
    }
}

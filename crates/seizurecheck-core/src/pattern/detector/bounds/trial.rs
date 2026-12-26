//! Throwaway: what a tighter bound could settle, frame by frame, against the exact map.
#![allow(clippy::all, clippy::pedantic, missing_docs)]
use super::*;
use std::cell::RefCell;
use std::fmt::Write as _;

thread_local! { static S: RefCell<PreScanScratch> = RefCell::new(PreScanScratch::default()); }

struct Bits { words: usize, w: Vec<u64> }
/// Which lines are read: rows, columns, both diagonals by their lane.
#[derive(Clone)]
struct Read { sets: [Vec<bool>; 4], squares: Option<Vec<bool>> }

fn window(set: &[u64], from: usize, out: &mut [u64]) {
    let (w, b) = (from / 64, from % 64);
    for (i, o) in out.iter_mut().enumerate() {
        let lo = set.get(w + i).copied().unwrap_or(0) >> b;
        let hi = if b == 0 { 0 } else { set.get(w + i + 1).copied().unwrap_or(0) << (64 - b) };
        *o = lo | hi;
    }
}
fn pack(set: &[bool]) -> Vec<u64> {
    let mut v = vec![0_u64; set.len().div_ceil(64) + 1];
    for (i, &b) in set.iter().enumerate() { if b { v[i / 64] |= 1 << (i % 64); } }
    v
}
struct Bound { total: u64, cap: u64, known_total: u64, tile: Vec<u32>, known: Vec<u32> }

/// The most pixels that can stay on the map, given the stripes on the lines read. `today`: with the masks and the
/// formula of the program as it is; otherwise with everything the lines read say.
fn bound(s: &[Bits; 4], read: &Read, width: usize, height: usize, today: bool) -> Bound {
    let words = s[0].words;
    let last = if width % 64 == 0 { !0 } else { (1_u64 << (width % 64)) - 1 };
    let cols = pack(&read.sets[1]); let dr = pack(&read.sets[2]); let dl = pack(&read.sets[3]);
    let tc = width.div_ceil(16); let tr = height.div_ceil(16);
    let mut ok: [Vec<u64>; 4] = std::array::from_fn(|_| vec![0; words * (height + 2)]);
    let mut st: [Vec<u64>; 4] = std::array::from_fn(|_| vec![0; words * (height + 2)]);
    let mut un_any = vec![0_u64; words * height];
    let mut r = vec![0_u64; words];
    for y in 0..height {
        for d in 0..4 {
            match d {
                0 => r.fill(if read.sets[0][y] { !0 } else { 0 }),
                1 => r.copy_from_slice(&cols[..words]),
                2 => window(&dr, height - 1 - y, &mut r),
                _ => window(&dl, y, &mut r),
            }
            if let Some(q) = &read.squares {
                for x in 0..tc { if q[(y / 16) * tc + x] { r[x / 4] |= 0xffff_u64 << (16 * (x % 4)); } }
            }
            for k in 0..words {
                let m = if k + 1 == words { last } else { !0 };
                let v = s[d].w[y * words + k] & r[k] & m;
                let un = !r[k] & m;
                st[d][(y + 1) * words + k] = v;
                ok[d][(y + 1) * words + k] = if today { v } else { v | un };
                un_any[y * words + k] |= un;
            }
        }
    }
    let mut a = vec![0_u32; tc * tr]; let mut cap = vec![0_u32; tc * tr]; let mut known = vec![0_u32; tc * tr];
    let right = |v: &[u64], y1: usize, k: usize| -> u64 { (v[y1 * words + k] >> 1) | if k + 1 < words { v[y1 * words + k + 1] << 63 } else { 0 } };
    for y in 0..height {
        let c = y + 1;
        for k in 0..words {
            let at = c * words + k;
            let kn = st[0][at] | st[1][at] | st[2][at] | st[3][at];
            let (d0, d1, d2, d3) = (&ok[0], &ok[1], &ok[2], &ok[3]);
            let below = c * words + words + k; let above = c * words - words + k;
            let (n0, n1, n2, n3) = (d0[below], right(d1, c, k), right(d2, c - 1, k) | right(d2, c, k) | d2[above], right(d3, c + 1, k) | right(d3, c, k) | d3[below]);
            let agree = if today {
                // a pixel read with stripes, or one beside it whose own line is not read
                kn | (n0 & if read.sets[0][y] { 0 } else { !0 }) | n1 & !cols[k] | n2 & un_diag(&dr, height - 1 - y, k) | n3 & un_diag(&dl, y, k)
            } else {
                d0[at] & n0 | d1[at] & n1 | d2[at] & n2 | d3[at] & n3
            };
            let all = kn | un_any[y * words + k];
            for q in 0..4 {
                let x = k * 4 + q; if x >= tc { break; }
                let t = (y / 16) * tc + x; let f = |v: u64| ((v >> (16 * q)) & 0xffff).count_ones();
                a[t] += f(agree); cap[t] += f(all); known[t] += f(kn);
            }
        }
    }
    let mut tile = vec![0_u32; tc * tr]; let mut total = 0_u64;
    for ty in 0..tr { for tx in 0..tc {
        let t = ty * tc + tx; let mut best = 0_i64;
        if today {
            let mut n = 0; each(tx, ty, tc, tr, |q| n = n.max(a[q]));
            let area = (16.min(height - ty * 16) * 16.min(width - tx * 16)) as i64;
            if a[t] | n != 0 { best = ((10 * i64::from(a[t]) + 3 * i64::from(n)) / 7).min(area); }
        } else {
            let (at, kt) = (i64::from(a[t]), i64::from(known[t]));
            if 10 * at >= 7 * kt { best = 10 * at / 7; }
            each(tx, ty, tc, tr, |q| {
                let (aq, kq) = (i64::from(a[q]), i64::from(known[q]));
                if aq > 0 && 10 * aq >= 7 * kq { best = best.max((10 * at + 3 * aq).min(10 * at + 10 * aq - 7 * kq) / 7); }
            });
            best = best.min(i64::from(cap[t]));
            if best < kt { best = 0; }
        }
        tile[t] = best as u32; total += best as u64;
    } }
    Bound { total, cap: cap.iter().map(|&v| u64::from(v)).sum(), known_total: known.iter().map(|&v| u64::from(v)).sum(), tile, known }
}
fn un_diag(set: &[u64], from: usize, k: usize) -> u64 { let mut o = [0_u64]; window_at(set, from, k, &mut o); !o[0] }
fn window_at(set: &[u64], from: usize, k: usize, out: &mut [u64; 1]) { window(set, from + 64 * k, out); }
fn each(tx: usize, ty: usize, tc: usize, tr: usize, mut f: impl FnMut(usize)) {
    for y in ty.saturating_sub(1)..=(ty + 1).min(tr - 1) { for x in tx.saturating_sub(1)..=(tx + 1).min(tc - 1) { if (x, y) != (tx, ty) { f(y * tc + x); } } }
}

pub(crate) fn run(what: &str, luminance: &BoundPlane, width: usize, critical: crate::rule_set::CriticalDifference, band: &crate::pattern::Band, least: u8, exempt: bool, blocks: &[(u32, u32)], limit: u64) {
    let view = luminance.as_view(); let height = luminance.len() / width;
    if band.tile != 16 || Projection::find_view(view, width, band, Some(blocks)).is_some() { crate::pattern::count::line(&format!("E {what} other\n")); return; }
    S.with_borrow_mut(|scratch| {
        let lines = scratch.bound_lines.get_or_insert_with(|| scan::BoundLines::new(width, height));
        scratch.edge_cache[0].reset(lines); lines.invalidate_rm_q();
        let _ = scan::compact_planes(&mut scratch.compact, width, view, critical, band, &scratch.edge_cache[0], lines, least, exempt, None, Some(blocks), None, Some(&mut scratch.fine_mask), true, None);
        let tiles = Tiles::new(band.tile, width, height);
        let rule = MapRule { strong_pairs: least, finest: band.finest, checkerboards_exempt: exempt, dot_pitch: None };
        let (dropped, mapped, _) = frame_map::compact_presence(&scratch.compact, tiles, width, rule, &mut None, &[], Some(scratch.fine_mask.as_slice()), false);
        let loose = MapRule { checkerboards_exempt: false, ..rule };
        let (d2, m2, _) = frame_map::compact_presence(&scratch.compact, tiles, width, loose, &mut None, &[], Some(scratch.fine_mask.as_slice()), false);
        crate::pattern::count::line(&format!("F {what} {limit} | {mapped} {} {} {} | {m2} {}\n", dropped.either, dropped.incoherent, dropped.two_directional, d2.either));
        if std::env::var_os("SC_FULL_TRIAL").is_none() { return; }
        let planes: &[Vec<u16>; 4] = &scratch.compact;
        let words = width.div_ceil(64);
        let min_fine = frame_map::compact_min_period(band.finest);
        let mut s: [Bits; 4] = std::array::from_fn(|_| Bits { words, w: vec![0; words * height] });
        let (mut covered, mut fine) = (0_u64, 0_u64);
        for y in 0..height { for x in 0..width {
            let p = y * width + x; let v: [u16; 4] = std::array::from_fn(|d| planes[d][p]);
            if (v[0] | v[1] | v[2] | v[3]) < 32768 { continue; }
            covered += 1; let mut best = u16::MAX;
            for d in 0..4 { if v[d] >= 32768 { s[d].w[y * words + x / 64] |= 1 << (x % 64); best = best.min(v[d] & 0x3fff); } }
            fine += u64::from(best >= min_fine);
        } }
        let n = width + height - 1;
        let set = |rows: fn(usize) -> bool, cols: fn(usize) -> bool, dia: fn(usize) -> bool| Read { sets: [(0..height).map(rows).collect(), (0..width).map(cols).collect(), (0..n).map(dia).collect(), (0..n).map(dia).collect()], squares: None };
        let e = |i: usize| i % 2 == 0; let third = |i: usize| i % 3 != 2; let q = |i: usize| i % 4 != 3; let dq = |i: usize| i % 6 != 5; let all = |_: usize| true;
        let half = set(e, e, third);
        let today = bound(&s, &half, width, height, true); let b = bound(&s, &half, width, height, false);
        let mut o = format!("E {what} {limit} | {mapped} {} {} {} {covered} {fine} | {} {}", dropped.either, dropped.incoherent, dropped.two_directional, today.total, b.total);
        for r in [set(q, q, dq), set(all, e, third), set(all, all, third), set(e, e, all), set(all, all, all)] { let _ = write!(o, " {}", bound(&s, &r, width, height, false).total); }
        // by place: the tiles with the most to lose first
        let mut order: Vec<usize> = (0..b.tile.len()).filter(|&t| b.tile[t] > b.known[t] || b.tile[t] > 0).collect(); let open = order.len();
        order.sort_by_key(|&t| std::cmp::Reverse(b.tile[t].saturating_sub(b.known[t]) * 512 + b.tile[t]));
        let tc = width.div_ceil(16);
        let len = |d: usize, i: usize| match d { 0 => width, 1 => height, _ => (i + 1).min(n - i).min(width).min(height) };
        let unread: u64 = (0..4).map(|d| half.sets[d].iter().enumerate().filter(|(_, v)| !**v).map(|(i, _)| len(d, i) as u64).sum::<u64>()).sum();
        let _ = write!(o, " | {open}");
        for squares in [false, true] {
            let mut found = (101_usize, 0_u64);
            if b.total > limit { for pc in [1, 2, 4, 7, 10, 15, 20, 30, 40, 50, 65, 80, 100] {
                let mut r = half.clone(); let take = (open * pc).div_ceil(100);
                let share = if squares {
                    let mut m = vec![false; b.tile.len()]; for &t in &order[..take] { m[t] = true; }
                    let c = m.iter().filter(|v| **v).count() as u64; let l = m.len() as u64; r.squares = Some(m); 1000 * c / l
                } else {
                    for &t in &order[..take] { let (y0, x0) = (t / tc * 16, t % tc * 16);
                        for i in 0..16 { if y0 + i < height { r.sets[0][y0 + i] = true; } if x0 + i < width { r.sets[1][x0 + i] = true; } }
                        for i in 0..31 { let a = (height - 1 + x0 + i).wrapping_sub(y0 + 15); if a < n { r.sets[2][a] = true; } if x0 + y0 + i < n { r.sets[3][x0 + y0 + i] = true; } } }
                    let now: u64 = (0..4).map(|d| r.sets[d].iter().zip(&half.sets[d]).enumerate().filter(|(_, (v, h))| **v && !**h).map(|(i, _)| len(d, i) as u64).sum::<u64>()).sum();
                    1000 * now / unread
                };
                if bound(&s, &r, width, height, false).total <= limit { found = (pc, share); break; }
            } }
            let _ = write!(o, " {} {}", found.0, found.1);
        }
        let _ = write!(o, " | {} {}", b.known_total, b.cap);
        o.push('\n'); crate::pattern::count::line(&o);
    });
}

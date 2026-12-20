//! Per-tile correspondence and direction presence before retained history is read.

use super::{Planes, TileOf, bit, corresponds};
use crate::bands::{BAND_ROWS, Bands};
use crate::pattern::frame_map::{BandTiles, MapPixel, TileRole, Tiles};
use crate::pattern::scan::{Direction, OUT_OF_REACH};

#[inline]
fn is_fast_same(map: MapPixel) -> bool {
    map.period() > 0
        && map.to_start != OUT_OF_REACH
        && map.to_end != OUT_OF_REACH
        && (map.to_start | map.to_end) != 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Mask {
    pub(super) failed: u8,
    pub(super) present: u8,
}

/// Both maps remain readable across band boundaries. Only the returned masks are local;
/// history invalidation waits until every band's failed and present bits have been combined.
/// Invalidating earlier loses support from split tiles; see
/// `docs/adr/0273-scan-retained-pattern-support-on-bands.md`.
#[cfg(test)]
pub(super) fn scan(
    planes: Planes<'_>,
    needed: &[u8],
    tiles: Tiles,
    tile_of: &TileOf,
    bands: &Bands,
) -> Vec<Mask> {
    let Some(before) = planes.before else {
        return vec![
            Mask {
                failed: u8::MAX,
                present: 0
            };
            tiles.count()
        ];
    };
    let height = before.len() / planes.width;
    let jobs = bands.of(before).enumerate().collect();
    let of_bands = bands.run(jobs, |(band, pixels)| {
        let first_row = Bands::first_row(band);
        let first = first_row * planes.width;
        let end = first + pixels.len();
        let mut masks = BandTiles::<Mask>::new(tiles, first_row, pixels.len() / planes.width);
        for (origin, other) in [(before, planes.now), (planes.now, before)] {
            for (row, line) in origin[first..end].chunks_exact(planes.width).enumerate() {
                for (column, &map) in line.iter().enumerate() {
                    if map.pairs == 0 {
                        continue;
                    }
                    let point = (column, first_row + row);
                    let tile = tile_of.of(point.0, point.1);
                    let flag = bit(map.primary());
                    let mask = masks.of_tile(tile);
                    // Presence includes unneeded directions and pixels after a failed match.
                    mask.present |= flag;
                    if needed[tile] & flag != 0
                        && mask.failed & flag == 0
                        && !corresponds(map, point, origin, other, planes.width, height)
                    {
                        mask.failed |= flag;
                    }
                }
            }
        }
        masks
    });
    let mut masks = vec![Mask::default(); tiles.count()];
    for of_band in of_bands {
        of_band.add_into(&mut masks, |sum, new| {
            sum.failed |= new.failed;
            sum.present |= new.present;
        });
    }
    masks
}

/// Scans only the tiles and directions requested in `needed` into `out_masks`, reusing
/// per-band `BandTiles<Mask>` scratch buffers across frames. When `same_map` is true, `before`
/// and `now` are identical so one pass suffices.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "planes, requested masks, repeat flag, role hints, tile geometry, thread pool and reusable scratch buffers"
)]
pub(super) fn scan_needed_into(
    planes: Planes<'_>,
    needed: &[u8],
    same_map: bool,
    role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
    tiles: Tiles,
    tile_of: &TileOf,
    bands: &Bands,
    band_scratch: &mut Vec<BandTiles<Mask>>,
    out_masks: &mut Vec<Mask>,
) {
    out_masks.resize(tiles.count(), Mask::default());
    let Some(before) = planes.before else {
        out_masks.fill(Mask {
            failed: u8::MAX,
            present: 0,
        });
        return;
    };
    let now = planes.now;
    let width = planes.width;
    let height = before.len() / width;
    let side = tiles.side;
    let num_bands = height.div_ceil(BAND_ROWS);
    let now_roles = role_hints
        .map(|(nr, _)| nr)
        .filter(|nr| nr.len() == tiles.count());
    let before_roles = role_hints
        .and_then(|(_, br)| br)
        .filter(|br| br.len() == tiles.count());
    band_scratch.resize_with(num_bands, BandTiles::default);
    let jobs = bands
        .of(before)
        .zip(band_scratch.iter_mut())
        .enumerate()
        .collect();
    let active_bands = bands.run(jobs, |(band, (pixels, masks))| {
        let first_row = Bands::first_row(band);
        let rows = pixels.len() / width;
        let reached = tiles.of_rows(first_row, rows);
        let directions = needed[reached].iter().fold(0, |bits, &more| bits | more);
        if directions == 0 {
            return false;
        }
        // A row-direction match reads only these two rows, including the reverse
        // check. Equal adjacent row pairs in the same tile row cast the same votes.
        let row_direction = bit(Direction::Rows.index());
        let mut repeated = [false; BAND_ROWS];
        if directions & row_direction != 0 {
            for (row, repeat) in repeated[..rows].iter_mut().enumerate().skip(1) {
                let y = first_row + row;
                let at = y * width;
                let equal = |plane: &[MapPixel]| plane[at - width..at] == plane[at..at + width];
                *repeat = !y.is_multiple_of(side) && equal(before) && (same_map || equal(now));
            }
        }
        let first = first_row * width;
        let end = first + pixels.len();
        masks.reset(tiles, first_row, rows);
        for (row, (bef_line, now_line)) in before[first..end]
            .chunks_exact(width)
            .zip(now[first..end].chunks_exact(width))
            .enumerate()
        {
            let row_idx = first_row + row;
            let row_tile = tile_of.row[row_idx];
            for (tile_col, (bef_chunk, now_chunk)) in
                bef_line.chunks(side).zip(now_line.chunks(side)).enumerate()
            {
                let tile = row_tile + tile_col;
                let req = if repeated[row] {
                    needed[tile] & !row_direction
                } else {
                    needed[tile]
                };
                if req == 0 {
                    continue;
                }
                let now_dropped = now_roles.is_some_and(|r| r[tile] == TileRole::Dropped);
                let bef_dropped = if same_map {
                    now_dropped
                } else {
                    before_roles.is_some_and(|r| r[tile] == TileRole::Dropped)
                };
                if bef_dropped && now_dropped {
                    continue;
                }
                let mask = masks.of_tile(tile);
                if mask.failed & req == req {
                    continue;
                }
                let col_base = tile_col * side;
                if same_map {
                    for (offset, &b) in bef_chunk.iter().enumerate() {
                        if b.pairs == 0 {
                            continue;
                        }
                        let flag = bit(b.primary());
                        if req & flag == 0 {
                            continue;
                        }
                        mask.present |= flag;
                        if mask.failed & flag == 0
                            && !is_fast_same(b)
                            && !corresponds(
                                b,
                                (col_base + offset, row_idx),
                                before,
                                now,
                                width,
                                height,
                            )
                        {
                            mask.failed |= flag;
                        }
                    }
                } else if bef_dropped {
                    for (offset, &n) in now_chunk.iter().enumerate() {
                        if n.pairs == 0 {
                            continue;
                        }
                        let flag = bit(n.primary());
                        if req & flag == 0 {
                            continue;
                        }
                        mask.present |= flag;
                        if mask.failed & flag == 0
                            && !corresponds(
                                n,
                                (col_base + offset, row_idx),
                                now,
                                before,
                                width,
                                height,
                            )
                        {
                            mask.failed |= flag;
                        }
                    }
                } else if now_dropped {
                    for (offset, &b) in bef_chunk.iter().enumerate() {
                        if b.pairs == 0 {
                            continue;
                        }
                        let flag = bit(b.primary());
                        if req & flag == 0 {
                            continue;
                        }
                        mask.present |= flag;
                        if mask.failed & flag == 0
                            && !corresponds(
                                b,
                                (col_base + offset, row_idx),
                                before,
                                now,
                                width,
                                height,
                            )
                        {
                            mask.failed |= flag;
                        }
                    }
                } else {
                    for (offset, (&b, &n)) in bef_chunk.iter().zip(now_chunk).enumerate() {
                        if b.pairs == 0 && n.pairs == 0 {
                            continue;
                        }
                        if b == n {
                            let flag = bit(b.primary());
                            if req & flag == 0 {
                                continue;
                            }
                            mask.present |= flag;
                            if mask.failed & flag == 0 && !is_fast_same(b) {
                                let pt = (col_base + offset, row_idx);
                                if !corresponds(b, pt, before, now, width, height)
                                    || !corresponds(n, pt, now, before, width, height)
                                {
                                    mask.failed |= flag;
                                }
                            }
                            continue;
                        }
                        if b.pairs != 0 {
                            let flag = bit(b.primary());
                            if req & flag != 0 {
                                mask.present |= flag;
                                if mask.failed & flag == 0
                                    && !corresponds(
                                        b,
                                        (col_base + offset, row_idx),
                                        before,
                                        now,
                                        width,
                                        height,
                                    )
                                {
                                    mask.failed |= flag;
                                }
                            }
                        }
                        if n.pairs != 0 {
                            let flag = bit(n.primary());
                            if req & flag != 0 {
                                mask.present |= flag;
                                if mask.failed & flag == 0
                                    && !corresponds(
                                        n,
                                        (col_base + offset, row_idx),
                                        now,
                                        before,
                                        width,
                                        height,
                                    )
                                {
                                    mask.failed |= flag;
                                }
                            }
                        }
                    }
                }
            }
        }
        true
    });
    out_masks.fill(Mask::default());
    for (of_band, active) in band_scratch.iter().zip(active_bands) {
        if active {
            of_band.add_into(out_masks, |sum, new| {
                sum.failed |= new.failed;
                sum.present |= new.present;
            });
        }
    }
}

/// Scans only the tiles and directions requested in `needed`. When `same_map` is
/// true, `before` and `now` are identical so one pass suffices.
#[cfg(test)]
pub(super) fn scan_needed(
    planes: Planes<'_>,
    needed: &[u8],
    same_map: bool,
    tiles: Tiles,
    tile_of: &TileOf,
    bands: &Bands,
) -> Vec<Mask> {
    let mut band_scratch = Vec::new();
    let mut masks = Vec::new();
    scan_needed_into(
        planes,
        needed,
        same_map,
        None,
        tiles,
        tile_of,
        bands,
        &mut band_scratch,
        &mut masks,
    );
    masks
}

#[cfg(test)]
mod tests {
    use super::{Mask, scan};
    use crate::bands::Bands;
    use crate::pattern::frame_map::{MapPixel, Tiles};
    use crate::pattern::motion::{MotionWindow, Observation, Planes, RetainedTurn, TileOf};
    use crate::pattern::scan::{Direction, tests::CRITICAL};
    use core::num::NonZeroUsize;

    fn maps() -> (Vec<MapPixel>, Vec<MapPixel>) {
        let mut before = vec![MapPixel::default(); 32 * 35];
        let mut now = before.clone();
        let sample = |direction| {
            MapPixel::on_stripe(true, 0, 1)
                .along(direction)
                .with_period(320)
        };
        before[20] = sample(Direction::Rows);
        now[20] = before[20];
        before[15 * 32 + 1] = sample(Direction::Rows);
        now[16 * 32 + 1] = sample(Direction::Columns);
        before[17 * 32 + 2] = sample(Direction::DownRight);
        now[18 * 32 + 3] = sample(Direction::DownLeft);
        now[34 * 32] = sample(Direction::Columns);
        (before, now)
    }

    fn planes<'a>(before: Option<&'a [MapPixel]>, now: &'a [MapPixel]) -> Planes<'a> {
        Planes {
            before,
            now,
            last_and_gap: None,
            luminance: &[],
            width: 32,
            critical: CRITICAL,
        }
    }

    #[test]
    fn equal_adjacent_rows_vote_in_each_tile_they_reach() {
        let (mut before, mut now) = maps();
        let sample = MapPixel::on_stripe(true, 0, 1).with_period(320);
        for (left, right) in before.chunks_mut(32).zip(now.chunks_mut(32)) {
            for x in [3, 23] {
                left[x] = sample;
                right[x] = sample;
            }
            left[10] = sample;
        }
        let tiles = Tiles::new(20, 32, 35);
        let tile_of = TileOf::new(tiles, 32, 35);
        let bands = Bands::new(32);
        let needed = [15; 4];
        for (current, same) in [(&now, false), (&before, true)] {
            let planes = planes(Some(&before), current);
            assert_eq!(
                super::scan_needed(planes, &needed, same, tiles, &tile_of, &bands),
                scan(planes, &needed, tiles, &tile_of, &bands),
            );
        }
    }

    #[test]
    fn masks_keep_both_origins_and_all_presence_across_split_tiles_and_last_band() {
        let (before, now) = maps();
        let tiles = Tiles::new(20, 32, 35);
        let tile_of = TileOf::new(tiles, 32, 35);
        for threads in [1, 2, 3, 4] {
            let bands = Bands::with_threads(32, NonZeroUsize::new(threads).unwrap()).unwrap();
            let actual = scan(
                planes(Some(&before), &now),
                &[3, 1, 2, 15],
                tiles,
                &tile_of,
                &bands,
            );
            assert_eq!(
                actual,
                [
                    Mask {
                        failed: 3,
                        present: 15
                    },
                    Mask {
                        failed: 0,
                        present: 1
                    },
                    Mask {
                        failed: 2,
                        present: 2
                    },
                    Mask {
                        failed: 0,
                        present: 0
                    },
                ],
                "{threads} threads"
            );
            assert_eq!(
                scan(
                    planes(Some(&before), &now),
                    &[0; 4],
                    tiles,
                    &tile_of,
                    &bands
                ),
                [
                    Mask {
                        failed: 0,
                        present: 15
                    },
                    Mask {
                        failed: 0,
                        present: 1
                    },
                    Mask {
                        failed: 0,
                        present: 2
                    },
                    Mask {
                        failed: 0,
                        present: 0
                    },
                ]
            );
            assert_eq!(
                scan(planes(None, &now), &[0; 4], tiles, &tile_of, &bands),
                [Mask {
                    failed: u8::MAX,
                    present: 0
                }; 4]
            );
        }
    }

    #[test]
    fn completed_masks_clear_neighbourhood_history_without_clearing_eligible_own_history() {
        let (before, now) = maps();
        let tiles = Tiles::new(20, 32, 35);
        for threads in [1, 2, 3, 4] {
            let bands = Bands::with_threads(32, NonZeroUsize::new(threads).unwrap()).unwrap();
            let mut window = MotionWindow::new(tiles, 32, now.len());
            for scope in 0..2 {
                window.retained[1][0][scope] = RetainedTurn {
                    at: 20,
                    earlier: 10,
                    kind: 1,
                };
                window.observations[1][0][scope][1] = Observation { at: 10, way: -1 };
            }
            // An own-scope direction absent from both maps must also lose its history.
            window.retained[1][1][0] = RetainedTurn {
                at: 20,
                earlier: 10,
                kind: 1,
            };
            window.advance_support(planes(Some(&before), &now), false, &bands);
            assert_eq!(window.retained[1][0][0].at, 20);
            assert_eq!(window.observations[1][0][0][1].at, 10);
            assert_eq!(window.retained[1][0][1].at, 0);
            assert_eq!(window.observations[1][0][1][1].at, 0);
            assert_eq!(window.retained[1][1][0].at, 0);
            window.advance_support(planes(None, &now), false, &bands);
            assert_eq!(window.retained[1][0][0].at, 0);
            assert_eq!(window.observations[1][0][0][1].at, 0);
        }
    }

    #[test]
    fn valid_correspondence_reads_across_the_band_boundary_in_both_maps() {
        let mut before = vec![MapPixel::default(); 32 * 35];
        let mut now = before.clone();
        for offset in 0_u8..2 {
            let sample = MapPixel::on_stripe(true, offset, 1 - offset)
                .along(Direction::Columns)
                .with_period(320);
            before[(14 + usize::from(offset)) * 32] = sample;
            now[(15 + usize::from(offset)) * 32] = sample;
        }
        let tiles = Tiles::new(20, 32, 35);
        let tile_of = TileOf::new(tiles, 32, 35);
        for threads in [1, 2, 3, 4] {
            let bands = Bands::with_threads(32, NonZeroUsize::new(threads).unwrap()).unwrap();
            assert_eq!(
                scan(
                    planes(Some(&before), &now),
                    &[2; 4],
                    tiles,
                    &tile_of,
                    &bands
                ),
                [
                    Mask {
                        failed: 0,
                        present: 2
                    },
                    Mask::default(),
                    Mask::default(),
                    Mask::default(),
                ],
                "{threads} threads"
            );
        }
    }

    #[test]
    fn fast_same_correspondence_and_scratch_reuse_match_full_scan_on_all_edge_cases() {
        use crate::pattern::scan::OUT_OF_REACH;

        let width = 32;
        let height = 35;
        let tiles = Tiles::new(20, width, height);
        let tile_of = TileOf::new(tiles, width, height);
        let bands = Bands::with_threads(width, NonZeroUsize::new(3).unwrap()).unwrap();
        let mut band_scratch = Vec::new();
        let mut out_masks = Vec::new();

        let mk = |dir: Direction, light: bool, to_start: u16, to_end: u16, period: u32| {
            MapPixel::on_stripe(light, 0, 0)
                .reaching(to_start, to_end)
                .along(dir)
                .with_period(period)
        };

        // Case 1: identical before == now containing edge cases:
        // - normal stripe (stripe_width > 0) -> corresponds == true
        // - 1-sample stripe (stripe_width == 0) with ambiguous neighbor -> corresponds == false!
        // - 1-sample stripe isolated -> corresponds == true
        // - OUT_OF_REACH endpoints -> corresponds == false
        // - period == 0 -> corresponds == false
        let mut before = vec![MapPixel::default(); width * height];
        // Tile 0 (cols 0..20, rows 0..20):
        // Normal stripe at (5, 2)
        before[2 * width + 5] = mk(Direction::Rows, true, 1, 2, 320);
        // Ambiguous 1-sample stripes at (10, 4) and (12, 4) within PULSE_SHIFT=2
        before[4 * width + 10] = mk(Direction::Rows, true, 0, 0, 320);
        before[4 * width + 12] = mk(Direction::Rows, true, 0, 0, 320);
        // Tile 1 (cols 20..32, rows 0..20): isolated 1-sample stripe
        before[6 * width + 25] = mk(Direction::Columns, false, 0, 0, 320);
        // Tile 2 (cols 0..20, rows 20..35): OUT_OF_REACH
        before[22 * width + 5] = mk(Direction::DownRight, true, OUT_OF_REACH, 1, 320);
        // Tile 3 (cols 20..32, rows 20..35): period == 0
        before[24 * width + 24] = mk(Direction::DownLeft, false, 2, 2, 0);

        let now_same = before.clone();
        let mut now_shifted = before.clone();
        now_shifted[2 * width + 5] = MapPixel::default();
        now_shifted[2 * width + 6] = mk(Direction::Rows, true, 1, 2, 320);
        now_shifted[6 * width + 25] = MapPixel::default();

        for (round, (other, same_map, needed)) in [
            (&now_same, true, [15_u8, 15, 15, 15]),
            (&now_same, false, [15, 15, 15, 15]),
            (&now_shifted, false, [15, 15, 15, 15]),
            (&now_shifted, false, [1, 0, 4, 8]),
        ]
        .into_iter()
        .enumerate()
        {
            let p = planes(Some(&before), other);
            super::scan_needed_into(
                p,
                &needed,
                same_map,
                None,
                tiles,
                &tile_of,
                &bands,
                &mut band_scratch,
                &mut out_masks,
            );
            let full = scan(p, &needed, tiles, &tile_of, &bands);
            for (t, (&got, &want)) in out_masks.iter().zip(&full).enumerate() {
                assert_eq!(
                    got.failed & needed[t],
                    want.failed & needed[t],
                    "round {round} tile {t} failed mismatch"
                );
                assert_eq!(
                    got.present & needed[t],
                    want.present & needed[t],
                    "round {round} tile {t} present mismatch"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test comparing fused single-pass role-skipped scan against two-pass reference"
    )]
    fn fused_single_pass_role_skipped_scan_matches_full_two_pass_reference() {
        use crate::pattern::frame_map::TileRole;

        let width = 32_usize;
        let height = 35_usize;
        let tiles = Tiles::new(20, width, height);
        let tile_of = TileOf::new(tiles, width, height);
        let bands = Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap();
        let mk = |dir: Direction, light: bool, to_start: u16, to_end: u16, period: u32| {
            MapPixel::on_stripe(light, 0, 0)
                .reaching(to_start, to_end)
                .along(dir)
                .with_period(period)
        };
        let mut before = vec![MapPixel::default(); width * height];
        let mut now = vec![MapPixel::default(); width * height];
        // Tile 0 (both active): equal fast_same + equal non-fast_same + differing pixels
        for x in 4..8 {
            before[2 * width + x] = mk(
                Direction::Rows,
                true,
                u16::try_from(x - 4).unwrap(),
                u16::try_from(7 - x).unwrap(),
                320,
            );
            now[2 * width + x] = before[2 * width + x];
        }
        before[4 * width + 10] = mk(Direction::Rows, true, 0, 0, 320);
        now[4 * width + 10] = before[4 * width + 10];
        before[6 * width + 5] = mk(Direction::Columns, false, 1, 1, 320);
        now[6 * width + 5] = mk(Direction::DownRight, true, 1, 1, 320);
        // Tile 1 (before active, now dropped)
        before[5 * width + 24] = mk(Direction::Columns, true, 1, 2, 320);
        // Tile 2 (before dropped, now active)
        now[24 * width + 6] = mk(Direction::DownLeft, false, 1, 1, 320);
        // Tile 3 (both dropped -> all zero)

        let roles_of = |map: &[MapPixel]| -> Vec<TileRole> {
            let mut roles = vec![TileRole::Dropped; tiles.count()];
            for y in 0..height {
                for x in 0..width {
                    if map[y * width + x].pairs != 0 {
                        roles[tile_of.of(x, y)] = TileRole::Pattern;
                    }
                }
            }
            roles
        };
        let bef_roles = roles_of(&before);
        let now_roles = roles_of(&now);
        assert_eq!(
            bef_roles,
            vec![
                TileRole::Pattern,
                TileRole::Pattern,
                TileRole::Dropped,
                TileRole::Dropped
            ]
        );
        assert_eq!(
            now_roles,
            vec![
                TileRole::Pattern,
                TileRole::Dropped,
                TileRole::Pattern,
                TileRole::Dropped
            ]
        );

        let needed = [15_u8; 4];
        let mut band_scratch = Vec::new();
        let mut got_roles = Vec::new();
        let p = planes(Some(&before), &now);
        super::scan_needed_into(
            p,
            &needed,
            false,
            Some((&now_roles, Some(&bef_roles))),
            tiles,
            &tile_of,
            &bands,
            &mut band_scratch,
            &mut got_roles,
        );
        let want = scan(p, &needed, tiles, &tile_of, &bands);
        for (t, (&g, &w)) in got_roles.iter().zip(&want).enumerate() {
            assert_eq!(
                g.failed & needed[t],
                w.failed & needed[t],
                "tile {t} failed"
            );
            assert_eq!(
                g.present & needed[t],
                w.present & needed[t],
                "tile {t} present"
            );
        }
        // Same-map with roles
        let p_same = planes(Some(&now), &now);
        super::scan_needed_into(
            p_same,
            &needed,
            true,
            Some((&now_roles, Some(&now_roles))),
            tiles,
            &tile_of,
            &bands,
            &mut band_scratch,
            &mut got_roles,
        );
        let want_same = scan(p_same, &needed, tiles, &tile_of, &bands);
        for (t, (&g, &w)) in got_roles.iter().zip(&want_same).enumerate() {
            assert_eq!(
                g.failed & needed[t],
                w.failed & needed[t],
                "same tile {t} failed"
            );
            assert_eq!(
                g.present & needed[t],
                w.present & needed[t],
                "same tile {t} present"
            );
        }
    }
}

//! Per-tile correspondence and direction presence before retained history is read.

use super::{Planes, TileOf, bit, corresponds};
use crate::bands::{BAND_ROWS, Bands};
use crate::pattern::frame_map::{BandTiles, MapPixel, Tiles};
use crate::pattern::scan::Direction;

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

/// Scans only the tiles and directions requested in `needed`. When `same_map` is
/// true, `before` and `now` are identical so one pass suffices.
pub(super) fn scan_needed(
    planes: Planes<'_>,
    needed: &[u8],
    same_map: bool,
    tiles: Tiles,
    tile_of: &TileOf,
    bands: &Bands,
) -> Vec<Mask> {
    let Some(before) = planes.before else {
        return vec![
            Mask {
                failed: u8::MAX,
                present: 0,
            };
            tiles.count()
        ];
    };
    let width = planes.width;
    let height = before.len() / width;
    let side = tiles.side;
    let jobs = bands.of(before).enumerate().collect();
    let of_bands = bands.run(jobs, |(band, pixels)| {
        let first_row = Bands::first_row(band);
        let rows = pixels.len() / width;
        let reached = tiles.of_rows(first_row, rows);
        let directions = needed[reached].iter().fold(0, |bits, &more| bits | more);
        if directions == 0 {
            return None;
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
                *repeat =
                    !y.is_multiple_of(side) && equal(before) && (same_map || equal(planes.now));
            }
        }
        let first = first_row * width;
        let end = first + pixels.len();
        let mut masks = BandTiles::<Mask>::new(tiles, first_row, rows);
        let passes: [(&[_], &[_]); 2] = [(before, planes.now), (planes.now, before)];
        let active_passes = if same_map { &passes[..1] } else { &passes[..] };
        for &(origin, other) in active_passes {
            for (row, line) in origin[first..end].chunks_exact(width).enumerate() {
                let row_idx = first_row + row;
                let row_tile = tile_of.row[row_idx];
                for (tile_col, chunk) in line.chunks(side).enumerate() {
                    let tile = row_tile + tile_col;
                    let req = if repeated[row] {
                        needed[tile] & !row_direction
                    } else {
                        needed[tile]
                    };
                    if req == 0 {
                        continue;
                    }
                    let mask = masks.of_tile(tile);
                    if mask.failed & req == req {
                        continue;
                    }
                    let col_base = tile_col * side;
                    for (offset, &map) in chunk.iter().enumerate() {
                        if map.pairs == 0 {
                            continue;
                        }
                        let flag = bit(map.primary());
                        if req & flag == 0 {
                            continue;
                        }
                        mask.present |= flag;
                        if mask.failed & flag == 0
                            && !corresponds(
                                map,
                                (col_base + offset, row_idx),
                                origin,
                                other,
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
        Some(masks)
    });
    let mut masks = vec![Mask::default(); tiles.count()];
    for of_band in of_bands.into_iter().flatten() {
        of_band.add_into(&mut masks, |sum, new| {
            sum.failed |= new.failed;
            sum.present |= new.present;
        });
    }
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
            let mut map = MapPixel::on_stripe(true, 0, 1).along(direction);
            map.period = 320;
            map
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
            returned: &[],
            luminance: &[],
            width: 32,
            critical: CRITICAL,
        }
    }

    #[test]
    fn equal_adjacent_rows_vote_in_each_tile_they_reach() {
        let (mut before, mut now) = maps();
        let mut sample = MapPixel::on_stripe(true, 0, 1);
        sample.period = 320;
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
            let mut sample =
                MapPixel::on_stripe(true, offset, 1 - offset).along(Direction::Columns);
            sample.period = 320;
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
}

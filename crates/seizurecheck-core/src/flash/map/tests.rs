use super::batch::{COLUMNS, PixelSums, WORDS};
use super::*;
use crate::flash::counting::{BandRecordPlan, Recorded, TwinBandBits, TwinDepScratch};
use crate::flash::detection::Direction;

type Transitions = Vec<Option<Direction>>;

/// The transitions of each pixel over 90 frames, from a fixed generator. Some
/// frames are quiet, so that runs also end because of the window, and every
/// fifth block of a band changes as one.
fn transitions(width: usize, pixels: usize) -> Vec<Transitions> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let one = |number: usize, state: u64| match (number / 8 % 4, state % 9) {
        (0, 0 | 1) | (1, 0) => Some(Direction::Rising),
        (0, 2) | (1, 1) => Some(Direction::Falling),
        _ => None,
    };
    (0..90)
        .map(|number| {
            let mut frame: Transitions = (0..pixels)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    one(number, state)
                })
                .collect();
            for band in frame.chunks_mut(width * BAND_ROWS) {
                for block in band.chunks_mut(BLOCK).skip(2).step_by(5) {
                    block.fill(block[0]);
                }
            }
            frame
        })
        .collect()
}

/// The oldest frame of a window of `window` frames that ends at `number`.
fn window_from(number: FrameNumber, window: FrameNumber) -> FrameNumber {
    (number + 1).saturating_sub(window).max(1)
}

/// The runs that start in each cell, found pixel by pixel.
fn one_by_one(grid: Grid, frames: &[Transitions], window: FrameNumber) -> Vec<u64> {
    let mut counts = vec![0; grid.columns * grid.rows];
    for pixel in 0..grid.width * grid.height {
        let mut last: Option<(FrameNumber, Direction)> = None;
        for (number, transitions) in (1..).zip(frames) {
            let Some(direction) = transitions[pixel] else {
                continue;
            };
            let goes_on = last.is_some_and(|(at, before)| {
                before == direction && at >= window_from(number, window)
            });
            if !goes_on {
                let (row, column) = (pixel / grid.width, pixel % grid.width);
                counts[row / grid.cell * grid.columns + column / grid.cell] += 1;
            }
            last = Some((number, direction));
        }
    }
    counts
}

/// One bit for each pixel that changes in `direction`.
fn bits(transitions: &[Option<Direction>], direction: Direction) -> Vec<u64> {
    transitions
        .chunks(BLOCK)
        .map(|pixels| {
            pixels.iter().enumerate().fold(0, |bits, (bit, &found)| {
                bits | u64::from(found == Some(direction)) << bit
            })
        })
        .collect()
}

/// A count of one more than 6 runs, whose rings can be bit slices.
fn packed_counter(width: usize, pixels: usize, limit: u32) -> Counter {
    let columns = u32::try_from(width).expect("a width");
    Counter::new(columns, pixels, &[limit], None).compact(&[limit], false)
}

/// Counts `group` in one go as a batch does, band by band, and gives the map
/// what each frame starts. `first` is the number of the first frame.
fn count_batch(
    counter: &mut Counter,
    map: &mut Tally,
    group: &[Transitions],
    first: FrameNumber,
    window: FrameNumber,
    bands: &Bands,
) {
    let (places, band_pixels) = (map.places(), bands.width() * BAND_ROWS);
    let plans: Vec<_> = (first..)
        .take(group.len())
        .map(|number| {
            let from = window_from(number, window);
            BandRecordPlan::for_packed(number, from, (number - from) as usize + 1)
        })
        .collect();
    let last = first + u32::try_from(group.len()).expect("a batch") - 1;
    let mut recorded: Vec<Vec<(usize, Recorded)>> = group.iter().map(|_| Vec::new()).collect();
    for (band, mut ring) in counter.band_rings_raw(bands).into_iter().enumerate() {
        ring.begin_batch_frames(first, last, window_from(first, window));
        let mut by_frame = Started::of_maps(1);
        for (index, transitions) in group.iter().enumerate() {
            let pixels = transitions
                .chunks(band_pixels)
                .nth(band)
                .expect("the frame has the band");
            let [rise, fall] = [Direction::Rising, Direction::Falling].map(|way| bits(pixels, way));
            if let Some(of_band) = ring.record_packed_bits(&rise, &fall, plans[index]) {
                recorded[index].push((band, of_band));
            }
            let number = first + u32::try_from(index).expect("a batch");
            ring.for_each_started(number, |block, pixels| {
                by_frame.add(&places, [0, band, block], pixels);
            });
        }
        // Bit slices still have the starts of all the frames.
        let starts = RunStarts::of(&ring);
        assert_eq!(starts.are_sliced(), ring.is_bitsliced());
        if starts.are_sliced() {
            let numbers: Vec<_> = (first..=last).collect();
            let mut at_once = Started::of_maps(1);
            at_once.add_batch(&places, [0, band], starts, &numbers);
            assert_eq!(at_once, by_frame);
            let tile = ring.blocks_of_a_tile();
            let by_tile = started_by_tile(&places, band, starts, tile, &numbers);
            assert_eq!(by_tile, by_frame);
        }
        map.add(&by_frame, 0);
        ring.finish_batch_frames(last, window_from(last, window));
    }
    for (plan, recorded) in plans.into_iter().zip(recorded) {
        counter.apply_batch_frame_record(plan, recorded);
    }
    map.took(last);
}

/// The runs of a batch in one band, taken from one tile of `tile` blocks after the other.
fn started_by_tile(
    places: &Places,
    band: usize,
    starts: RunStarts<'_, '_>,
    tile: usize,
    numbers: &[FrameNumber],
) -> Started {
    let (mut started, mut waiting) = (Started::of_maps(1), Waiting::new());
    let blocks = starts.own.block_count();
    for first in (0..blocks).step_by(tile) {
        let of_tile = first..(first + tile).min(blocks);
        started.add_tile(places, &mut waiting, [0, band], starts, of_tile, numbers);
    }
    started.finish_tiles(places, &mut waiting, [0, band]);
    started
}

#[test]
fn a_grid_has_32_square_cells_along_the_longer_side() {
    let sizes = [(1920, 1080), (1080, 1920), (720, 576), (128, 24), (4, 4)];
    let grids = sizes.map(|(width, height)| {
        let grid = Grid::of(width, height);
        [grid.cell, grid.columns, grid.rows]
    });
    let expected = [
        [60, 32, 18],
        [60, 18, 32],
        [23, 32, 26],
        [4, 32, 6],
        [1, 4, 4],
    ];
    assert_eq!(grids, expected);
}

#[test]
fn the_map_has_every_run_that_a_count_starts_however_it_keeps_them() {
    for (width, window, merge, packed) in [
        (150, 25, None, true),
        (150, 25, None, false),
        (128, 25, None, true),
        // Windows at 60 frames a second and at more than 254.
        (150, 60, None, true),
        (128, 60, None, false),
        (150, 300, None, false),
        // Runs that merge, as fast flashes do under ISO 9241-391.
        (150, 25, Some(4), true),
        (150, 60, Some(4), false),
    ] {
        let height = 40;
        let frames = transitions(width, width * height);
        let bands = Bands::new(width);
        let columns = u32::try_from(width).expect("a width");
        let mut counter = Counter::new(columns, width * height, &[6], None);
        if packed {
            counter = counter.compact(&[6], false);
        }
        let mut map = Tally::new(width, height);
        for (number, transitions) in (1..).zip(&frames) {
            let merge = merge.map(|frames| window_from(number, frames));
            let from = window_from(number, window);
            counter.record(transitions, None, number, from, merge, &bands);
            map.take(&mut counter, number, true, &bands);
        }
        let expected = one_by_one(map.grid(), &frames, window);
        assert!(expected.iter().all(|&count| count > 0));
        assert_eq!(map.counts(), expected, "{width}, {window}, {merge:?}");
        assert_eq!(counter.has_merged(), merge.is_some());
    }
}

#[test]
fn the_map_goes_on_where_frames_leave_a_batch_and_come_back() {
    for sliced in [true, false] {
        let (width, height, window) = (128, 40, 25);
        let frames = transitions(width, width * height);
        let bands = Bands::new(width);
        let mut counter = packed_counter(width, width * height, 6);
        let mut map = Tally::new(width, height);
        let (mut in_batches, mut in_slices) = (0, 0);
        for (index, group) in frames.chunks(7).enumerate() {
            let first = u32::try_from(index * 7).expect("a frame") + 1;
            counter.ensure_allocated(&bands);
            // A count that left the bit slices takes every later frame on its own.
            if index % 3 == 2 || !counter.is_packed_batch_ready() {
                for (number, transitions) in (first..).zip(group) {
                    let from = window_from(number, window);
                    counter.record(transitions, None, number, from, None, &bands);
                    map.take(&mut counter, number, true, &bands);
                }
                assert!(!counter.is_bitsliced());
                continue;
            }
            if sliced {
                counter.enable_or_convert_bitsliced(&bands, window_from(first, window));
            }
            in_batches += 1;
            in_slices += u32::from(counter.is_bitsliced());
            count_batch(&mut counter, &mut map, group, first, window, &bands);
        }
        assert_eq!(
            [in_batches, in_slices],
            if sliced { [2, 2] } else { [9, 0] }
        );
        assert_eq!(map.counts(), one_by_one(map.grid(), &frames, window));
    }
}

/// Counts the one band of a count and of its twin, which has 48 blocks, and gives the first map of
/// the twin what each frame starts as a batch does, from two tiles of each ring, and the second map
/// as for a frame on its own, from the two counts.
fn count_twins(
    [of_parents, of_twins]: [&mut Counter; 2],
    detached: &mut [Vec<u64>],
    maps: &mut [Tally; 2],
    [of_parent, of_twin]: [&[Transitions]; 2],
    window: FrameNumber,
    bands: &Bands,
) {
    let places = maps[0].places();
    let mut scratch = TwinDepScratch::default();
    let mut by_frame = Vec::new();
    for (number, (of_parent, of_twin)) in (1..).zip(of_parent.iter().zip(of_twin)) {
        let ways = [Direction::Rising, Direction::Falling];
        let [rise, fall] = ways.map(|way| bits(of_parent, way));
        let [twin_rise, twin_fall] = ways.map(|way| bits(of_twin, way));
        let from = window_from(number, window);
        let mut parents = of_parents.band_rings_raw(bands);
        let mut twins = of_twins.band_rings_raw(bands);
        let (parent, twin) = (&mut parents[0], &mut twins[0]);
        parent.begin_batch_frames(number, number, from);
        twin.begin_batch_frames(number, number, from);
        let mut recorded = [None, None];
        parent.record_twin_group_bits_into(
            &rise,
            &fall,
            true,
            0,
            &mut [TwinBandBits {
                ring: &mut *twin,
                rise: &twin_rise,
                fall: &twin_fall,
                any: true,
                nz_blocks: None,
                known_same_inputs: false,
                detached: &mut detached[0],
            }],
            BandRecordPlan::for_packed(number, from, (number - from) as usize + 1),
            &mut recorded,
            0,
            &[1],
            &mut scratch,
        );
        // A batch reads a band tile by tile.
        let mut started = Started::of_maps(1);
        for blocks in [0..24, 24..48] {
            let [start, end] = [blocks.start, blocks.end];
            let mut newest = [vec![0; 11 * 24], vec![0; 11 * 24]];
            let [of_parent, of_twin] = &mut newest;
            let parent = parent.slice_tile(start * BLOCK, end * BLOCK, start, end, of_parent);
            let twin = twin.slice_tile(start * BLOCK, end * BLOCK, start, end, of_twin);
            let shared = (&parent, detached[0].as_slice(), start);
            twin.for_each_started_of_twin(shared, number, |block, pixels| {
                started.add(&places, [0, 0, start + block], pixels);
            });
        }
        let starts = RunStarts {
            own: &*twin,
            parent: Some((&*parent, detached[0].as_slice())),
        };
        if starts.are_sliced() {
            by_frame.push(started.clone());
            // The frames of a batch before this one, with the blocks that left the parent by now.
            for frames in [1, 2, 20] {
                let frames = frames.min(by_frame.len());
                let numbers: Vec<_> = (1..=number).rev().take(frames).collect();
                let mut at_once = Started::of_maps(1);
                at_once.add_batch(&places, [0, 0], starts, &numbers);
                assert_eq!(started_by_tile(&places, 0, starts, 24, &numbers), at_once);
                let mut one_by_one = Started::default();
                for started in by_frame.iter().rev().take(frames) {
                    one_by_one.join(places.grid, started);
                }
                let mut joined = Started::default();
                joined.join(places.grid, &at_once);
                assert_eq!(joined, one_by_one, "{frames} frames to {number}");
            }
        }
        parent.finish_batch_frames(number, from);
        twin.finish_batch_frames(number, from);
        maps[0].add(&started, 0);
        maps[1].take_twin(
            of_twins,
            (&mut *of_parents, &*detached),
            number,
            true,
            bands,
        );
    }
}

#[test]
fn the_map_of_a_twin_has_its_own_runs_where_it_left_its_parent() {
    let (width, height, window) = (192, BAND_ROWS, 25);
    let frames = transitions(width, width * height);
    // From frame 20 on the twin has fewer transitions in three of its blocks.
    let of_twin: Vec<Transitions> = frames
        .iter()
        .enumerate()
        .map(|(index, transitions)| {
            let kept = |(pixel, &found): (usize, &Option<Direction>)| {
                let differs = [1, 7, 40].contains(&(pixel / BLOCK)) && index >= 20;
                found.filter(|_| !(differs && pixel % 3 == 0))
            };
            transitions.iter().enumerate().map(kept).collect()
        })
        .collect();
    let bands = Bands::new(width);
    for sliced in [true, false] {
        let mut counters = [10, 6].map(|limit| packed_counter(width, width * height, limit));
        for counter in &mut counters {
            counter.ensure_allocated(&bands);
            if sliced {
                counter.enable_or_convert_bitsliced(&bands, 1);
            }
            assert_eq!(counter.is_bitsliced(), sliced);
        }
        let mut maps = [(); 2].map(|()| Tally::new(width, height));
        let mut detached = vec![vec![0]];
        let [parent, twin] = &mut counters;
        count_twins(
            [parent, twin],
            &mut detached,
            &mut maps,
            [&frames, &of_twin],
            window,
            &bands,
        );
        assert_eq!(detached, [[1 << 1 | 1 << 7 | 1 << 40]]);
        for map in &maps {
            assert_eq!(map.counts(), one_by_one(map.grid(), &of_twin, window));
            assert_ne!(map.counts(), one_by_one(map.grid(), &frames, window));
        }
    }
}

#[test]
fn a_frame_joined_from_its_bands_has_every_map() {
    let (width, height) = (128, 40);
    let grid = Grid::of(width, height);
    let places = Places::of(grid);
    let mut frame = Started::default();
    let mut maps = [(); 2].map(|()| Tally::new(width, height));
    let mut expected = [(); 2].map(|()| Tally::new(width, height));
    // The band in the middle starts no run.
    for (band, blocks) in [(0, 32), (1, 0), (2, 16)] {
        let mut started = Started::of_maps(2);
        for block in 0..blocks {
            started.add(&places, [0, band, block], 0xF0F0 << (block % 3));
            started.add(&places, [1, band, block], 1 << block);
        }
        frame.join(grid, &started);
        for (map, expected) in expected.iter_mut().enumerate() {
            expected.add(&started, map);
        }
    }
    for (map, (tally, expected)) in maps.iter_mut().zip(&expected).enumerate() {
        tally.add(&frame, map);
        assert_eq!(tally.counts(), expected.counts());
        let runs = [48 * 8, 48][map];
        assert_eq!(tally.counts().iter().sum::<u64>(), runs);
    }
    // A frame without a run adds nothing.
    let mut quiet = Started::default();
    quiet.join(grid, &Started::of_maps(2));
    maps[1].add(&quiet, 1);
    assert_eq!(maps[1].counts(), expected[1].counts());
}

#[test]
fn a_frame_that_is_not_reported_starts_a_run_but_is_not_counted() {
    let bands = Bands::new(4);
    let mut counter = Counter::new(4, 16, &[6], None);
    let mut map = Tally::new(4, 4);
    let mut take = |number, direction, reported| {
        counter.record(&[Some(direction); 16], None, number, 1, None, &bands);
        map.take(&mut counter, number, reported, &bands);
        map.counts().to_vec()
    };
    assert_eq!(take(1, Direction::Rising, false), [0; 16]);
    assert_eq!(take(2, Direction::Rising, true), [0; 16]);
    assert_eq!(take(3, Direction::Falling, true), [1; 16]);
}

#[test]
fn the_table_of_places_finds_the_cell_of_every_pixel() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state >> 40).expect("24 bits") % below
    };
    let named = [
        [1920, 1080],
        [1920, 800],
        [1280, 720],
        [3840, 2160],
        [2048, 858],
        // One block reaches over several rows, and past the band.
        [1, 40],
        [7, 90],
        [65, 17],
    ];
    let small = (0..200).map(|_| [random(300) + 1, random(90) + 1]);
    for [width, height] in named.into_iter().chain(small.collect::<Vec<_>>()) {
        let grid = Grid::of(width, height);
        let places = Places::of(grid);
        let mut map = Tally::new(width, height);
        let mut expected = vec![0; grid.columns * grid.rows];
        for band in 0..height.div_ceil(BAND_ROWS) {
            let first = band * BAND_ROWS * width;
            let pixels = (width * height - first).min(BAND_ROWS * width);
            let mut started = Started::of_maps(2);
            for block in 0..pixels.div_ceil(BLOCK) {
                let inside = u64::MAX >> (BLOCK - (pixels - block * BLOCK).min(BLOCK));
                let starts = (random(1 << 24) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) & inside;
                started.add(&places, [1, band, block], starts);
                for bit in (0..BLOCK).filter(|bit| starts >> bit & 1 != 0) {
                    let pixel = first + block * BLOCK + bit;
                    let (row, column) = (pixel / width, pixel % width);
                    expected[row / grid.cell * grid.columns + column / grid.cell] += 1;
                }
            }
            map.add(&started, 1);
        }
        assert_eq!(map.counts(), expected, "{width} by {height}");
    }
}

#[test]
fn the_sums_of_the_pixels_count_every_word_that_was_added() {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut sums = PixelSums::new();
    for (round, &rows) in [0, 1, WORDS - 1, WORDS, WORDS + 1, 320, 1024]
        .iter()
        .enumerate()
    {
        for columns in [1, 3, 4, 30, 63, COLUMNS] {
            for kind in 0..3 {
                sums.clear(columns);
                let mut expected = vec![[0_u32; 64]; columns];
                for _ in 0..rows {
                    // Words of the blocks without a mark hold what an older frame left there.
                    let words: Vec<u64> = (0..columns)
                        .map(|_| match kind {
                            0 => !0,
                            1 => random(),
                            _ => random() & random() & random(),
                        })
                        .collect();
                    let marks = if kind == 0 { !0 } else { random() };
                    let marks = marks & !0 >> (64 - columns);
                    sums.add(&words, marks);
                    for (column, (word, counts)) in words.iter().zip(&mut expected).enumerate() {
                        for (bit, count) in counts.iter_mut().enumerate() {
                            *count += u32::from(marks >> column & word >> bit & 1 != 0);
                        }
                    }
                }
                sums.add_rows();
                for (column, counts) in expected.iter().enumerate() {
                    let of = random();
                    let marked = (0..64).filter(|bit| of >> bit & 1 != 0);
                    let total: u32 = marked.map(|bit| counts[bit]).sum();
                    assert_eq!(sums.total(column, of), total, "{round}, {columns}, {kind}");
                }
            }
        }
    }
}

/// The processor decides which form runs, so the plain one is compared on its own.
#[cfg(target_arch = "x86_64")]
#[test]
fn both_forms_add_the_same_words() {
    use super::batch::{DIGITS, add_waiting, add_waiting_avx2};
    let Some(avx2) = crate::simd::avx2() else {
        return;
    };
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for columns in [1, 5, 30, COLUMNS] {
        let mut plain = [[0; COLUMNS]; DIGITS];
        let mut wide = plain;
        for round in 0..128 {
            let words = [[(); COLUMNS]; WORDS];
            let words = words.map(|row| row.map(|()| if round % 3 == 0 { !0 } else { random() }));
            add_waiting(&mut plain, &words, columns);
            add_waiting_avx2(avx2, &mut wide, &words, columns);
            assert_eq!(plain, wide, "{columns} columns, round {round}");
        }
    }
}

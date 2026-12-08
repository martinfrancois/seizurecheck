//! Scope-history and carry controls. Support maps come from the real scanner; counted
//! edge votes are supplied explicitly to select own-tile or neighbourhood agreement.

use super::*;
use crate::pattern::scan::tests::CRITICAL;
use crate::pattern::{
    band::Band,
    frame_map::{self, MapRule},
    scan::Chains,
};
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::viewing_condition::ViewingCondition;

const WIDTH: usize = 128;
const HEIGHT: usize = 64;
const ROWS: usize = 0;

fn scanned(period: usize, shift: usize, remove_neighbour: bool) -> (Vec<MapPixel>, Vec<u32>) {
    let luminance: Vec<_> = (0..WIDTH * HEIGHT)
        .map(|pixel| {
            let (x, y) = (pixel % WIDTH, pixel / WIDTH);
            let level = if remove_neighbour && (16..24).contains(&y) {
                100
            } else if (x + period - shift % period) % period < period / 2 {
                200
            } else {
                0
            };
            level * LUMINANCE_UNITS_PER_CD_M2
        })
        .collect();
    let band = Band::new(ViewingCondition::Default, 128, 64);
    let bands = Bands::new(WIDTH);
    let mut chains = Chains::new(WIDTH, HEIGHT);
    let mut map = vec![MapPixel::default(); WIDTH * HEIGHT];
    frame_map::build(
        &mut chains,
        |chains: &mut Chains, direction| {
            chains.scan(
                direction,
                &luminance,
                CRITICAL,
                &band,
                &bands,
                &mut Vec::new(),
            );
        },
        Tiles::new(band.tile, WIDTH, HEIGHT),
        MapRule {
            strong_pairs: 6,
            finest: band.finest,
            checkerboards_exempt: true,
            dot_pitch: None,
        },
        &bands,
        &mut map,
        &mut Vec::new(),
    );
    (map, luminance)
}

fn window() -> (MotionWindow, usize) {
    let tiles = Tiles::new(8, WIDTH, HEIGHT);
    let tile = tiles.of(40, 24);
    let mut window = MotionWindow::new(tiles, WIDTH, WIDTH * HEIGHT);
    window.around.resize(tiles.count(), Seen::default());
    window.present[tile] = 64;
    (window, tile)
}

fn select(window: &mut MotionWindow, tile: usize, at: u32, scope: usize, forward: bool) {
    window.seen.fill(Seen::default());
    window.around.fill(Seen::default());
    window.seen[tile].moves[edge_move(ROWS, false, forward)] = 16;
    if scope == 0 {
        // Opposing neighbours cancel the own-tile votes in the neighbourhood sum.
        window.around[tile].moves[edge_move(ROWS, false, false)] = 16;
        window.around[tile].moves[edge_move(ROWS, false, true)] = 16;
    } else {
        window.around[tile].moves[edge_move(ROWS, false, forward)] = 32;
    }
    window.mark_edges(at, 1);
}

fn read_after_legacy_expiry(
    window: &mut MotionWindow,
    before: &[MapPixel],
    now: &[MapPixel],
    luminance: &[u32],
    number: u32,
    turn_from: u32,
) {
    window.push_with_turn_memory(
        number,
        Planes {
            before: Some(before),
            now,
            returned: &vec![false; WIDTH * HEIGHT],
            luminance,
            width: WIDTH,
            critical: CRITICAL,
        },
        10,
        turn_from,
        &Bands::new(WIDTH),
    );
}

#[test]
fn own_scope_turn_survives_a_later_neighbourhood_turn_and_neighbour_loss() {
    let (before, _) = scanned(8, 0, false);
    let (now, luminance) = scanned(8, 0, true);
    for y in 24..32 {
        for x in 40..48 {
            let pixel = y * WIDTH + x;
            assert!(before[pixel].pairs > 0 && now[pixel].pairs > 0);
            assert_eq!(before[pixel].primary(), ROWS);
            assert_eq!(
                (before[pixel].to_start, before[pixel].to_end),
                (now[pixel].to_start, now[pixel].to_end)
            );
        }
    }
    assert!(before[20 * WIDTH + 40].pairs > 0);
    assert_eq!(now[20 * WIDTH + 40].pairs, 0);
    let (mut window, tile) = window();
    select(&mut window, tile, 2, 0, false);
    select(&mut window, tile, 3, 0, true);
    select(&mut window, tile, 4, 1, true);
    select(&mut window, tile, 5, 1, false);
    assert_eq!(
        (
            window.retained[tile][ROWS][0].at,
            window.retained[tile][ROWS][0].earlier
        ),
        (3, 2)
    );
    assert_eq!(
        (
            window.retained[tile][ROWS][1].at,
            window.retained[tile][ROWS][1].earlier
        ),
        (5, 4)
    );
    read_after_legacy_expiry(&mut window, &before, &now, &luminance, 20, 1);
    assert_eq!(window.readable[tile] & bit(TURNED), 0);
    assert_eq!(
        window.extended_turns[tile] & bit(ROWS),
        1,
        "the continuously supported own-scope turn must survive the neighbour-only break"
    );
    assert_eq!(window.retained[tile][ROWS][0].at, 3);
    assert_eq!(window.retained[tile][ROWS][1].at, 0);
    read_after_legacy_expiry(&mut window, &now, &now, &luminance, 21, 3);
    assert_eq!(window.extended_turns[tile] & bit(ROWS), 1);
    read_after_legacy_expiry(&mut window, &now, &now, &luminance, 22, 4);
    assert_eq!(
        window.extended_turns[tile] & bit(ROWS),
        0,
        "the own event expires at its original date, not the later neighbourhood date"
    );
    assert_eq!(window.retained[tile][ROWS][0].at, 3);
}

#[test]
fn own_scope_observation_survives_an_intervening_neighbourhood_observation() {
    let (map, luminance) = scanned(8, 0, false);
    let (mut window, tile) = window();
    select(&mut window, tile, 2, 0, false);
    select(&mut window, tile, 3, 1, true);
    select(&mut window, tile, 4, 0, true);
    assert_eq!(
        (
            window.retained[tile][ROWS][0].at,
            window.retained[tile][ROWS][0].earlier
        ),
        (4, 2)
    );
    read_after_legacy_expiry(&mut window, &map, &map, &luminance, 20, 1);
    assert_eq!(window.readable[tile] & bit(TURNED), 0);
    assert_eq!(
        window.extended_turns[tile] & bit(ROWS),
        1,
        "the own-scope opposing pair must not lose its earlier observation"
    );
}

#[test]
fn retained_event_obeys_the_carry_distance_and_half_period_limits() {
    for (period, shift, expected) in [(8, 2, 1), (8, 3, 0), (4, 2, 0), (5, 2, 1)] {
        let (before, before_luminance) = scanned(period, 0, false);
        let (now, luminance) = scanned(period, shift, false);
        let sample = 24 * WIDTH + 40;
        assert!(before[sample].pairs > 0 && now[sample].pairs > 0);
        assert_eq!(
            (before[sample].primary(), now[sample].primary()),
            (ROWS, ROWS)
        );
        if period == 4 {
            assert_eq!((before[sample].period, now[sample].period), (64, 64));
        } else {
            assert!(before[sample].period > 64 && now[sample].period > 64);
        }
        let (mut window, tile) = window();
        select(&mut window, tile, 2, 0, false);
        select(&mut window, tile, 3, 0, true);
        assert_eq!(window.window_ways[tile].frame_turn[ROWS].0, 3);
        assert_eq!(
            (
                window.retained[tile][ROWS][0].at,
                window.retained[tile][ROWS][0].earlier
            ),
            (3, 2)
        );
        read_after_legacy_expiry(&mut window, &before, &before, &before_luminance, 19, 1);
        assert_eq!(
            window.extended_turns[tile] & bit(ROWS),
            1,
            "the event is eligible before translating its scanner support"
        );
        read_after_legacy_expiry(&mut window, &before, &now, &luminance, 20, 1);
        assert_eq!(window.readable[tile] & bit(TURNED), 0);
        assert_eq!(
            window.extended_turns[tile] & bit(ROWS),
            expected,
            "period {period}, shift {shift}"
        );
    }
}

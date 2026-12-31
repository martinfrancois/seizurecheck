//! Every way of analysing a video gives each rule set the same result.

#[path = "agreement/first_batch.rs"]
mod first_batch;
#[path = "agreement/scenes.rs"]
mod scenes;
#[path = "agreement/stripes.rs"]
mod stripes;
#[path = "agreement/varied.rs"]
mod varied;
#[path = "agreement/ways.rs"]
mod ways;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use scenes::Clip;
use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS, TRACE_2024};
use stripes::{Rest, Rested};

/// Compares the clips `clip` gives for `seeds` on `workers` threads and prints how many each rule
/// set fails. Gives how many failures for flashes were known before the patterns were read again.
fn check(seeds: std::ops::Range<u64>, workers: usize, clip: impl Fn(u64) -> Clip + Sync) -> u64 {
    let next = AtomicU64::new(seeds.start);
    let known_ahead = AtomicU64::new(0);
    let fails = Mutex::new([0_u32; RULE_SETS.len()]);
    let wrong = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= seeds.end {
                        break;
                    }
                    let clip = clip(seed);
                    let compared = ways::compare(&clip.frames, &clip.ranges);
                    known_ahead.fetch_add(compared.known_ahead, Ordering::Relaxed);
                    for (sum, &fail) in fails.lock().expect("fails").iter_mut().zip(&compared.fails)
                    {
                        *sum += u32::from(fail);
                    }
                    if !compared.differences.is_empty() {
                        let list = compared.differences.join("\n    ");
                        println!("DIFFERS {}\n    {list}", clip.name);
                        wrong.lock().expect("clips").push(clip.name);
                    }
                }
            });
        }
    });
    let clips = seeds.end - seeds.start;
    for (rule_set, fails) in RULE_SETS.iter().zip(fails.into_inner().expect("fails")) {
        println!("{}: {fails} of {clips} clips fail", rule_set.short_name);
    }
    let wrong = wrong.into_inner().expect("clips");
    assert!(
        wrong.is_empty(),
        "{} of {clips} clips differ: {wrong:#?}",
        wrong.len()
    );
    known_ahead.into_inner()
}

/// One known fault never showed here: balanced transitions that a batch counts from an
/// out-of-date copy of shared runs. `each_rule_set_gets_its_own_result_on_random_clips` in
/// `src/analysis/batch_all6.rs` has clips that show it.
#[test]
fn every_way_gives_the_same_results_on_random_scenes() {
    let known_ahead = check(1..61, 4, |seed| scenes::clip(seed, 200));
    assert!(known_ahead > 0, "no clip fails for flashes");
}

/// Bright still stripes are a pattern for NHK/JBA only. Its detector once took over the note
/// "this frame has no pattern" when it separated from ITU-R's, so NHK/JBA passed what it fails
/// alone.
#[test]
fn every_way_fails_bright_stripes_under_nhk_jba_only() {
    for (rate, shown) in [(24, 13), (25, 13), (30, 16)] {
        let clip = stripes::bright(rate, shown);
        let compared = ways::compare(&clip.frames, &clip.ranges);
        let fails = RULE_SETS.map(|rule_set| rule_set.id == NHK_JBA_2020.id);
        assert_eq!(compared.fails, fails, "{}", clip.name);
        assert!(
            compared.differences.is_empty(),
            "{}: {:#?}",
            clip.name,
            compared.differences
        );
    }
}

/// The turning points with the limit of 160 cd/m² and those without it share one state where the two are
/// the same. Bright changes in grey part them. A first batch that takes them for the same where the
/// picture rests in its first frame passes this clip under both rule sets (issue 1175).
#[test]
fn every_way_fails_bright_changes_in_grey_under_nhk_jba_and_trace() {
    let failing = [NHK_JBA_2020.id, TRACE_2024.id];
    let fails = RULE_SETS.map(|rule_set| failing.contains(&rule_set.id));
    for dark_lines in [false, true] {
        let clip = first_batch::bright_grey_that_rests(dark_lines);
        let compared = ways::compare(&clip.frames, &clip.ranges);
        assert_eq!(compared.fails, fails, "{}", clip.name);
        assert_eq!(compared.differences, [""; 0], "{}", clip.name);
    }
}

#[test]
fn every_way_gives_the_same_results_when_the_first_batch_starts_late() {
    check(1..101, 4, first_batch::clip);
}

/// NHK/JBA and ITU-R read the lines of a picture together until the first edge that only NHK/JBA
/// has. A picture over 16,383 pixels wide takes a scan of its own. That scan once missed the edges
/// that only ITU-R has after such a one, so ITU-R passed what it fails alone.
#[test]
fn every_way_fails_stripes_with_soft_edges_in_a_very_wide_picture() {
    let clip = stripes::soft_edged();
    let compared = ways::compare(&clip.frames, &clip.ranges);
    assert_eq!(compared.differences, [""; 0], "{}", clip.name);
    for (rule_set, fails) in RULE_SETS.iter().zip(compared.fails) {
        if [ITU_R_BT1702_3.id, NHK_JBA_2020.id].contains(&rule_set.id) {
            assert!(fails, "{}: {}", rule_set.short_name, clip.name);
        }
    }
}

#[test]
fn every_way_gives_the_same_results_on_varied_scenes() {
    check(1..41, 4, |seed| varied::clip(seed, 120));
}

#[test]
fn every_way_gives_the_same_results_on_moving_flashes() {
    check(1..31, 4, |seed| varied::moving(seed, 80));
}

#[test]
fn every_way_gives_the_same_results_on_quick_flashes() {
    check(1..61, 4, |seed| varied::quick(seed, 100));
}

#[test]
fn every_way_gives_the_same_results_on_flashes_around_a_limit() {
    check(1..101, 4, varied::around_a_limit);
}

#[test]
fn every_way_gives_the_same_results_on_cycles_of_colours() {
    check(1..61, 4, |seed| varied::turning(seed, 150));
}

/// The red counts where the flash is and within the second, also where only the unbroken reading of the
/// red share dates it that late. The first second in which the flash is over the limit begins between
/// the date of that reading and those of the others. The column stays red, so the count per pixel has
/// no flash there and the one over the whole frame decides.
#[test]
fn a_red_that_turns_through_four_colours_refuses_a_moving_flash_the_relaxed_tier_in_every_way() {
    for (turns_at, column, refused) in [(14, 80, true), (14, 304, false), (8, 80, false)] {
        let clip = varied::gentle_over_a_turning_red(turns_at, column);
        let compared = ways::compare(&clip.frames, &clip.ranges);
        assert_eq!(compared.differences, [""; 0], "{}", clip.name);
        for (rule_set, fails) in RULE_SETS.iter().zip(compared.fails) {
            if rule_set.id == NHK_JBA_2020.id {
                assert_eq!(fails, refused, "{}", clip.name);
            }
        }
    }
}

#[test]
fn every_way_gives_the_same_results_on_stripes() {
    check(1..61, 4, stripes::random);
}

#[test]
fn every_way_gives_the_same_results_on_stripes_that_pulse_while_they_move() {
    check(1..31, 4, stripes::pulsing);
}

/// Only NHK/JBA counts the last step of the light stripes, from 200 to 165 cd/m². In that frame it
/// stops sharing the record of the motion with ITU-R. A dark stripe is wider than a tile and
/// learns from the marks of the tiles beside it that the pattern pulses. These marks were once
/// still those of ITU-R, so NHK/JBA passed what it fails alone.
#[test]
fn every_way_fails_light_stripes_that_step_down_under_nhk_jba_only() {
    for (rising, rows, ends) in [(11, 400, false), (12, 460, true)] {
        let clip = stripes::light_that_steps_down(rising, rows, ends);
        let compared = ways::compare(&clip.frames, &clip.ranges);
        let fails = RULE_SETS.map(|rule_set| rule_set.id == NHK_JBA_2020.id);
        assert_eq!(compared.fails, fails, "{}", clip.name);
        assert_eq!(compared.differences, [""; 0], "{}", clip.name);
    }
}

/// Only ITU-R counts the last step of the light stripes here. NHK/JBA once kept the marks of that
/// pulse, so it failed beside the other rule sets what it passes alone. `fails` holds the results
/// alone, and `differences` is empty only when those beside the other five are the same. See
/// `docs/adr/0694-a-pulse-counts-for-a-rule-set-only-by-its-own-count.md`.
#[test]
fn every_way_fails_light_rows_that_part_under_itu_r_only() {
    let clip = stripes::light_rows_that_part();
    let compared = ways::compare(&clip.frames, &clip.ranges);
    assert_eq!(compared.differences, [""; 0], "{}", clip.name);
    for (rule_set, fails) in RULE_SETS.iter().zip(compared.fails) {
        if [ITU_R_BT1702_3.id, NHK_JBA_2020.id].contains(&rule_set.id) {
            let expected = rule_set.id == ITU_R_BT1702_3.id;
            assert_eq!(fails, expected, "{}: {}", rule_set.short_name, clip.name);
        }
    }
}

/// The steps turn back in flat rows of five or six edges, which decides that they change. The
/// command once took such rows for ones without a plateau, and its report for Ofcom alone left out
/// the interpretation `bounded-flat-stripe-turns`.
#[test]
fn every_way_sees_the_turns_of_flat_rows_with_few_edges() {
    let clip = stripes::steps_that_move();
    let compared = ways::compare(&clip.frames, &clip.ranges);
    assert_eq!(compared.differences, [""; 0], "{}", clip.name);
}

#[test]
fn every_way_gives_the_same_results_on_wide_stripes_that_pulse() {
    check(1..61, 4, stripes::wide_pulsing);
}

/// In clip 12 a second reading that starts late is accepted and decides the frames that fail, so a
/// wrong result of that reading shows there.
#[test]
fn every_way_gives_the_same_results_on_stripes_that_move_again_after_a_rest() {
    check(1..13, 4, stripes::rested);
}

/// Stripes that move back after a rest change direction, and the lower area limit applies. A second
/// reading that started too late for the first move passed this clip.
#[test]
fn stripes_that_move_back_after_a_rest_fail_in_every_way() {
    check_rested(true, Rest::Swap(60));
}

/// The same without a change of light and dark. A second reading that started too late failed frames
/// that keep the rule too.
#[test]
fn stripes_that_move_back_after_a_plain_rest_fail_in_every_way() {
    check_rested(true, Rest::Plain);
}

/// Stripes that move on the same way after a rest never change direction. A second reading that
/// started too late took them for pulsing ones and failed this clip.
#[test]
fn stripes_that_move_on_after_a_rest_pass_in_every_way() {
    check_rested(false, Rest::Plain);
}

/// The second reading once took 10-bit and 12-bit stripes for nearly black ones when it looked for a
/// frame without a pattern. It started in the middle of the rest, knew nothing of the first move and
/// passed this clip.
#[test]
fn stripes_in_deep_colour_that_move_back_after_a_rest_fail_in_every_way() {
    for bits in [8, 10, 12] {
        let clip = stripes::deep_colour_that_rests(bits);
        let compared = ways::compare(&clip.frames, &clip.ranges);
        assert_eq!(compared.differences, [""; 0], "{}", clip.name);
        for (rule_set, fails) in RULE_SETS.iter().zip(compared.fails) {
            if rule_set.pattern.is_some() {
                assert!(fails, "{}: {}", rule_set.short_name, clip.name);
            }
        }
    }
}

/// Every way of analysis: each rule set alone and all six, on one thread and on several.
fn check_rested(returns: bool, how: Rest) {
    let clip = Rested {
        size: (480, 45),
        rate: 25,
        lumas: [40, 120],
        bar: 8,
        slow: 2,
        alone: 300,
        shares: [22, 12],
        moving: 30,
        rest: 420,
        how,
        returns,
        last: 30,
        later: 1,
    }
    .clip();
    let compared = ways::compare(&clip.frames, &clip.ranges);
    assert_eq!(compared.differences, [""; 0], "{}", clip.name);
    for (rule_set, fails) in RULE_SETS.iter().zip(compared.fails) {
        if rule_set.pattern.is_some() {
            assert_eq!(fails, returns, "{}: {}", rule_set.short_name, clip.name);
        }
    }
}

/// Reads `SEIZURECHECK_SEEDS`, such as `5000..15000`.
#[test]
#[ignore = "the random scenes on many more clips, for a change to how frames are counted"]
fn every_way_gives_the_same_results_on_many_random_scenes() {
    check(many_seeds(), 6, |seed| scenes::clip(seed, 400));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "late first batches on many more clips, for a change to what a batch takes over"]
fn every_way_gives_the_same_results_on_many_late_first_batches() {
    check(many_seeds(), 6, first_batch::clip);
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the varied scenes on many more clips, for a change to how frames are measured"]
fn every_way_gives_the_same_results_on_many_varied_scenes() {
    check(many_seeds(), 6, |seed| varied::clip(seed, 300));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the moving flashes on many more clips, for a change to how flashes are followed"]
fn every_way_gives_the_same_results_on_many_moving_flashes() {
    check(many_seeds(), 6, |seed| varied::moving(seed, 200));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the quick flashes on many more clips, for a change to how batches are counted"]
fn every_way_gives_the_same_results_on_many_quick_flashes() {
    check(many_seeds(), 6, |seed| varied::quick(seed, 300));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "flashes around a limit on many more clips, for a change to how a limit is compared"]
fn every_way_gives_the_same_results_on_many_flashes_around_a_limit() {
    check(many_seeds(), 6, varied::around_a_limit);
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "cycles of colours on many more clips, for a change to how the red share is followed"]
fn every_way_gives_the_same_results_on_many_cycles_of_colours() {
    check(many_seeds(), 6, |seed| varied::turning(seed, 360));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the pulsing stripes on many more clips, for a change to how patterns are measured"]
fn every_way_gives_the_same_results_on_many_pulsing_stripes() {
    check(many_seeds(), 6, stripes::pulsing);
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the wide pulsing stripes on many more clips, for a change to how motion is shared"]
fn every_way_gives_the_same_results_on_many_wide_stripes_that_pulse() {
    check(many_seeds(), 6, stripes::wide_pulsing);
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the stripes on many more clips, for a change to how patterns are measured"]
fn every_way_gives_the_same_results_on_many_stripes() {
    check(many_seeds(), 6, stripes::random);
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the rested stripes on many more clips, for a change to where patterns are read again"]
fn every_way_gives_the_same_results_on_many_rested_stripes() {
    check(many_seeds(), 6, stripes::rested);
}

fn many_seeds() -> std::ops::Range<u64> {
    scenes::seeds(1_000..3_000)
}

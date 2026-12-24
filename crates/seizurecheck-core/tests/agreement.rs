//! Every way of analysing a video gives each rule set the same result.

#[path = "agreement/scenes.rs"]
mod scenes;
#[path = "agreement/stripes.rs"]
mod stripes;
#[path = "agreement/ways.rs"]
mod ways;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, thread};

use scenes::Clip;
use seizurecheck_core::rule_set::{NHK_JBA_2020, RULE_SETS};

/// Compares the clips `clip` gives for `seeds` on `workers` threads and prints how many each rule
/// set fails.
fn check(seeds: std::ops::Range<u64>, workers: usize, clip: impl Fn(u64) -> Clip + Sync) {
    let next = AtomicU64::new(seeds.start);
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
}

/// One known fault never showed here: balanced transitions that a batch counts from an
/// out-of-date copy of shared runs. `each_rule_set_gets_its_own_result_on_random_clips` in
/// `src/analysis/batch_all6.rs` has clips that show it.
#[test]
fn every_way_gives_the_same_results_on_random_scenes() {
    check(1..61, 4, |seed| scenes::clip(seed, 200));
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

#[test]
fn every_way_gives_the_same_results_on_stripes() {
    check(1..61, 4, stripes::random);
}

/// Reads `SEIZURECHECK_SEEDS`, such as `5000..15000`.
#[test]
#[ignore = "the test before it on many more clips, for a change to how frames are counted"]
fn every_way_gives_the_same_results_on_many_random_scenes() {
    check(many_seeds(), 6, |seed| scenes::clip(seed, 400));
}

/// Reads `SEIZURECHECK_SEEDS` too.
#[test]
#[ignore = "the stripes on many more clips, for a change to how patterns are measured"]
fn every_way_gives_the_same_results_on_many_stripes() {
    check(many_seeds(), 6, stripes::random);
}

fn many_seeds() -> std::ops::Range<u64> {
    let seeds = env::var("SEIZURECHECK_SEEDS").unwrap_or_else(|_| "1000..3000".to_owned());
    let (from, to) = seeds
        .split_once("..")
        .expect("two seeds, as in 5000..15000");
    let seed = |text: &str| text.parse().expect("a seed");
    seed(from)..seed(to)
}

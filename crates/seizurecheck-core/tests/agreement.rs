//! Every way of analysing a video gives each rule set the same result.

#[path = "agreement/scenes.rs"]
mod scenes;
#[path = "agreement/ways.rs"]
mod ways;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, thread};

use seizurecheck_core::rule_set::RULE_SETS;

/// Compares the clips of `seeds` on `workers` threads and prints how many each rule set fails.
fn check(seeds: std::ops::Range<u64>, longest: usize, workers: usize) {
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
                    let clip = scenes::clip(seed, longest);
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
    check(1..61, 200, 4);
}

/// Reads `SEIZURECHECK_SEEDS`, such as `5000..15000`.
#[test]
#[ignore = "the test before it on many more clips, for a change to how frames are counted"]
fn every_way_gives_the_same_results_on_many_random_scenes() {
    let seeds = env::var("SEIZURECHECK_SEEDS").unwrap_or_else(|_| "1000..3000".to_owned());
    let (from, to) = seeds
        .split_once("..")
        .expect("two seeds, as in 5000..15000");
    let seed = |text: &str| text.parse().expect("a seed");
    check(seed(from)..seed(to), 400, 6);
}

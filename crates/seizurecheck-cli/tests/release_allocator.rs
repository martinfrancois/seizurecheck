//! Checks files with the allocator of the released Linux programs and sees when an analysis gives freed
//! memory back at once: always, except in a first pass that a replay of the patterns follows.
//! `release.yml` runs it, because only a release builds for musl.
#![cfg(target_env = "musl")]

#[path = "../src/allocator.rs"]
mod allocator;
mod support;

use std::ffi::c_long;
use std::sync::Mutex;

use mimalloc::sys::{
    mi_option_arena_purge_immediate_size, mi_option_arena_purge_mult, mi_option_purge_delay,
};
use seizurecheck::{CheckOptions, Progress, check_with};
use support::{fixture, scratch, write_two_bursts_of_stripes};

/// The size in KiB from which on mimalloc gives a block back at once.
fn at_once_from() -> c_long {
    mimalloc::option_get(mi_option_arena_purge_immediate_size)
}

/// Notes each pass over the frames and whether every block goes back at once when it starts.
#[derive(Default)]
struct Passes(Mutex<Vec<(String, bool)>>);

impl Progress for Passes {
    fn pass(&self, stage: &str, _: Option<u64>, _: u64) {
        let mut passes = self.0.lock().expect("no panic while it is held");
        passes.push((stage.to_owned(), at_once_from() == 0));
    }
}

/// The memory the process holds, in KiB.
fn held() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("the status of the process");
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let number = line.and_then(|line| line.trim().strip_suffix(" kB"));
    number.expect("a size").parse().expect("a number")
}

/// Leaves 64 MiB of freed memory waiting when the check starts again, at the step of that name, and notes
/// what the process holds then and at the start of the second analysis.
struct Restart {
    step: &'static str,
    /// Whether the second analysis gives freed memory back at once.
    at_once: bool,
    noted: Mutex<Vec<u64>>,
}

impl Progress for Restart {
    fn step(&self, stage: &str, _: u64) {
        if stage == self.step {
            let blocks: Vec<_> = (0..16).map(|_| vec![1_u8; 4 << 20]).collect();
            drop(std::hint::black_box(blocks));
            let mut noted = self.noted.lock().expect("no panic while it is held");
            noted.push(held());
        }
    }

    fn pass(&self, _: &str, _: Option<u64>, _: u64) {
        let mut noted = self.noted.lock().expect("no panic while it is held");
        if noted.len() == 1 {
            assert_eq!(at_once_from() == 0, self.at_once, "after {}", self.step);
            noted.push(held());
        }
    }
}

fn a_check_that_starts_again_gives_back_first_what_waits() {
    // Where the 200th picture starts in the video that is damaged below.
    const PICTURE_200: usize = 42_224;

    // Only being asked to can give the blocks back now: they would wait for ten minutes. What waits
    // since the checks before goes back here, as its shorter time would count for all of its area.
    mimalloc::option_set(mi_option_purge_delay, 150_000);
    mimalloc::collect(true);
    let mut options = CheckOptions::default();
    options.memory = Some(1_000_000_000);
    options.threads = 8.try_into().expect("not 0");
    options.give_back_at_once = Some(allocator::give_back_at_once);

    // The parallel pass ends at the first smaller picture, which is enlarged unevenly, and the check starts
    // again in one pass.
    let shrinks = fixture("vp8-picture-shrinks-partway.webm");
    // A damaged picture ends the parallel pass on several decoder threads. The check starts again with
    // another parallel pass on one, which ends there too.
    let damaged = scratch("a_check_that_starts_again").join("damaged.mov");
    let mut video = std::fs::read(fixture("prores-bursts-at-100.mov")).expect("read the video");
    video[PICTURE_200 + 4] = 0;
    std::fs::write(&damaged, video).expect("write the damaged video");

    for (path, step, at_once, has_a_verdict) in [
        (shrinks, "restarting full analysis", true, true),
        (damaged, "retrying with one decoder thread", false, false),
    ] {
        let restart = Restart {
            step,
            at_once,
            noted: Mutex::default(),
        };
        let checked = check_with(&path, &options, &restart, |_| ());
        assert_eq!(checked.is_ok(), has_a_verdict, "{step}");

        let noted = restart.noted.into_inner().expect("no panic");
        let [waiting, second] = noted[..] else {
            panic!("{step}: one restart and one analysis after it: {noted:?}");
        };
        assert!(
            second + 48 * 1024 < waiting,
            "{step}: {waiting} KiB with 64 MiB waiting, {second} KiB at the start of the second analysis"
        );
    }
}

// One test, as the options are for the whole process.
#[test]
fn freed_memory_waits_only_in_a_first_pass_before_a_replay() {
    allocator::configure();
    assert_eq!(mimalloc::option_get(mi_option_purge_delay), 25);
    assert_eq!(mimalloc::option_get(mi_option_arena_purge_mult), 4);
    let waits = at_once_from();
    assert!(waits > 1024 * 1024, "even a block of 1 GiB waits: {waits}");
    let path =
        scratch("freed_memory_waits_only_in_a_first_pass_before_a_replay").join("stripes.apng");
    write_two_bursts_of_stripes(&path);

    let mut reports = Vec::new();
    // What chooses the pass by the memory: `the_memory_chooses_the_pass_over_a_small_clip` in run.rs.
    // 8 threads replay in parallel, 4 one stretch after the other, and one thread measures every frame
    // in detail at once.
    for (case, threads, memory, replay) in [
        (
            "full parallel pass",
            8,
            1_000_000_000,
            Some("parallel replay including retries"),
        ),
        (
            "the same on 4 threads",
            4,
            1_000_000_000,
            Some("detailed replay"),
        ),
        (
            "small parallel pass",
            8,
            250_000_000,
            Some("parallel replay including retries"),
        ),
        ("one pass", 1, 1_000_000_000, None),
    ] {
        let mut options = CheckOptions::default();
        options.memory = Some(memory);
        options.threads = threads.try_into().expect("not 0");
        options.give_back_at_once = Some(allocator::give_back_at_once);
        let passes = Passes::default();
        let html = check_with(&path, &options, &passes, |checked| {
            let mut html = Vec::new();
            checked.html().expect("a report")(&mut html).expect("it is written");
            html
        });

        let passes = passes.0.into_inner().expect("no panic");
        let (first, after) = passes.split_first().expect("a first pass");
        assert_eq!(*first, ("analysing".to_owned(), replay.is_none()), "{case}");
        assert!(
            after.iter().all(|(_, at_once)| *at_once),
            "{case}: {after:?}"
        );
        let replayed = after.iter().find(|(stage, _)| stage.contains("replay"));
        assert_eq!(replayed.map(|(stage, _)| &**stage), replay, "{case}");
        assert_eq!(at_once_from(), waits, "{case}: at the end");
        reports.push(html.expect("a verdict"));
    }
    assert!(
        reports.iter().all(|html| *html == reports[0]),
        "the reports are the same"
    );
    a_check_that_starts_again_gives_back_first_what_waits();
}

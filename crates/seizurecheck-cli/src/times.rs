//! Phase times of one run, for an experiment.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub(crate) static CAPTURED: AtomicU64 = AtomicU64::new(0);
pub(crate) static ENCODED: AtomicU64 = AtomicU64::new(0);
pub(crate) static BYTES: AtomicU64 = AtomicU64::new(0);
pub(crate) static ENCODING_NS: AtomicU64 = AtomicU64::new(0);
pub(crate) static KEEPING_NS: AtomicU64 = AtomicU64::new(0);
pub(crate) static SENDING_NS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn add(to: &AtomicU64, since: Instant) {
    let ns = u64::try_from(since.elapsed().as_nanos()).unwrap_or(0);
    to.fetch_add(ns, Ordering::Relaxed);
}

pub(crate) fn at(what: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    if std::env::var_os("SC_TIMES").is_none() {
        return;
    }
    let start = START.get_or_init(Instant::now);
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let ticks: Vec<u64> = stat
        .rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .skip(11)
        .take(2)
        .filter_map(|field| field.parse().ok())
        .collect();
    let cpu = ticks.iter().sum::<u64>();
    let read = |of: &AtomicU64| of.load(Ordering::Relaxed);
    eprintln!(
        "TIMES {:9.3} s cpu {:6}.{:02} captured {} encoded {} MB {} encoding {} ms keeping {} ms sending {} ms | {what}",
        start.elapsed().as_secs_f64(),
        cpu / 100,
        cpu % 100,
        read(&CAPTURED),
        read(&ENCODED),
        read(&BYTES) / 1_000_000,
        read(&ENCODING_NS) / 1_000_000,
        read(&KEEPING_NS) / 1_000_000,
        read(&SENDING_NS) / 1_000_000,
    );
}

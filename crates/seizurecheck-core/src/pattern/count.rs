//! Throwaway: what each pattern search of the first pass cost and found.
#![allow(missing_docs, clippy::all, clippy::pedantic, dead_code)]
use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub(crate) const PHASES: usize = 30;
pub(crate) const COUNTS: usize = 100;
struct Watch {
    on: bool,
    last: Instant,
    at: usize,
    ns: [u64; PHASES],
    n: [u64; COUNTS],
    note: String,
}
thread_local! { static W: RefCell<Watch> = RefCell::new(Watch { on: false, last: Instant::now(), at: 0, ns: [0; PHASES], n: [0; COUNTS], note: String::new() }); }
static OUT: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
fn out() -> Option<&'static Mutex<std::fs::File>> {
    OUT.get_or_init(|| {
        std::env::var_os("SC_COUNT").map(|p| Mutex::new(std::fs::File::create(p).expect("count file")))
    })
    .as_ref()
}
pub(crate) fn line(text: &str) {
    if let Some(file) = out() {
        let _ = file.lock().unwrap().write_all(text.as_bytes());
    }
}
pub(crate) fn begin() {
    if out().is_none() { return; }
    W.with_borrow_mut(|w| { w.on = true; w.last = Instant::now(); w.at = 0; w.ns = [0; PHASES]; w.n = [0; COUNTS]; w.note.clear(); });
}
pub(crate) fn mark(phase: usize) {
    W.with_borrow_mut(|w| if w.on { let now = Instant::now(); w.ns[w.at] += (now - w.last).as_nanos() as u64; w.last = now; w.at = phase; });
}
pub(crate) fn phase() -> usize { W.with_borrow(|w| w.at) }
pub(crate) fn add(at: usize, by: u64) {
    W.with_borrow_mut(|w| if w.on { w.n[at] += by; });
}
pub(crate) fn on() -> bool { W.with_borrow(|w| w.on) }
pub(crate) fn note(text: &str) {
    W.with_borrow_mut(|w| if w.on { w.note.push(' '); w.note.push_str(text); });
}
pub(crate) fn end(kind: &str, what: &str) {
    if out().is_none() { return; }
    let text = W.with_borrow_mut(|w| {
        let now = Instant::now(); w.ns[w.at] += (now - w.last).as_nanos() as u64; w.on = false;
        let mut s = format!("{kind} {what}{} | ", w.note);
        for v in w.ns { let _ = write!(s, "{v} "); }
        s.push_str("| ");
        for v in w.n { let _ = write!(s, "{v} "); }
        s.push('\n'); s
    });
    line(&text);
}

pub(crate) struct Within(usize);
pub(crate) fn within(at: usize) -> Within { let was = phase(); mark(at); Within(was) }
impl Drop for Within { fn drop(&mut self) { mark(self.0); } }
pub(crate) fn many(at: usize, groups: [&[bool]; 4]) { for (i, g) in groups.iter().enumerate() { add(at + i, g.iter().filter(|&&v| v).count() as u64); } }

/// Whether the last search on this thread read more than half of the lines, or drew planes.
pub(crate) fn went_on() -> bool { W.with_borrow(|w| w.n[58] > 0 || w.n[56] > 0 || w.ns[13] > 0) }
pub(crate) fn wanted() -> bool { out().is_some() }

/// Counts one run of stripes while planes are drawn; every 32nd is timed.
pub(crate) struct Run(Option<(usize, Option<Instant>)>);
pub(crate) fn run_begins(pixels: usize, strong: bool) -> Run {
    W.with_borrow_mut(|w| {
        if !w.on || !(20..29).contains(&w.at) || w.at == 24 || strong != (w.at < 24) { return Run(None); }
        let base = if w.at < 24 { 64 + w.at - 20 } else { 80 + w.at - 25 };
        w.n[base] += 1; w.n[base + 4] += pixels as u64;
        Run(Some((base + 8, w.n[base].is_multiple_of(32).then(Instant::now))))
    })
}
impl Drop for Run { fn drop(&mut self) { if let Some((at, Some(since))) = self.0 { let ns = since.elapsed().as_nanos() as u64; W.with_borrow_mut(|w| w.n[at] += 32 * ns); } } }

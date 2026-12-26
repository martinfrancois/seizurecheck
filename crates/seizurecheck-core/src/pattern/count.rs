//! Throwaway: what each pattern search of the first pass cost and found.
#![allow(missing_docs, clippy::all, clippy::pedantic, dead_code)]
use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub(crate) const PHASES: usize = 20;
pub(crate) const COUNTS: usize = 64;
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

pub(crate) struct Within(usize);
pub(crate) fn within(at: usize) -> Within { let was = phase(); mark(at); Within(was) }
impl Drop for Within { fn drop(&mut self) { mark(self.0); } }
pub(crate) fn many(at: usize, groups: [&[bool]; 4]) { for (i, g) in groups.iter().enumerate() { add(at + i, g.iter().filter(|&&v| v).count() as u64); } }

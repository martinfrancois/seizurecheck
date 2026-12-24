//! Where threads wait for each other, unless one of them panics.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

/// Lets a fixed number of threads go on only when all of them have arrived, as often as they need.
///
/// [`std::sync::Barrier`] does the same, but the others wait for ever for a thread that panicked on
/// its way, and the check never ends. Here each thread holds a [`Guard`], and its panic sends the
/// others away. Why: `docs/adr/0640-a-panic-in-one-replay-thread-sends-the-others-away.md`.
pub(super) struct Rendezvous {
    threads: usize,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    arrived: usize,
    /// How often all threads have met.
    met: usize,
    panicked: bool,
}

/// Marks the rendezvous when its thread panics while it holds this.
pub(super) struct Guard<'a>(&'a Rendezvous);

impl Rendezvous {
    pub(super) fn new(threads: usize) -> Self {
        Self {
            threads,
            state: Mutex::default(),
            changed: Condvar::new(),
        }
    }

    pub(super) fn guard(&self) -> Guard<'_> {
        Guard(self)
    }

    /// Waits until all threads have arrived, and is `Some(true)` for exactly one of them. `None`
    /// when they can't all arrive because a thread panicked: the caller then has to stop.
    pub(super) fn wait(&self) -> Option<bool> {
        let mut state = self.state();
        state.arrived += 1;
        if state.arrived == self.threads {
            state.arrived = 0;
            state.met += 1;
            self.changed.notify_all();
            return Some(true);
        }
        let met = state.met;
        let state = self
            .changed
            .wait_while(state, |state| state.met == met && !state.panicked)
            .unwrap_or_else(PoisonError::into_inner);
        // A thread that panicked after all had met does not undo that they met.
        (state.met != met).then_some(false)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.state().panicked = true;
            self.0.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rendezvous;
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    const THREADS: usize = 4;

    /// What each thread got from its waits when they meet up to three times and thread 0 panics
    /// after it has met the others `panics_after` times. Threads that wait for more than a minute
    /// fail the test and are left behind.
    fn meet_three_times(panics_after: Option<usize>) -> Vec<Vec<Option<bool>>> {
        let rendezvous = Arc::new(Rendezvous::new(THREADS));
        let (sender, results) = mpsc::channel();
        for thread in 0..THREADS {
            let rendezvous = Arc::clone(&rendezvous);
            let sender = sender.clone();
            thread::spawn(move || {
                let _guard = rendezvous.guard();
                let mut waits = Vec::new();
                for round in 0..3 {
                    if thread == 0 && panics_after == Some(round) {
                        sender.send(waits).expect("the test listens");
                        panic!("a mistake in thread 0");
                    }
                    waits.push(rendezvous.wait());
                    if waits.last() == Some(&None) {
                        break;
                    }
                }
                sender.send(waits).expect("the test listens");
            });
        }
        (0..THREADS)
            .map(|_| {
                results
                    .recv_timeout(Duration::from_secs(60))
                    .expect("a thread waits for ever")
            })
            .collect()
    }

    fn leaders(waits: &[Vec<Option<bool>>], round: usize) -> usize {
        waits
            .iter()
            .filter(|waits| waits.get(round) == Some(&Some(true)))
            .count()
    }

    #[test]
    fn all_threads_meet_each_time_and_one_leads() {
        for _ in 0..100 {
            let waits = meet_three_times(None);
            assert!(
                waits
                    .iter()
                    .all(|waits| waits.len() == 3 && !waits.contains(&None)),
                "{waits:?}"
            );
            for round in 0..3 {
                assert_eq!(leaders(&waits, round), 1, "{waits:?}");
            }
        }
    }

    #[test]
    fn a_panic_before_any_meeting_sends_the_others_away() {
        for panics_after in 0..3 {
            let waits = meet_three_times(Some(panics_after));
            let sent_away = waits
                .iter()
                .filter(|waits| waits.len() == panics_after + 1 && waits[panics_after].is_none())
                .count();
            assert_eq!(sent_away, THREADS - 1, "{waits:?}");
            for round in 0..panics_after {
                assert_eq!(leaders(&waits, round), 1, "{waits:?}");
            }
        }
    }
}

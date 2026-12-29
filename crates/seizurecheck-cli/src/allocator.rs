//! The memory allocator of the Linux programs of a release. They are built for musl, whose own
//! allocator has one lock for all threads and asks the system for every block of 128 KiB or more.
//! Only the program picks it: the tests that check files through the library keep their own. Why this one
//! and its settings: `docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md`.

use std::ffi::c_long;

use mimalloc::MiMalloc;
use mimalloc::sys::{
    mi_option_arena_purge_immediate_size, mi_option_arena_purge_mult, mi_option_purge_delay,
};

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// How many milliseconds, times [`TIMES`], after the first freed block of one of mimalloc's areas all
/// that waits in that area may go back to the system. A longer delay raises the peak memory, a shorter
/// one costs page faults.
const PURGE_DELAY: c_long = 25;

/// mimalloc's own factor, set here so that a variable for another program can't change it.
const TIMES: c_long = 4;

/// The size in KiB from which on a freed block goes back without the delay. No block is as large as
/// 4 GiB, so all of them wait.
const NO_BLOCK: c_long = 4 * 1024 * 1024;

/// The same for a size that every block has.
const EVERY_BLOCK: c_long = 0;

/// Sets how long the allocator keeps freed memory. Call it before the first analysis.
pub fn configure() {
    mimalloc::option_set(mi_option_purge_delay, PURGE_DELAY);
    mimalloc::option_set(mi_option_arena_purge_mult, TIMES);
    give_back_at_once(false);
}

/// Whether freed memory goes back to the system at once or after the delay. Other threads may
/// allocate and free meanwhile. The delay itself stays: it is what sees to the blocks that wait
/// already.
pub fn give_back_at_once(at_once: bool) {
    let from = if at_once { EVERY_BLOCK } else { NO_BLOCK };
    mimalloc::option_set(mi_option_arena_purge_immediate_size, from);
}

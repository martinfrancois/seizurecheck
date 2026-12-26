//! The memory allocator of the Linux programs of a release. They are built for musl, whose own
//! allocator has one lock for all threads and asks the system for every block of 128 KiB or more.
//! Only the program picks it: a program that uses the library keeps its own. Why this one and its
//! settings: `docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md`.

use libmimalloc_sys::{mi_option_set, mi_option_t};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// `mi_option_purge_delay` of `mimalloc.h`, which the crate has no name for.
const PURGE_DELAY: mi_option_t = 15;

/// How long freed memory stays with the program before the system gets it back. A longer delay
/// raises the peak memory, a shorter one costs page faults.
const PURGE_DELAY_MILLISECONDS: std::ffi::c_long = 100;

/// Sets how long the allocator keeps freed memory. Call it before the first analysis.
pub fn configure() {
    #[expect(
        unsafe_code,
        reason = "mi_option_set stores a number for a known option and takes no pointer"
    )]
    unsafe {
        mi_option_set(PURGE_DELAY, PURGE_DELAY_MILLISECONDS);
    }
}

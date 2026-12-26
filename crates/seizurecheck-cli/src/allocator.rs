//! The memory allocator of the Linux programs of a release. They are built for musl, whose own
//! allocator has one lock for all threads and asks the system for every block of 128 KiB or more.
//! Only the program picks it: a program that uses the library keeps its own. Why this one and its
//! settings: `docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md`.

use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// How long freed memory stays with the program before the system gets it back: 100 ms, because
/// mimalloc waits four times this long (its option `arena_purge_mult`). A longer delay raises the peak
/// memory, a shorter one costs page faults.
const PURGE_DELAY_MILLISECONDS: std::ffi::c_long = 25;

/// Sets how long the allocator keeps freed memory. Call it before the first analysis.
pub fn configure() {
    mimalloc::option_set(
        mimalloc::sys::mi_option_purge_delay,
        PURGE_DELAY_MILLISECONDS,
    );
}

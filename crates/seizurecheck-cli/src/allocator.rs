//! Throwaway: musl or mimalloc by `ZZ_ALLOC=sys`, and the delay by `ZZ_PURGE`.
#![allow(unsafe_code, clippy::all)]
use libmimalloc_sys::{mi_option_set, mi_option_t};
use mimalloc::MiMalloc;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU8, Ordering};

struct Switch;
static WAY: AtomicU8 = AtomicU8::new(0);
unsafe extern "C" {
    fn getenv(name: *const std::ffi::c_char) -> *const std::ffi::c_char;
}
#[inline]
fn system() -> bool {
    match WAY.load(Ordering::Relaxed) {
        0 => {
            let value = unsafe { getenv(c"ZZ_ALLOC".as_ptr()) };
            let way = if !value.is_null() && unsafe { *value } == b's' as std::ffi::c_char { 1 } else { 2 };
            WAY.store(way, Ordering::Relaxed);
            way == 1
        }
        way => way == 1,
    }
}
unsafe impl GlobalAlloc for Switch {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe { if system() { System.alloc(l) } else { MiMalloc.alloc(l) } }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        unsafe { if system() { System.alloc_zeroed(l) } else { MiMalloc.alloc_zeroed(l) } }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { if system() { System.dealloc(p, l) } else { MiMalloc.dealloc(p, l) } }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        unsafe { if system() { System.realloc(p, l, n) } else { MiMalloc.realloc(p, l, n) } }
    }
}
#[global_allocator]
static ALLOCATOR: Switch = Switch;
const PURGE_DELAY: mi_option_t = 15;
pub fn configure() {
    let delay = std::env::var("ZZ_PURGE").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    unsafe { mi_option_set(PURGE_DELAY, delay) }
}

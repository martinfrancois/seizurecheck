//! Checks that glibc's allocator, with the settings of the command, refuses no block while there
//! is memory. This is the only test here, because it moves the end of the program's own heap.
//! Why: `docs/adr/0701-blocks-from-128-kib-get-a-mapping-of-their-own.md`.
//!
//! It notices a setting that lets an arena refuse a block. It doesn't notice when the command sets
//! nothing at all: `.cargo/config.toml` names the same threshold for every test.

#![cfg(all(target_os = "linux", target_env = "gnu"))]

use std::path::Path;
use std::thread;

use seizurecheck::{CheckOptions, check};

/// The sizes of the blocks to ask for, each with the bytes left free at the end of the heap before.
/// The rest is too small for the block, and large enough for glibc to trim the arena when it gives
/// the rest up for new memory.
const CASES: [(usize, usize); 3] = [
    // The largest block below the threshold of 128 KiB. It fails when an arena keeps less spare
    // memory than that.
    (131_048, 100_000),
    // The smallest block that never fits into what a trim leaves on pages of 4 KiB. It fails when the
    // threshold is above it. A threshold between the two would depend on how the pages round.
    (135_176, 100_000),
    // The block of the check that aborted.
    (150_688, 136_000),
];

/// The size of a heap of a thread's arena, on which each heap is also aligned.
const HEAP: usize = 64 << 20;

/// The bytes from the end of `block` to the end of the heap it lies in.
fn room_behind(block: &Vec<u8>) -> usize {
    let end = block.as_ptr() as usize + block.capacity();
    end.next_multiple_of(HEAP) - end
}

/// Fills the current heap of this thread's arena until one piece of about `rest` bytes is left.
fn fill_heap(rest: usize) -> Vec<Vec<u8>> {
    let mut blocks = Vec::with_capacity(4096);
    for size in [100_000, 4_000] {
        blocks.push(Vec::with_capacity(size));
        while room_behind(&blocks[blocks.len() - 1]) > rest + size {
            blocks.push(Vec::with_capacity(size));
        }
    }
    // glibc has only used the start of the rest so far. A block in it that is given back turns all
    // of it into one free piece.
    let room = room_behind(&blocks[blocks.len() - 1]);
    drop(std::hint::black_box(Vec::<u8>::with_capacity(room - 64)));
    blocks
}

/// Moves the end of the program's own heap, as other code in the process may. glibc's main arena
/// then can't join new memory to its old memory, just as after a `brk` that failed.
fn move_the_break() {
    #[expect(unsafe_code, reason = "declares the C library's sbrk")]
    unsafe extern "C" {
        fn sbrk(increment: isize) -> *mut std::ffi::c_void;
    }
    #[expect(
        unsafe_code,
        reason = "sbrk only adds memory here, which nothing uses, and no other thread moves the \
                  break now: the test's main thread waits"
    )]
    let old = unsafe { sbrk(4096) };
    assert_ne!(old as isize, -1, "the break did not move");
}

#[test]
fn a_block_is_given_when_a_thread_has_filled_its_heap() {
    // Any check sets up the allocator, also one of a file that isn't there.
    check(Path::new("no such file"), &CheckOptions::default()).expect_err("no such file");
    for (size, rest) in CASES {
        thread::spawn(move || {
            let _full = fill_heap(rest);
            let mut given = Vec::new();
            for attempt in 1..=8 {
                move_the_break();
                let mut block = Vec::<u8>::new();
                let refusal = block.try_reserve_exact(size).err();
                assert_eq!(refusal, None, "{size} bytes, attempt {attempt}");
                given.push(block);
            }
        })
        .join()
        .expect("every block was given");
    }
}

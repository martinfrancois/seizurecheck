#!/usr/bin/env bash
# variant.sh plain|mimalloc|debug|secure: changes the checkout into that variant.
set -euo pipefail
allocator=crates/seizurecheck-cli/src/allocator.rs
case $1 in
  plain) sed -i 's/^#\[global_allocator\]$/#[allow(dead_code)]/' $allocator; ! grep -q global_allocator $allocator ;;
  mimalloc) ;;
  3.7.2 | 3.7.2-large)
    sed -i 's#gate/mimalloc-3.6.1/#gate/mimalloc-3.7.2/#' crates/seizurecheck-cli/Cargo.toml
    cp gate/Cargo.lock.3.7.2 Cargo.lock
    [ "$1" = 3.7.2 ] || sed -i 's/^\[env\]$/&\nMIMALLOC_DEFINES = "MI_ENABLE_LARGE_PAGES=1"/' .cargo/config.toml ;;
  debug | secure)
    sed -i -E "s/^((libmimalloc-sys|mimalloc) = .*)\"no_thp\"\]/\1\"no_thp\", \"$1\"]/" crates/seizurecheck-cli/Cargo.toml
    grep -q "\"no_thp\", \"$1\"\]" crates/seizurecheck-cli/Cargo.toml
    sed -i 's/^pub fn configure() {$/&\n    gate_control();/' $allocator
    cat >>$allocator <<'R'

/// Puts one memory error into the program when the gate asks for it.
#[allow(unsafe_code)]
fn gate_control() {
    use std::alloc::{Layout, alloc, dealloc};
    use std::hint::black_box;
    let Ok(fault) = std::env::var("SC_GATE_CONTROL") else {
        return;
    };
    let layout = Layout::from_size_align(24, 8).unwrap();
    unsafe {
        let block = black_box(alloc(layout));
        if fault == "overflow" {
            black_box(block.add(24)).write_volatile(1);
        } else {
            dealloc(block, layout);
        }
        dealloc(black_box(block), layout);
    }
}
R
    ;;
esac
git diff --stat

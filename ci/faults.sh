# in the container: clippy, tests, then the tests with each fault put in
set -o pipefail; F=crates/seizurecheck-cli/src/fingerprint.rs
cargo clippy --locked -p seizurecheck-cli --all-targets -- -D warnings 2>&1 | grep -vE "Compiling|Checking" | tail -40; echo "clippy exit $?"
t() { cargo test --locked -p seizurecheck-cli --lib --test library --no-fail-fast 2>&1 | grep -E "FAILED|^error|test result"; }
t
cp $F /tmp/f.rs
fault() { python3 -c "" 2>/dev/null; perl -0pi -e "$2" $F; if cmp -s $F /tmp/f.rs; then echo "$1: NOT PUT IN"; else echo "== $1"; t; fi; cp /tmp/f.rs $F; }
fault "fingerprint not compared" 's/if now == \*before \{/if now == *before || true {/'
fault "last look at the blocks not compared" 's/again == \*\*before/again == **before || true/'
fault "last look at the whole not compared" 's/again == \(\*size, \*digest\)/again == (*size, *digest) || true/'
fault "order of the blocks lost" 's/digests.sort_unstable_by_key\(\|&\(place, _\)\| place\);//'
fault "fingerprint beside the analysis always differs" 's/if now == \*before \{/if now == *before \&\& false {/'
fault "a drop cancels nothing beside" 's/(impl Drop for Beside.*?)self\.cancel\.store\(true, Ordering::Relaxed\);/$1/s'
fault "a drop cancels no last look" 's/(impl Drop for PendingUnchanged.*?)self\.cancel\.store\(true, Ordering::Relaxed\);/$1/s'

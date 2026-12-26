set -e
C=crates/seizurecheck-core
sed -i 's/^mod motion;/pub mod motion;/; s/^pub(crate) mod motion;/pub mod motion;/' $C/src/pattern.rs $C/src/pattern/mod.rs 2>/dev/null || true
sed -i 's/^mod pattern;/pub mod pattern;/; s/^pub(crate) mod pattern;/pub mod pattern;/' $C/src/lib.rs
sed -i 's/let rules = \[.*/let rules = [ITU_R_BT1702_3];/; s/ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1/ITU_R_BT1702_3/; s/    println!("{pts} frames{line}");/    println!("{pts} frames{line}"); for (k, v) in seizurecheck_core::pattern::motion::LAB.lock().unwrap().iter() { println!("{k:?} {v}"); }/' $C/examples/lab1077.rs
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
sed -i '/^\[profile.release.package.seizurecheck-core\]/,/^codegen-units/s/codegen-units = 1/codegen-units = 16/' Cargo.toml
RUSTFLAGS=--cap-lints=allow cargo build --release -p seizurecheck-core --example lab1077
for c in "24 alias 33.6 18.9 32.2 25 8"; do set -- $c
 python3 lab/gen.py $2 1080 40 "${@:3}" | target/release/examples/lab1077 1920 1080 $1 srgb 2>&1 | sed 's/^/RESULT /'; done

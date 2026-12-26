set -e
cp lab/dbg-motion.rs crates/seizurecheck-core/src/pattern/motion.rs
sed -i 's/^mod motion;/pub mod motion;/' crates/seizurecheck-core/src/pattern.rs crates/seizurecheck-core/src/pattern/mod.rs 2>/dev/null || true
sed -i 's/let rules = \[.*/let rules = [NHK_JBA_2020];/; s/    println!("{pts} frames{line}");/    println!("{pts} frames{line} kinds {:?}", seizurecheck_core::pattern::motion::LAB.lock().unwrap().0);/; s/ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1/NHK_JBA_2020/' crates/seizurecheck-core/examples/lab1077.rs
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
sed -i '/^\[profile.release.package.seizurecheck-core\]/,/^codegen-units/s/codegen-units = 1/codegen-units = 16/' Cargo.toml
RUSTFLAGS=--cap-lints=allow cargo build --release -p seizurecheck-core --example lab1077
for c in "15 alias 46.2 8 20 30 20" "15 alias 46.0 12 20 30 20" "60 alias 42.2 10 20 25 10" "15 alias 24.2 10 20 30 10" "15 pulse 3 10 10 60 20"; do set -- $c
 echo "RESULT == $c"; python3 lab/gen.py $2 1080 40 "${@:3}" | target/release/examples/lab1077 1920 1080 $1 srgb 2>&1 | sed 's/^RESULT //; s/^/RESULT /'; done

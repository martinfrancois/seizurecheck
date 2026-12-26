# build.sh plain|generate|use, in the CI container. The flags reach only the program, not xtask or the build scripts.
set -euxo pipefail
way=$1; out=/work/pgo/out; mkdir -p $out /work/pgo/raw
export SOURCE_DATE_EPOCH=1766700000
cargo build --package xtask; x=$CARGO_TARGET_DIR/debug/xtask
case $way in
  plain) ;;
  generate) export CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f%s' -Cprofile-generate=/work/pgo/raw -Cllvm-args=-instrprof-atomic-counter-update-all) ;;
  use)
    rustup component add llvm-tools
    profdata=$(find "$(rustc --print sysroot)" -name llvm-profdata)
    ls -la /work/pgo/raw; $profdata merge -o $out/seizurecheck.profdata /work/pgo/raw/*.profraw
    $profdata show $out/seizurecheck.profdata
    export CARGO_ENCODED_RUSTFLAGS=$(printf '%s\x1f%s' -Cprofile-use=$out/seizurecheck.profdata -Cllvm-args=-pgo-warn-missing-function) ;;
esac
rm -rf dist; time "$x" dist --target x86_64-unknown-linux-musl 2>&1 | tee $out/build.$way.log | tail -40
mkdir -p /work/pgo/$way; tar xzf dist/*.tar.gz -C /work/pgo/$way --strip-components=1
[ $way = generate ] || cp /work/pgo/$way/seizurecheck $out/seizurecheck.$way

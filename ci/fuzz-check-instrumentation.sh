#!/usr/bin/env bash
# Check C object instrumentation, rather than inferring it from Rust coverage.
set -euo pipefail
prefix=${1:?usage: ci/fuzz-check-instrumentation.sh PREFIX}
for library in avcodec avformat avutil; do
    symbols=$(nm -u "$prefix/lib/lib${library}.a" 2>/dev/null)
    for symbol in __asan_report_load __sanitizer_cov_8bit_counters_init __sanitizer_cov_pcs_init __sanitizer_cov_trace; do
        if ! [[ "$symbols" == *"$symbol"* ]]; then
            echo "lib${library}.a lacks $symbol instrumentation" >&2
            exit 1
        fi
    done
done
printf 'FFmpeg C libraries contain ASan, counters, PC tables and comparison callbacks\n'

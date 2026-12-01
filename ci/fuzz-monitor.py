#!/usr/bin/env python3
"""Bound aggregate process-group RSS during a fuzz run; this is not a cgroup limit."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import time


def usage_bytes(group):
    total = 0
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit():
            continue
        try:
            fields = (entry / 'stat').read_text().rsplit(') ', 1)[1].split()
            if int(fields[2]) == group:
                total += int(fields[21]) * os.sysconf('SC_PAGE_SIZE')
        except (FileNotFoundError, ProcessLookupError):
            continue
    return total


def available_bytes():
    for line in Path('/proc/meminfo').read_text().splitlines():
        if line.startswith('MemAvailable:'):
            return int(line.split()[1]) * 1024
    raise RuntimeError('cannot read memory reserve "MemAvailable": Linux /proc/meminfo must expose it')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--log', required=True)
    parser.add_argument('--limit-mib', type=int, default=4096)
    parser.add_argument('--reserve-mib', type=int, default=4096)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.command[:1] == ['--']:
        args.command = args.command[1:]
    if not args.command or min(args.limit_mib, args.reserve_mib) <= 0:
        parser.error('cannot start memory monitor: provide a command and positive memory limits')
    peak = 0
    reason = None
    with open(args.log, 'x', encoding='utf-8') as log:
        process = subprocess.Popen(args.command, start_new_session=True)
        def stop(signum, _frame):
            nonlocal reason
            reason = f'signal {signum}'
            raise SystemExit(128 + signum)

        signal.signal(signal.SIGTERM, stop)
        start = time.monotonic()
        try:
            while process.poll() is None:
                rss = usage_bytes(process.pid)
                peak = max(peak, rss)
                available = available_bytes()
                if rss >= args.limit_mib * 1024**2:
                    reason = 'aggregate RSS threshold'
                elif available < args.reserve_mib * 1024**2:
                    reason = 'available RAM reserve'
                if reason:
                    os.killpg(process.pid, signal.SIGTERM)
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        pass
                    # Children must also end if the process leader exited first.
                    try:
                        os.killpg(process.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    process.wait()
                    break
                time.sleep(0.25)
        finally:
            # End descendants even when their original parent has already exited.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait()
            json.dump({'seconds': time.monotonic() - start, 'peak_rss_bytes': peak,
                       'monitor_interval_seconds': 0.25, 'stop_reason': reason,
                       'child_status': process.returncode, 'hard_cap': False}, log)
            log.write('\n')
    return 75 if reason else process.returncode


if __name__ == '__main__':
    raise SystemExit(main())

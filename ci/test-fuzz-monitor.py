#!/usr/bin/env python3
"""Check process cleanup and resource-stop status without launching a fuzzer."""
import json
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest


MONITOR = Path(__file__).with_name('fuzz-monitor.py')


class MonitorTests(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory(prefix='psecheck-monitor-', dir='/var/tmp')
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.log = self.root / 'result.json'

    def command(self, *options):
        return [sys.executable, str(MONITOR), '--log', str(self.log), *options]

    def test_preserves_command_failure(self):
        result = subprocess.run(self.command('--', sys.executable, '-c', 'raise SystemExit(7)'), timeout=5)
        self.assertEqual(result.returncode, 7)
        report = json.loads(self.log.read_text())
        self.assertEqual(report['child_status'], 7)
        self.assertIsNone(report['stop_reason'])

    def test_rss_stop_is_not_success(self):
        result = subprocess.run(self.command(
            '--limit-mib', '1', '--reserve-mib', '1', '--', sys.executable, '-c',
            'import time; data=bytearray(32*1024*1024); time.sleep(30)',
        ), timeout=5)
        self.assertEqual(result.returncode, 75)
        report = json.loads(self.log.read_text())
        self.assertEqual(report['stop_reason'], 'aggregate RSS threshold')
        self.assertFalse(report['hard_cap'])

    def test_cleans_up_descendant_after_parent_exits(self):
        child_file = self.root / 'child.pid'
        code = (
            'import subprocess,pathlib; '
            'child=subprocess.Popen(["sleep","30"]); '
            f'pathlib.Path({str(child_file)!r}).write_text(str(child.pid))'
        )
        result = subprocess.run(self.command('--', sys.executable, '-c', code), timeout=5)
        self.assertEqual(result.returncode, 0)
        child = int(child_file.read_text())
        stat = Path(f'/proc/{child}/stat')
        for _ in range(50):
            try:
                state = stat.read_text().rsplit(') ', 1)[1]
            except FileNotFoundError:
                break
            if state.startswith('Z '):
                break
            time.sleep(0.02)
        else:
            self.fail('monitor left its descendant running')

    def test_external_termination_writes_result(self):
        ready = self.root / 'ready'
        code = f'import pathlib,time; pathlib.Path({str(ready)!r}).touch(); time.sleep(30)'
        process = subprocess.Popen(self.command('--', sys.executable, '-c', code))
        try:
            for _ in range(100):
                if ready.exists():
                    break
                time.sleep(0.02)
            self.assertTrue(ready.exists())
            process.send_signal(signal.SIGTERM)
            self.assertEqual(process.wait(timeout=5), 143)
            report = json.loads(self.log.read_text())
            self.assertIsNotNone(report['child_status'])
            self.assertEqual(report['stop_reason'], 'signal 15')
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=5)


if __name__ == '__main__':
    unittest.main()

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from rust_source_cache import sync_sources


class SourceTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        self.workspace = self.root / 'workspace'
        self.workspace.mkdir()
        self.inputs = self.root / 'input'
        self.inputs.mkdir()
        self.state = self.root / 'lease' / 'sources.json'

    def tearDown(self):
        self.directory.cleanup()

    def file(self, name, text):
        path = self.inputs / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def test_unchanged_bytes_keep_exact_mtime_across_attempts(self):
        files = {'src/lib.rs': self.file('lib.rs', 'pub fn f() {}')}
        sync_sources(self.workspace, self.state, files)
        target = self.workspace / 'src/lib.rs'
        os.utime(target, ns=(1230000000, 1230000000))
        result = sync_sources(self.workspace, self.state, files)
        self.assertEqual(target.stat().st_mtime_ns, 1230000000)
        self.assertEqual(result, {'changed': 0, 'removed': 0, 'kept': 1})

    def test_changed_content_with_old_input_mtime_still_invalidates(self):
        old = {'src/lib.rs': self.file('lib.rs', 'old')}
        sync_sources(self.workspace, self.state, old)
        target = self.workspace / 'src/lib.rs'
        os.utime(target, ns=(1230000000, 1230000000))
        new = {'src/lib.rs': self.file('lib.rs', 'new')}
        os.utime(new['src/lib.rs'][0], ns=(1230000000, 1230000000))
        result = sync_sources(self.workspace, self.state, new)
        self.assertEqual(target.read_text(), 'new')
        self.assertGreater(target.stat().st_mtime_ns, 1230000000)
        self.assertEqual(result['changed'], 1)

    def test_remove_only_unchanged_previously_owned_source(self):
        files = {'src/old.rs': self.file('old.rs', 'old'), 'src/lib.rs': self.file('lib.rs', 'keep')}
        sync_sources(self.workspace, self.state, files)
        result = sync_sources(self.workspace, self.state, {'src/lib.rs': files['src/lib.rs']})
        self.assertFalse((self.workspace / 'src/old.rs').exists())
        self.assertEqual(result['removed'], 1)

    def test_unknown_or_modified_stale_files_are_preserved_and_rejected(self):
        files = {'src/lib.rs': self.file('lib.rs', 'old')}
        sync_sources(self.workspace, self.state, files)
        target = self.workspace / 'src/lib.rs'
        target.write_text('untracked edit')
        with self.assertRaisesRegex(ValueError, 'stale_source_modified'):
            sync_sources(self.workspace, self.state, {})
        self.assertEqual(target.read_text(), 'untracked edit')
        unknown = self.workspace / 'src/extra.rs'
        unknown.write_text('keep')
        with self.assertRaisesRegex(ValueError, 'untracked_source'):
            sync_sources(self.workspace, self.state, files)
        self.assertEqual(unknown.read_text(), 'keep')

    def test_bad_input_hash_and_path_escape_never_change_existing_files(self):
        files = {'src/lib.rs': self.file('lib.rs', 'old')}
        sync_sources(self.workspace, self.state, files)
        for changed in ({'src/lib.rs': (files['src/lib.rs'][0], 'a' * 64)},
                        {'../escape.rs': files['src/lib.rs']}, {'target/owned': files['src/lib.rs']}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                sync_sources(self.workspace, self.state, changed)
            self.assertEqual((self.workspace / 'src/lib.rs').read_text(), 'old')
        self.assertFalse((self.root / 'escape.rs').exists())

    def test_clock_regression_fails_before_overwriting_changed_code(self):
        sync_sources(self.workspace, self.state, {'src/lib.rs': self.file('lib.rs', 'old')})
        timestamp = self.workspace / 'target/debug/.fingerprint/package/invoked.timestamp'
        timestamp.parent.mkdir(parents=True)
        timestamp.write_text('')
        future = time.time_ns() + 60_000_000_000
        os.utime(timestamp, ns=(future, future))
        with self.assertRaisesRegex(ValueError, 'clock_regressed'):
            sync_sources(self.workspace, self.state, {'src/lib.rs': self.file('lib.rs', 'new')})
        self.assertEqual((self.workspace / 'src/lib.rs').read_text(), 'old')

    if os.name != 'nt':
        def test_symlink_cannot_escape_the_owned_workspace(self):
            outside = self.root / 'outside'
            outside.mkdir()
            (self.workspace / 'src').symlink_to(outside, target_is_directory=True)
            with self.assertRaises(ValueError):
                sync_sources(self.workspace, self.state, {'src/lib.rs': self.file('lib.rs', 'no')})
            self.assertFalse((outside / 'lib.rs').exists())


if __name__ == '__main__':
    unittest.main()

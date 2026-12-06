import hashlib
import io
import json
import pathlib
import tarfile
import tempfile
import unittest
from unittest import mock

import release_source_guard as guard

ROOT = pathlib.Path(__file__).resolve().parents[2]/'.runtime'

class ReleaseSourceGuardTests(unittest.TestCase):
    def setUp(self):
        ROOT.mkdir(exist_ok=True)
        self.tmp = tempfile.TemporaryDirectory(dir=ROOT, prefix='source-guard-test-')
        self.path = pathlib.Path(self.tmp.name)
        self.workspace = self.path/'workspace'
        self.workspace.mkdir()
        self.files = {'Cargo.toml': b'package', 'src/main.rs': b'fn main() {}', 'config/default.toml': b'config'}
        for name,data in self.files.items():
            p=self.workspace/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(data)
        self.archive=self.path/'source.tar.gz';self.manifest=self.path/'candidate.json'
        self.make_archive()

    def tearDown(self): self.tmp.cleanup()

    def make_archive(self, extra=None):
        with tarfile.open(self.archive,'w:gz') as tar:
            for name,data in list(self.files.items())+(extra or []):
                member=tarfile.TarInfo(name);member.size=len(data);tar.addfile(member,io.BytesIO(data))
        files={name:hashlib.sha256(data).hexdigest() for name,data in self.files.items()}
        revision=hashlib.sha256(json.dumps(files,sort_keys=True,separators=(',',':')).encode()).hexdigest()
        self.manifest.write_text(json.dumps({'files':files,'sourceRevision':revision,
                                 'archiveSha256':hashlib.sha256(self.archive.read_bytes()).hexdigest()}),encoding='utf8')
        return revision

    def test_exact_source_and_archive_match(self):
        revision=self.make_archive();result=guard.check(self.manifest,self.archive,self.workspace,revision)
        self.assertTrue(result['archiveVerified']);self.assertTrue(result['workspaceMatches'])
        self.assertEqual((result['changedCount'],result['missingCount'],result['extraCount']),(0,0,0))

    def test_modified_missing_and_extra_source_are_reported(self):
        (self.workspace/'src/main.rs').write_text('changed')
        (self.workspace/'config/default.toml').unlink()
        (self.workspace/'src/extra.rs').write_text('new')
        result=guard.check(self.manifest,self.archive,self.workspace,None)
        self.assertFalse(result['workspaceMatches'])
        self.assertEqual(result['changed'],['src/main.rs'])
        self.assertEqual(result['missing'],['config/default.toml'])
        self.assertEqual(result['extra'],['src/extra.rs'])

    def test_archive_and_revision_mismatch_are_rejected(self):
        with self.assertRaises(ValueError): guard.check(self.manifest,self.archive,self.workspace,'0'*64)
        self.archive.write_bytes(self.archive.read_bytes()+b'changed')
        with self.assertRaises(ValueError): guard.check(self.manifest,self.archive,self.workspace,None)

    def test_unknown_or_unsafe_archive_member_is_rejected(self):
        self.make_archive([('../outside',b'data')])
        with self.assertRaises(ValueError): guard.check(self.manifest,self.archive,self.workspace,None)
        self.make_archive([('src/main.rs',b'duplicate')])
        with self.assertRaises(ValueError): guard.check(self.manifest,self.archive,self.workspace,None)

    def test_workspace_symlink_cannot_escape_root(self):
        (self.workspace/'src/main.rs').unlink()
        try: (self.workspace/'src/main.rs').symlink_to(self.path/'outside.rs')
        except OSError: self.skipTest('symlink creation unavailable')
        (self.path/'outside.rs').write_bytes(self.files['src/main.rs'])
        result=guard.check(self.manifest,self.archive,self.workspace,None)
        self.assertFalse(result['workspaceMatches']);self.assertEqual(result['unsafe'],['src/main.rs'])

    def test_unreadable_source_directory_never_reports_success(self):
        def failing_walk(*args, **kwargs):
            kwargs['onerror'](PermissionError('fixture directory unavailable'))
            return iter(())
        with mock.patch.object(guard.os, 'walk', side_effect=failing_walk):
            with self.assertRaises(PermissionError):
                guard.check(self.manifest,self.archive,self.workspace,None)

if __name__ == '__main__': unittest.main()

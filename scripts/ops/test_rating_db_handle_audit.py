import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

PATH = Path(__file__).with_name('rating_db_handle_audit.py')
spec = importlib.util.spec_from_file_location('rating_db_handle_audit', PATH)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)

class DatabaseHandleAuditTests(unittest.TestCase):
    def test_reports_read_write_holder_without_claiming_exclusive(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); db = root / 'ledger.sqlite'; db.touch()
            fd = root / 'proc' / '123' / 'fd'; fd.mkdir(parents=True)
            info = root / 'proc' / '123' / 'fdinfo'; info.mkdir()
            (fd / '8').symlink_to(db); (info / '8').write_text('flags:\t0100002\n')
            result = audit.audit_handles(db, root / 'proc')
            self.assertEqual(result['handles'], [{'pid': 123, 'file': 'db', 'access': 'read_write'}])
            self.assertFalse(result['exclusive_proven'])
            self.assertEqual(result['status'], 'observed')

    def test_unreadable_process_and_deadline_are_never_clearance(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); db=root/'ledger.sqlite'; db.touch(); proc=root/'proc'; (proc/'7').mkdir(parents=True)
            with patch.object(audit, '_scan_process', side_effect=PermissionError('denied')):
                result=audit.audit_handles(db,proc)
            self.assertEqual(result['status'],'incomplete')
            self.assertGreater(result['incomplete_reasons']['process_unreadable'],0)
            self.assertFalse(result['exclusive_proven'])
            with patch.object(audit.time, 'monotonic', side_effect=[0, 3]):
                result=audit.audit_handles(db,proc,budget_seconds=1)
            self.assertEqual(result['status'],'incomplete')
            self.assertGreater(result['incomplete_reasons']['deadline'],0)
            self.assertFalse(result['exclusive_proven'])

    def test_rejects_missing_and_symlink_database(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); proc=root/'proc';proc.mkdir(); db=root/'data';db.touch();link=root/'link';link.symlink_to(db)
            for target in (root/'missing',link):
                result=audit.audit_handles(target,proc)
                self.assertEqual(result['status'],'incomplete')
                self.assertFalse(result['exclusive_proven'])

if __name__ == '__main__': unittest.main()

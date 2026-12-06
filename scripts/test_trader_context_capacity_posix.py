"""Linux cross-process lock/visibility regressions on disposable SQLite files."""
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest

from trader_context_capacity import CapacityBaseline


@unittest.skipUnless(sys.platform == 'linux', 'requires deployed Linux POSIX VFS')
class PosixCapacityTests(unittest.TestCase):
    def test_actual_restore_failure_exits_without_another_business_statement(self):
        source = '''
import atexit,sqlite3,sys,time
from pathlib import Path
from behavior_trader_context import terminate_connection_unusable
from trader_context_capacity import CapacityBaseline
root=Path(sys.argv[1]);path=root/'sample.sqlite'
class RestoreFailure(sqlite3.Connection):
 armed=False
 failed=False
 def execute(self,sql,*args):
  if self.failed:(root/'continued-sql').touch()
  if self.armed and sql=='PRAGMA query_only=OFF':
   self.failed=True
   raise sqlite3.OperationalError('synthetic restore failure')
  return super().execute(sql,*args)
 def close(self):
  (root/'graceful-close').touch()
  return super().close()
atexit.register(lambda:(root/'atexit').touch())
with CapacityBaseline(path,connection_failure_handler=terminate_connection_unusable) as proof,proof.connect(create=True,factory=RestoreFailure) as c:
 c.execute('PRAGMA journal_mode=WAL');c.execute('CREATE TABLE contract_trader_context_research_items(k)');c.commit()
 c.armed=True
 proof.refresh(time.monotonic()+5)
 raise AssertionError('restoration failure allowed continued work')
'''
        with tempfile.TemporaryDirectory() as folder:
            result=subprocess.run([sys.executable,'-c',source,folder],
                                  capture_output=True,text=True,timeout=5,cwd=Path(__file__).resolve().parent)
            self.assertEqual(result.returncode,75,result.stderr)
            self.assertEqual(json.loads(result.stdout)['researchFatal'],'sqlite_connection_restore_failed')
            for name in ('graceful-close','atexit','continued-sql'):
                self.assertFalse((Path(folder)/name).exists(),name)

    def test_actual_fatal_identity_loss_exits_before_cleanup_sql(self):
        # Inject only in disposable child DBs. The production fatal handler
        # must bypass rollback, close/checkpoint and Python atexit cleanup.
        source = '''
import atexit,os,sqlite3,sys,time
from pathlib import Path
from behavior_trader_context import terminate_identity_lost
from trader_context_capacity import CapacityBaseline
root=Path(sys.argv[1]);kind=sys.argv[2];stage=sys.argv[3];path=root/'sample.sqlite'
class Witness(sqlite3.Connection):
 def close(self):
  (root/'graceful-close').touch()
  return super().close()
atexit.register(lambda:(root/'atexit').touch())
with CapacityBaseline(path,identity_loss_handler=terminate_identity_lost) as proof,proof.connect(create=True,factory=Witness) as c:
 c.execute('PRAGMA journal_mode=WAL');c.execute('CREATE TABLE contract_trader_context_research_items(k)');c.commit()
 proof.refresh(time.monotonic()+5)
 if stage=='enter_writer':
  c.execute('BEGIN');read=proof.read_view(c)
 if kind in ('-wal','-shm'):
  original=Path(str(path)+kind);data=original.read_bytes()
  original.rename(root/('old'+kind));original.write_bytes(data)
 elif kind=='main':path.rename(root/'old-main.sqlite')
 elif kind=='fd-reuse':
  handle=proof._handles['-wal'];os.close(handle.descriptor)
  fd=os.open(root/'other-file',os.O_CREAT|os.O_RDWR,0o600)
  if fd!=handle.descriptor:os.dup2(fd,handle.descriptor)
 else:raise AssertionError('invalid injection')
 c.set_trace_callback(lambda sql:(root/'sql-after-injection').touch())
 if stage=='broken_stdout':
  class BrokenStdout:
   def write(self,value):raise OSError('synthetic log sink failure')
   def flush(self):pass
  sys.stdout=BrokenStdout()
 if stage=='enter_writer':proof.enter_writer(c,read)
 else:proof.needs_refresh
 raise AssertionError('identity loss allowed continued work')
'''
        cases=[(kind,'idle') for kind in ('main','-wal','-shm','fd-reuse')]
        cases.extend([('-wal','enter_writer'),('-wal','broken_stdout')])
        for kind,stage in cases:
            with self.subTest(kind=kind,stage=stage),tempfile.TemporaryDirectory() as folder:
                result=subprocess.run([sys.executable,'-c',source,folder,kind,stage],
                                      capture_output=True,text=True,timeout=5,cwd=Path(__file__).resolve().parent)
                self.assertEqual(result.returncode,74,result.stderr)
                if stage!='broken_stdout':
                    self.assertEqual(json.loads(result.stdout)['researchFatal'],'sqlite_connection_identity_lost')
                for name in ('graceful-close','atexit','sql-after-injection'):
                    self.assertFalse((Path(folder)/name).exists(),name)

    def seed(self, c):
        c.execute('PRAGMA journal_mode=WAL')
        c.execute('PRAGMA wal_autocheckpoint=0')
        c.execute('CREATE TABLE contract_trader_context_research_items(k INTEGER PRIMARY KEY,p BLOB)')
        c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(10000))')
        c.commit()

    def exclusive_main_lock_available(self, path):
        # SQLite's 510-byte SHARED region on the main database. A different
        # process is essential: fcntl locks are process-owned, not FD-owned.
        source = '''
import errno,fcntl,json,os,sys
fd=os.open(sys.argv[1],os.O_RDWR)
try:
 try:
  fcntl.lockf(fd,fcntl.LOCK_EX|fcntl.LOCK_NB,510,0x40000002,os.SEEK_SET)
 except OSError as error:
  if error.errno not in (errno.EAGAIN,errno.EACCES):raise
  available=False
 else:available=True
 print(json.dumps(available))
finally:os.close(fd)
'''
        result = subprocess.run([sys.executable, '-c', source, str(path)],
                                capture_output=True, text=True, timeout=5, check=True)
        return json.loads(result.stdout)

    def test_capacity_close_preserves_active_sqlite_main_lock(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.seed(c)
                proof.refresh(time.monotonic()+5)
                c.execute('BEGIN')
                c.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()
                self.assertFalse(self.exclusive_main_lock_available(path), 'control did not hold a SQLite lock')
                proof.close()
                self.assertFalse(self.exclusive_main_lock_available(path),
                                 'capacity cleanup released another SQLite connection main-file lock')
                c.rollback()

    def test_refresh_close_preserves_cross_process_commit_visibility(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.seed(c)
                proof.refresh(time.monotonic()+5)
                proof.close()
                # A real independent SQLite reader's close must not unlink a
                # WAL still owned by the original connection.
                source = '''
import sqlite3,sys
c=sqlite3.connect(sys.argv[1]);c.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone();c.close()
'''
                subprocess.run([sys.executable, '-c', source, str(path)], check=True,
                               capture_output=True, timeout=5)
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(2,zeroblob(10000))')
                c.commit()
                source = '''
import json,sqlite3,sys
c=sqlite3.connect(sys.argv[1]);print(json.dumps(c.execute('SELECT k FROM contract_trader_context_research_items ORDER BY k').fetchall()));c.close()
'''
                result = subprocess.run([sys.executable, '-c', source, str(path)], check=True,
                                        capture_output=True, text=True, timeout=5)
                self.assertEqual(json.loads(result.stdout), [[1], [2]],
                                 'reported commit is invisible to an independent SQLite process')


if __name__ == '__main__':
    unittest.main()

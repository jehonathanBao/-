"""Restart must not reacquire a writer merely to adopt an unchanged schema."""
import sqlite3
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import behavior_trader_context as w

class StartupTests(unittest.TestCase):
    def test_complete_database_is_adopted_readonly_without_namespace_scan(self):
        c=sqlite3.connect(':memory:');w.initialize(c,1000)
        before=c.total_changes;protocol=c.execute('SELECT * FROM contract_trader_context_research_protocol').fetchall()
        def guard(action,a,b,*_):
            if action in (sqlite3.SQLITE_INSERT,sqlite3.SQLITE_UPDATE,sqlite3.SQLITE_DELETE,sqlite3.SQLITE_CREATE_TABLE,sqlite3.SQLITE_CREATE_INDEX) or (action==sqlite3.SQLITE_READ and a=='dbstat'):return sqlite3.SQLITE_DENY
            return sqlite3.SQLITE_OK
        c.set_authorizer(guard)
        w.initialize_worker(c,2000)
        self.assertEqual(c.total_changes,before);self.assertFalse(c.in_transaction)
        self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_protocol').fetchall(),protocol)
        self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0)
        c.close()

    def test_missing_schema_keeps_original_initializer(self):
        c=sqlite3.connect(':memory:');w.initialize_worker(c,1234)
        self.assertEqual(w.protocol(c)['start_ms'],1234);c.close()

    def test_changed_existing_schema_is_not_silently_adopted(self):
        c=sqlite3.connect(':memory:');w.initialize(c,1000)
        c.execute('ALTER TABLE contract_trader_context_research_health ADD COLUMN extra INTEGER');c.commit()
        with self.assertRaisesRegex(ValueError,'research_schema_changed'):w.initialize_worker(c,2000)
        self.assertFalse(c.in_transaction);self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0);c.close()

    def test_corrupt_protocol_cannot_be_adopted_or_reset(self):
        c=sqlite3.connect(':memory:');w.initialize(c,1000)
        c.execute("UPDATE contract_trader_context_research_protocol SET sha256='bad'");c.commit()
        with self.assertRaisesRegex(ValueError,'research_protocol_missing_or_changed'):w.initialize_worker(c,2000)
        self.assertEqual(c.execute('SELECT sha256 FROM contract_trader_context_research_protocol').fetchone()[0],'bad');c.close()

    def test_startup_busy_is_classified_without_running_tick(self):
        capacity=SimpleNamespace(needs_refresh=False,close=lambda:None,check_connection=lambda c:None)
        error=sqlite3.OperationalError('database is locked');error.sqlite_errorcode=sqlite3.SQLITE_BUSY
        with patch.object(w,'initialize_worker',side_effect=error),patch.object(w,'tick') as tick,patch('builtins.print'):
            w.run_worker(object(),SimpleNamespace(once=True),capacity)
        tick.assert_not_called()

    def test_housekeeping_busy_is_classified_instead_of_escaping(self):
        capacity=SimpleNamespace(needs_refresh=False,close=lambda:None,check_connection=lambda c:None)
        with patch.object(w,'initialize_worker'),patch.object(w,'tick'),patch.object(w,'protocol',side_effect=sqlite3.OperationalError('database is locked')),patch('builtins.print') as output:
            w.run_worker(object(),SimpleNamespace(once=True),capacity)
        self.assertTrue(any('research_failure_class=' in str(x) for x in output.call_args_list))

    def test_real_writer_does_not_block_readonly_hot_start(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'db.sqlite';c=sqlite3.connect(path,timeout=.001);c.execute('PRAGMA journal_mode=WAL');w.initialize(c,1000)
            other=sqlite3.connect(path);other.execute('BEGIN IMMEDIATE')
            old=c.execute('SELECT * FROM contract_trader_context_research_health').fetchall()
            try:
                w.initialize_worker(c,2000)
                self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_health').fetchall(),old)
                self.assertEqual(w.protocol(c)['start_ms'],1000)
            finally:other.rollback();other.close();c.close()

    def test_cold_busy_retries_in_same_loop_then_initializes_once(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'db.sqlite';c=sqlite3.connect(path,timeout=.001);c.execute('PRAGMA journal_mode=WAL')
            other=sqlite3.connect(path);other.execute('CREATE TABLE unrelated(x)');other.commit();other.execute('BEGIN IMMEDIATE')
            args=SimpleNamespace(once=False);capacity=SimpleNamespace(needs_refresh=False,close=lambda:None,check_connection=lambda c:None)
            def release(seconds):self.assertEqual(seconds,1);other.rollback()
            def tick(*_args,**_kwargs):args.once=True
            try:
                with patch.object(w,'tick',side_effect=tick) as ticks,patch.object(w,'initialize_worker',wraps=w.initialize_worker) as initialize,patch.object(w.time,'sleep',side_effect=release) as sleep,patch('builtins.print'):
                    w.run_worker(c,args,capacity)
                self.assertEqual(initialize.call_count,2);self.assertEqual(ticks.call_count,1);self.assertEqual(sleep.call_count,1)
                self.assertFalse(c.in_transaction);self.assertTrue(w.protocol(c)['start_ms']>0)
            finally:other.close();c.close()

    def test_postcommit_housekeeping_failure_preserves_commit_and_initializes_once(self):
        c=sqlite3.connect(':memory:');w.initialize(c,1000);args=SimpleNamespace(once=False)
        capacity=SimpleNamespace(needs_refresh=False,close=lambda:None,check_connection=lambda c:None)
        def tick(_c,_now,*,observation,**_kwargs):
            c.execute('UPDATE contract_trader_context_research_health SET last_tick_ms=12345');c.commit();observation['committed']=True
        def sleep(seconds):self.assertEqual(seconds,5);args.once=True
        try:
            with patch.object(w,'initialize_worker') as initialize,patch.object(w,'tick',side_effect=tick),patch.object(w,'protocol',side_effect=sqlite3.OperationalError('busy')),patch.object(w.time,'sleep',side_effect=sleep),patch('builtins.print') as output:
                w.run_worker(c,args,capacity)
            self.assertEqual(initialize.call_count,1);self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0],12345)
            details=[json.loads(x.args[0])['researchFailureDetail'] for x in output.call_args_list if x.args and isinstance(x.args[0],str) and 'researchFailureDetail' in x.args[0]]
            self.assertEqual(len(details),2);self.assertTrue(all(x['committed'] and x['stage']=='housekeeping' for x in details))
        finally:c.close()

    def test_missing_metadata_and_nontransient_startup_fail_closed(self):
        c=sqlite3.connect(':memory:');w.initialize(c,1000)
        c.execute('DELETE FROM contract_trader_context_research_measurement_contract');c.commit()
        with self.assertRaises(ValueError):w.initialize_worker(c,2000)
        capacity=SimpleNamespace(needs_refresh=False)
        with patch.object(w,'initialize_worker',side_effect=ValueError('research_schema_changed')),patch.object(w,'tick') as tick,patch('builtins.print'):
            with self.assertRaises(ValueError):w.run_worker(c,SimpleNamespace(once=True),capacity)
        tick.assert_not_called();c.close()

    def test_hot_start_never_changes_connection_mode(self):
        class NoModeMutation(sqlite3.Connection):
            def execute(self,sql,*args):
                if sql.replace(' ','').startswith('PRAGMAquery_only='):
                    raise sqlite3.OperationalError('mode mutation forbidden')
                return super().execute(sql,*args)
        c=sqlite3.connect(':memory:',factory=NoModeMutation);w.initialize(c,1000)
        w.initialize_worker(c,2000)
        self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0);c.close()

    def test_failed_rollback_and_existing_readonly_connection_are_terminal(self):
        class BrokenRollback(sqlite3.Connection):
            def rollback(self):raise sqlite3.OperationalError('rollback unavailable')
        c=sqlite3.connect(':memory:',factory=BrokenRollback);w.initialize(c,1000)
        c.execute("UPDATE contract_trader_context_research_protocol SET sha256='bad'");c.commit()
        try:
            with self.assertRaises(w.CapacityConnectionUnusable):w.initialize_worker(c,2000)
        finally:c.close()
        c=sqlite3.connect(':memory:');w.initialize(c,1000);c.execute('PRAGMA query_only=ON')
        with self.assertRaises(w.CapacityConnectionUnusable):w.initialize_worker(c,2000)
        c.close()

if __name__=='__main__':unittest.main()

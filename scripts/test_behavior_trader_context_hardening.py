"""Isolated candidate tests. No network, production DB or real receipt writes."""
import sqlite3
from contextlib import closing
import tempfile
import io
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

import behavior_trader_context as research

NOW = 1_800_000_000_000


class InitializationAtomicity(unittest.TestCase):
    def test_failed_savepoint_creation_leaves_no_owned_transaction(self):
        class SavepointFailure(sqlite3.Connection):
            fail = False
            def execute(self, sql, *args):
                if self.fail and sql.startswith('SAVEPOINT research_'):
                    raise sqlite3.OperationalError('injected_savepoint_failure')
                return super().execute(sql, *args)
        for operation in ('initialize', 'admit'):
            with self.subTest(operation=operation), sqlite3.connect(':memory:', factory=SavepointFailure) as c:
                if operation == 'admit':
                    research.initialize(c, NOW)
                c.fail = True
                with self.assertRaisesRegex(sqlite3.OperationalError, 'injected_savepoint_failure'):
                    if operation == 'initialize':
                        research.initialize(c, NOW)
                    else:
                        research.admit(c, 'p', 'case', 'bullish', NOW, {})
                self.assertFalse(c.in_transaction)

    def test_real_sqlite_interrupt_is_not_masked_by_missing_savepoint(self):
        class InterruptMeasurement(sqlite3.Connection):
            def execute(self, sql, *args):
                if sql.startswith('INSERT OR IGNORE INTO contract_trader_context_research_measurement_contract'):
                    calls = iter((1,))
                    self.set_progress_handler(lambda: next(calls, 0), 1)
                return super().execute(sql, *args)
        with sqlite3.connect(':memory:', factory=InterruptMeasurement) as c:
            with self.assertRaises(sqlite3.OperationalError) as failure:
                research.initialize(c, NOW)
            c.set_progress_handler(None, 0)
            self.assertEqual(failure.exception.sqlite_errorcode, sqlite3.SQLITE_INTERRUPT)
            self.assertFalse(c.in_transaction)
            self.assertEqual(c.execute("SELECT name FROM sqlite_master WHERE name GLOB 'contract_trader_context_*'").fetchall(), [])

    def test_failed_owned_commit_preserves_original_error_and_rolls_back(self):
        class CommitFailure(sqlite3.Connection):
            def commit(self):
                raise sqlite3.OperationalError('injected_commit_failure')
        with sqlite3.connect(':memory:', factory=CommitFailure) as c:
            with self.assertRaisesRegex(sqlite3.OperationalError, 'injected_commit_failure'):
                research.initialize(c, NOW)
            self.assertFalse(c.in_transaction)
            self.assertEqual(c.execute("SELECT name FROM sqlite_master WHERE name GLOB 'contract_trader_context_*'").fetchall(), [])

    def test_metadata_failure_rolls_back_schema_and_existing_caller_work(self):
        with sqlite3.connect(':memory:') as c:
            c.execute('CREATE TABLE caller(value TEXT)')
            c.execute("INSERT INTO caller VALUES('preserved')")
            def authorize(action, table, *unused):
                if action == sqlite3.SQLITE_INSERT and table == 'contract_trader_context_research_measurement_contract':
                    return sqlite3.SQLITE_DENY
                return sqlite3.SQLITE_OK
            c.set_authorizer(authorize)
            with self.assertRaises(sqlite3.DatabaseError):
                research.initialize(c, NOW)
            c.set_authorizer(None)
            self.assertEqual(c.execute("SELECT name FROM sqlite_master WHERE name GLOB 'contract_trader_context_*'").fetchall(), [])
            self.assertEqual(c.execute('SELECT value FROM caller').fetchall(), [('preserved',)])
            self.assertTrue(c.in_transaction, 'Initialization must not commit caller work')

    def test_large_page_schema_cannot_overrun_physical_budget(self):
        with sqlite3.connect(':memory:') as c:
            c.execute('PRAGMA page_size=65536')
            with patch.object(research, 'HARD_BUDGET_BYTES', 512 * 1024, create=True):
                with self.assertRaisesRegex(ValueError, 'research_namespace_physical_budget_exceeded'):
                    research.initialize(c, NOW)
            self.assertEqual(c.execute("SELECT name FROM sqlite_master WHERE name GLOB 'contract_trader_context_*'").fetchall(), [])


class DueQueueBudget(unittest.TestCase):
    def test_large_equal_due_time_group_is_bounded_and_stably_ordered(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.executemany('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                [('p', f'old-{n:05}', 2000, NOW - 900000, 'pending', '{}') for n in reversed(range(5000))])
            c.executemany('INSERT INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)',
                [('p', f'short-{n:05}', 2000, 60, NOW - 60000, NOW, 'pending', '{}') for n in reversed(range(5000))])
            c.commit()
            calls = []
            c.set_progress_handler(lambda: calls.append(1) or 0, 100)
            jobs = research.due_paper_jobs(c, NOW + 10000)
            c.set_progress_handler(None, 0)
            self.assertEqual([row[1] for row in jobs], [f'old-{n:05}' for n in range(6)])
            self.assertLess(len(calls) * 100, 5000, 'Tie groups must not require full due-group sorting')

    def test_many_future_jobs_do_not_expand_due_selection_and_older_primary_wins(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.executemany('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                [('p', f'future-{n}', 2000, NOW + 10_000_000 + n, 'pending', '{}') for n in range(5000)]
                + [('p', f'old-{n}', 2000, NOW - 900000, 'pending', '{}') for n in range(3)])
            c.executemany('INSERT INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)',
                [('p', f'short-future-{n}', 2000, 60, NOW + 10_000_000 + n, NOW + 10_060_000 + n, 'pending', '{}') for n in range(5000)]
                + [('p', f'short-{n}', 2000, 60, NOW - 59000, NOW + 1000, 'pending', '{}') for n in range(6)])
            c.commit()
            calls = []
            c.set_progress_handler(lambda: calls.append(1) or 0, 100)
            jobs = research.due_paper_jobs(c, NOW + 10000)
            c.set_progress_handler(None, 0)
            self.assertEqual([(x[1], x[4]) for x in jobs],
                             [(f'old-{n}', 900) for n in range(3)] + [(f'short-{n}', 60) for n in range(3)])
            self.assertLess(len(calls) * 100, 5000, 'Future jobs must stay outside indexed due ranges')


class AdmissionAndPathBoundaries(unittest.TestCase):
    def test_five_and_fifteen_minute_coverage_thresholds_and_gap_boundary(self):
        for horizon in (300, 900):
            with self.subTest(horizon=horizon):
                slots = horizon * 1000 // 2500
                points = [(NOW + n * 2500, NOW + n * 2500, 100000 + n) for n in range(slots + 1)]
                missing = {n * 10 for n in range(1, slots // 20 + 1)}
                at_limit = [point for n, point in enumerate(points) if n not in missing]
                below = [point for n, point in enumerate(points) if n not in missing | {1}]
                self.assertEqual(research.path_outcome(NOW, 'bullish', at_limit, NOW + horizon * 1000, horizon)['status'], 'complete')
                self.assertEqual(research.path_outcome(NOW, 'bullish', below, NOW + horizon * 1000, horizon)['status'], 'unknown')
                gap10 = [point for n, point in enumerate(points) if n not in (10, 11, 12)]
                gap125 = [point for n, point in enumerate(points) if n not in (10, 11, 12, 13)]
                accepted = research.path_outcome(NOW, 'bullish', gap10, NOW + horizon * 1000, horizon)
                rejected = research.path_outcome(NOW, 'bullish', gap125, NOW + horizon * 1000, horizon)
                self.assertEqual((accepted['status'], accepted['max_gap_ms']), ('complete', 10000))
                self.assertEqual((rejected['status'], rejected['max_gap_ms']), ('unknown', 12500))

    def test_expired_family_is_retained_while_short_job_waits_behind_six_older_jobs(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('INSERT INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)', ('p', 'target', 'bullish', NOW, 'accepted', '{}'))
            c.execute('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)', ('p', 'target', 2000, NOW, 'complete', '{}'))
            c.execute('INSERT INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)', ('p', 'target', 2000, 60, NOW, NOW + 60000, 'pending', '{}'))
            for n in range(6):
                c.execute('INSERT INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)', ('p', f'older-{n}', 'bullish', NOW - 2_000_000, 'accepted', '{}'))
                c.execute('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)', ('p', f'older-{n}', 2000, NOW - 2_000_000, 'pending', '{}'))
            c.commit()
            research.tick(c, NOW + 100 * research.DAY)
            self.assertEqual(c.execute("SELECT status FROM contract_trader_context_research_paper_horizons WHERE candidate_key='target'").fetchone(), ('pending',))
            self.assertEqual(c.execute("SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE candidate_key='target'").fetchone()[0], 1)
            self.assertEqual(c.execute("SELECT COUNT(*) FROM contract_trader_context_research_paper WHERE candidate_key='target'").fetchone()[0], 1)

    def test_actual_interrupt_of_short_insert_preserves_interrupt_error(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TRIGGER interrupt_work BEFORE INSERT ON contract_trader_context_research_paper_horizons BEGIN SELECT (WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<100000) SELECT SUM(x) FROM n); END')
            calls = iter((1,))
            c.set_progress_handler(lambda: next(calls, 0), 1000)
            with self.assertRaises(sqlite3.OperationalError) as failure:
                research.admit(c, 'p', 'case', 'bullish', NOW, {})
            c.set_progress_handler(None, 0)
            self.assertEqual(failure.exception.sqlite_errorcode, sqlite3.SQLITE_INTERRUPT)
            self.assertFalse(c.in_transaction)
            for suffix in ('admissions', 'paper', 'paper_horizons'):
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_' + suffix).fetchone()[0], 0)

    def test_third_short_insert_failure_rolls_back_entire_admission_only(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE caller(value TEXT)')
            c.execute("INSERT INTO caller VALUES('kept')")
            c.execute("CREATE TRIGGER fail_third BEFORE INSERT ON contract_trader_context_research_paper_horizons WHEN NEW.delay_ms=2000 AND NEW.horizon_sec=60 BEGIN SELECT RAISE(ABORT,'injected_short_failure'); END")
            with self.assertRaisesRegex(sqlite3.IntegrityError, 'injected_short_failure'):
                research.admit(c, 'p', 'case', 'bullish', NOW, {})
            for suffix in ('admissions', 'paper', 'paper_horizons'):
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_' + suffix).fetchone()[0], 0)
            self.assertEqual(c.execute('SELECT value FROM caller').fetchall(), [('kept',)])
            self.assertTrue(c.in_transaction)

    def test_short_horizon_slot_coverage_and_received_cutoff(self):
        points = [(NOW + n * 2500, NOW + n * 2500, 100000 + n) for n in range(25)]
        accepted = research.path_outcome(NOW, 'bullish', [p for n, p in enumerate(points) if n != 8], NOW + 70000, 60)
        rejected = research.path_outcome(NOW, 'bullish', [p for n, p in enumerate(points) if n not in (8, 16)], NOW + 70000, 60)
        self.assertEqual((accepted['status'], accepted['coverage']), ('complete', 23 / 24))
        self.assertEqual((rejected['status'], rejected['coverage']), ('unknown', 22 / 24))
        late = [(t, NOW + 60001 if n in (8, 16) else received, price) for n, (t, received, price) in enumerate(points)]
        causal = research.path_outcome(NOW, 'bullish', late, NOW + 70000, 60)
        self.assertEqual((causal['status'], causal['coverage']), ('unknown', 22 / 24))

    def test_only_short_pending_prevents_early_idle_completion(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('INSERT INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)',
                      ('p', 'case', 2000, 60, NOW, NOW + 60000, 'pending', '{}'))
            self.assertTrue(research.has_pending_paper(c))




class PublicUnattributedStrata(unittest.TestCase):
    def test_sampled_pressure_preserves_unattributed_label(self):
        for label in ('persistent_buy_pressure_unattributed', 'persistent_sell_pressure_unattributed'):
            self.assertEqual(research.public_strata_facts(dict(behavior_type=label, source_coverage=['binance:perp'])),
                             dict(behavior_type=label, source_coverage=['binance:perp']))
        self.assertEqual(research.public_strata_facts(dict(behavior_type='whale_account_123', source_coverage=['private:wallet'])),
                         dict(behavior_type='unknown', source_coverage=None))


class SourceMetadataProductionTick(unittest.TestCase):
    def test_compact_source_metadata_reaches_frozen_policy_admission(self):
        import json
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE contract_trader_context_research_sources(source_event_id TEXT,evidence_key TEXT,source_at_ms INTEGER,observed_at_ms INTEGER,payload_json TEXT)')
            facts=dict(direction='bullish', quality=True, source_admitted=True, source_qualified=True,
                       persistent=True, structure=True, book=True, spot=True, reason_codes=[],
                       behavior_type='persistent_buy_pressure_unattributed', source_coverage=['binance:perp'])
            c.execute('INSERT INTO contract_trader_context_research_sources VALUES(?,?,?,?,?)',
                      ('public-source','causal-key',NOW+1,NOW+2,json.dumps(facts)))
            c.commit()
            research.tick(c,NOW+1000)
            raw=c.execute("SELECT facts_json FROM contract_trader_context_research_admissions WHERE policy='current_source_admission_v1'").fetchone()[0]
            saved=json.loads(raw)
            self.assertEqual(saved['behavior_type'],facts['behavior_type'])
            self.assertEqual(saved['source_coverage'],facts['source_coverage'])
            facts.update(behavior_type='persistent_sell_pressure_unattributed',source_coverage=['okx:perp'])
            c.execute('UPDATE contract_trader_context_research_sources SET payload_json=?',(json.dumps(facts),))
            c.commit()
            research.tick(c,NOW+2000)
            self.assertEqual(c.execute("SELECT facts_json FROM contract_trader_context_research_admissions WHERE policy='current_source_admission_v1'").fetchone()[0],raw)


class ContextMetadataProductionTick(unittest.TestCase):
    def test_context_strata_uses_only_cutoff_known_aligned_sources(self):
        import json
        with sqlite3.connect(':memory:') as c:
            research.initialize(c,NOW)
            c.execute('CREATE TABLE contract_trader_context_current(case_id TEXT,observed_at_ms INTEGER,evidence_cutoff_ms INTEGER,payload_json TEXT)')
            source=dict(venue='binance',market='perp',status='available',sourceAtMs=NOW+10,
                        knownAtMs=NOW+20,windowStartAtMs=NOW-59990,windowEndAtMs=NOW+10,
                        activityCoverage=1.0,netNotionalUsd=100.0)
            x=dict(eventAtMs=NOW+1,expiresAtMs=NOW+15000,behavior='downside_absorption',
                   behaviorStage='confirmed',currentPriceValidation='accepted',direction='bullish',
                   confluence=dict(sources=[source,dict(source,venue='okx',knownAtMs=NOW+2000),
                       dict(source,venue='bybit',status='unavailable'),dict(source,market='spot',activityCoverage=0.5)]),
                   opportunity=dict(state='context_available'))
            c.execute('INSERT INTO contract_trader_context_current VALUES(?,?,?,?)',('case',NOW+30,NOW+25,json.dumps(x)))
            c.commit();research.tick(c,NOW+1000)
            facts=json.loads(c.execute("SELECT facts_json FROM contract_trader_context_research_admissions WHERE policy='context_shadow_v1'").fetchone()[0])
            self.assertEqual(facts['behavior_type'],'downside_absorption')
            self.assertEqual(facts['source_coverage'],['binance:perp'])


class ContextMetadataMissing(unittest.TestCase):
    def test_missing_or_malformed_context_facts_stay_unknown(self):
        for x in ({}, {'behavior':'private_actor','confluence':{'sources':'bad'}},
                  {'behavior':'private_actor','confluence':{'sources':[None, {}]}}):
            self.assertEqual(research.context_strata_facts(x,NOW),dict(behavior_type='unknown',source_coverage=None))


class ContextSourceBoundary(unittest.TestCase):
    def test_coverage_clock_and_numeric_boundaries(self):
        row=dict(venue='binance',market='perp',status='available',windowStartAtMs=NOW-60000,
                 windowEndAtMs=NOW,sourceAtMs=NOW,knownAtMs=NOW,activityCoverage=.95,netNotionalUsd=0.0)
        def facts(rows):
            return research.context_strata_facts(dict(behavior='downside_absorption',confluence=dict(sources=rows)),NOW)
        self.assertEqual(facts([row])['source_coverage'],['binance:perp'])
        for delta in (dict(activityCoverage=.949999),dict(activityCoverage=float('nan')),
                      dict(knownAtMs=True),dict(netNotionalUsd=float('inf')),dict(sourceAtMs=NOW+1)):
            self.assertIsNone(facts([dict(row,**delta)])['source_coverage'])
        self.assertIsNone(facts([row,dict(row,venue='unknown-private')])['source_coverage'])


class ActualReceiptStrata(unittest.TestCase):
    def test_frozen_context_requires_matching_identity_and_send_clock(self):
        context=dict(caseId='case',executionProcessId='case',sourceEventId='source',gradeProcessId='process',
                     eventAtMs=NOW-1000,sourceKnownAtMs=NOW-500,expiresAtMs=NOW+10000,
                     behavior='downside_absorption',confluence=dict(sources=[]))
        anchor=dict(caseId='case',executionProcessId='case',sourceEventId='source',gradeProcessId='process',
                    sourceEventAtMs=NOW-1000,caseIdentityVersion='cwm_execution_process_v2',
                    associationStatus='context_attached_at_send',contextAsOfMs=NOW-100,
                    sendStartedAtMs=NOW,deliveryAckAtMs=NOW+100,contextAtDelivery=context)
        self.assertEqual(research.receipt_strata_facts(anchor)['behavior_type'],'downside_absorption')
        for change in (dict(sourceEventId='other'),dict(contextAsOfMs=NOW+1),
                       dict(sendStartedAtMs=NOW+101),dict(associationStatus='context_unavailable'),
                       dict(contextAtDelivery=dict(context,gradeProcessId='other'))):
            self.assertEqual(research.receipt_strata_facts(dict(anchor,**change)),
                             dict(behavior_type='unknown',source_coverage=None))

    def test_actual_strata_keep_first_message_per_case_and_three_horizons(self):
        import json
        with sqlite3.connect(':memory:') as c:
            research.initialize(c,NOW)
            c.executescript('CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT); CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);')
            for index in range(2):
                message=str(123456789012345678+index)
                anchor=dict(platform='discord',messageId=message,caseId='same',gradeProcessId='same-process',
                            deliveryAckAtMs=NOW+index,contextAtDelivery=None)
                c.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',('discord',message,'same',NOW+index,json.dumps(anchor)))
            report=research.report(c,NOW+1000000)
            strata=report['actual_receipts']['strata']
            self.assertEqual(len(strata),3)
            self.assertEqual({x['horizon_sec'] for x in strata},{60,300,900})
            for row in strata:
                self.assertEqual(row['n'],1)
                self.assertEqual(row['behavior_type'],'unknown')
                self.assertEqual(row['unknown'],1)
                self.assertIsNone(row['primary_rate'])


class BaselineMetadata(unittest.TestCase):
    def test_invalid_flow_source_identity_keeps_coverage_unknown(self):
        flow=dict(source='binance_perp_execution',venue='binance',market='perp',
                  start_ms=NOW-60000,end_ms=NOW,known_at_ms=NOW,coverage=.95)
        for change in (dict(venue='binance+binance'),dict(source='okx_perp_execution'),
                       dict(known_at_ms=NOW+1),dict(coverage=.94999)):
            facts=research.baseline_strata_facts(dict(flow,**change),'binance_perp_execution',NOW,NOW)
            self.assertEqual(facts,dict(behavior_type='baseline',source_coverage=None))

    def test_closed_real_flow_metadata_is_frozen_at_admission(self):
        import json
        with sqlite3.connect(':memory:') as c:
            research.initialize(c,NOW)
            end=NOW+60000
            c.execute('CREATE TABLE contract_trader_context_pressure_windows(source TEXT,window_ms INTEGER,end_ms INTEGER,known_at_ms INTEGER,payload_json TEXT)')
            flow=dict(source='binance+okx_perp_execution',venue='binance+okx',market='perp',
                      start_ms=NOW,end_ms=end,known_at_ms=end,coverage=.95,buy_btc=600,sell_btc=0)
            b=dict(flow=flow,start=dict(price=100000),end=dict(price=100100))
            c.execute('INSERT INTO contract_trader_context_pressure_windows VALUES(?,?,?,?,?)',
                      (flow['source'],60000,end,end,json.dumps(b)))
            c.commit();research.tick(c,end+1000)
            saved=json.loads(c.execute("SELECT facts_json FROM contract_trader_context_research_admissions WHERE policy='volume_closed60_v1'").fetchone()[0])
            self.assertEqual(saved['behavior_type'],'baseline')
            self.assertEqual(saved['source_coverage'],['binance:perp','okx:perp'])


class CapacityReadLockBoundary(unittest.TestCase):
    def test_foreign_key_schema_cannot_change_prepared_input(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE contract_trader_context_research_child(parent INTEGER REFERENCES contract_trader_context_research_health(id) ON DELETE CASCADE)')
            c.commit()
            with self.assertRaisesRegex(sqlite3.DatabaseError, 'research_foreign_key_side_effect_unsupported'):
                research.tick(c, NOW+1000)
            self.assertFalse(c.in_transaction)

    def test_expiry_during_paper_insert_rolls_back_entire_tick(self):
        import json
        clock = [0.0]
        class DelayPaperInsert(sqlite3.Connection):
            armed = False
            def execute(self, sql, *args):
                result = super().execute(sql, *args)
                if self.armed and sql.startswith('INSERT OR IGNORE INTO contract_trader_context_research_paper '):
                    self.armed = False
                    clock[0] += .020
                return result
        with sqlite3.connect(':memory:', factory=DelayPaperInsert) as c:
            research.initialize(c, NOW-20000)
            c.execute('CREATE TABLE contract_trader_context_research_sources(source_event_id TEXT,evidence_key TEXT,source_at_ms INTEGER,observed_at_ms INTEGER,payload_json TEXT)')
            facts=dict(direction='bullish', quality=True, source_qualified=True,
                       persistent=True, structure=True, book=True, spot=True, reason_codes=[])
            c.execute('INSERT INTO contract_trader_context_research_sources VALUES(?,?,?,?,?)',
                      ('source','key',NOW-9990,NOW-9990,json.dumps(facts)))
            c.commit();c.armed=True
            with patch.object(research.time, 'monotonic', side_effect=lambda:clock[0]):
                with self.assertRaisesRegex(ValueError, 'research_prepared_input_expired'):
                    research.tick(c, NOW)
            self.assertFalse(c.in_transaction)
            self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0], 0)
            self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_paper').fetchone()[0], 0)
            self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0], NOW-20000)

    def test_research_trigger_cannot_change_prepared_input(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute("CREATE TRIGGER rewrite_inputs AFTER UPDATE ON contract_trader_context_research_health BEGIN UPDATE contract_trader_context_research_admissions SET direction='bearish'; END")
            c.commit()
            with self.assertRaises(sqlite3.DatabaseError):
                research.tick(c, NOW+1000)
            self.assertFalse(c.in_transaction)

    def test_candidate_preparation_and_commit_freshness(self):
        import json
        for slow in (False, True):
            with self.subTest(slow=slow):
                clock = [0.0]
                class Witness(sqlite3.Connection):
                    wrote = False
                    def execute(self, sql, *args):
                        if sql.startswith(('UPDATE ', 'INSERT ', 'DELETE ')):
                            self.wrote = True
                        return super().execute(sql, *args)
                with sqlite3.connect(':memory:', factory=Witness) as c:
                    research.initialize(c, NOW-20000)
                    c.execute('CREATE TABLE contract_trader_context_research_sources(source_event_id TEXT,evidence_key TEXT,source_at_ms INTEGER,observed_at_ms INTEGER,payload_json TEXT)')
                    facts=dict(direction='bullish', quality=True, source_qualified=True,
                               persistent=True, structure=True, book=True, spot=True, reason_codes=[])
                    c.execute('INSERT INTO contract_trader_context_research_sources VALUES(?,?,?,?,?)',
                              ('source','key',NOW-9500,NOW-9500,json.dumps(facts)))
                    c.commit();c.wrote=False
                    original = research.component_policies
                    def prepare(f):
                        self.assertFalse(c.wrote, 'Candidate computation must precede first write')
                        if slow: clock[0] += .8
                        return original(f)
                    with patch.object(research.time, 'monotonic', side_effect=lambda:clock[0]), patch.object(research, 'component_policies', side_effect=prepare):
                        research.tick(c,NOW)
                    count=c.execute("SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE policy='current_source_admission_v1'").fetchone()[0]
                    self.assertEqual(count, 0 if slow else 1)
                    self.assertEqual(c.execute("SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE policy='source_universe_v1'").fetchone()[0], 1)

    def test_due_path_evaluation_precedes_first_write(self):
        class WriteWitness(sqlite3.Connection):
            wrote = False
            def execute(self, sql, *args):
                if sql.startswith(('UPDATE ', 'INSERT ', 'DELETE ')):
                    self.wrote = True
                return super().execute(sql, *args)
        with sqlite3.connect(':memory:', factory=WriteWitness) as c:
            research.initialize(c, NOW)
            c.execute('INSERT INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
                      ('p', 'case', 'bullish', NOW-1000000, 'accepted', '{}'))
            c.execute('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                      ('p', 'case', 2000, NOW-1000000, 'pending', '{}'))
            c.commit();c.wrote = False
            original = research.path_outcome
            calls = []
            def evaluate(*args):
                self.assertFalse(c.wrote, 'CPU path evaluation must precede writer acquisition')
                calls.append(args[0])
                return original(*args)
            with patch.object(research, 'path_outcome', side_effect=evaluate):
                research.tick(c, NOW+5000)
            self.assertIn(NOW-1000000, calls)
            self.assertNotEqual(c.execute('SELECT status FROM contract_trader_context_research_paper').fetchone()[0], 'pending')

    def test_trigger_cannot_escape_research_partition_and_hide_capacity_growth(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE contract_trader_context_large_source(payload BLOB)')
            c.execute('CREATE TRIGGER capacity_escape AFTER UPDATE ON contract_trader_context_research_health BEGIN INSERT INTO contract_trader_context_large_source VALUES(zeroblob(32768)); END')
            c.commit()
            with self.assertRaises(sqlite3.DatabaseError):
                research.tick(c, NOW + 5000)
            self.assertFalse(c.in_transaction)
            self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_large_source').fetchone()[0], 0)
            self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0], NOW)

    def test_partition_matches_full_namespace_including_indexes_after_growth(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE contract_trader_context_large_source(payload BLOB UNIQUE)')
            c.execute('CREATE TABLE unrelated(payload BLOB)')
            c.execute('INSERT INTO contract_trader_context_large_source VALUES(zeroblob(90000))')
            c.execute('INSERT INTO unrelated VALUES(zeroblob(200000))')
            c.commit()
            fixed = research.namespace_capacity_bytes(c, research_only=False)
            for n in range(2):
                c.execute('INSERT INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
                          ('p', str(n), 'unknown', NOW, 'observed', 'x' * 120000))
                partition = fixed + research.namespace_capacity_bytes(c, research_only=True)
                exact = c.execute("SELECT SUM(pgsize) FROM dbstat WHERE name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]
                self.assertEqual(partition, exact)

    def test_concurrent_source_commit_aborts_snapshot_upgrade_without_health_commit(self):
        with tempfile.TemporaryDirectory() as folder:
            db = str(Path(folder) / 'worker.sqlite')
            class ConcurrentSource(sqlite3.Connection):
                armed = False
                def execute(self, sql, *args):
                    result = super().execute(sql, *args)
                    if self.armed and 'FROM dbstat' in sql:
                        self.armed = False
                        # A real second WAL writer invalidates our read snapshot.
                        other.execute('INSERT INTO contract_trader_context_source VALUES(1)')
                        other.commit()
                    return result
            with closing(sqlite3.connect(db, factory=ConcurrentSource)) as c, closing(sqlite3.connect(db)) as other:
                c.execute('PRAGMA journal_mode=WAL')
                research.initialize(c, NOW)
                c.execute('CREATE TABLE contract_trader_context_source(value INTEGER)')
                c.commit()
                c.armed = True
                with self.assertRaises(sqlite3.OperationalError) as error:
                    research.tick(c, NOW + 5000)
                self.assertEqual(error.exception.sqlite_errorcode, sqlite3.SQLITE_BUSY_SNAPSHOT)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0], NOW)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_source').fetchone()[0], 1)

    def test_slow_unchanged_namespace_scan_does_not_consume_writer_budget(self):
        clock = [0.0]
        class SlowCapacity(sqlite3.Connection):
            armed = False
            first_scan = True
            reads = []
            def execute(self, sql, *args):
                result = super().execute(sql, *args)
                if self.armed and 'FROM dbstat' in sql:
                    self.reads.append(sql)
                    if self.first_scan:
                        self.first_scan = False
                        clock[0] += .130
                return result
        with sqlite3.connect(':memory:', factory=SlowCapacity) as c:
            research.initialize(c, NOW)
            c.execute('CREATE TABLE contract_trader_context_large_source(payload BLOB)')
            c.execute('INSERT INTO contract_trader_context_large_source VALUES(zeroblob(100000))')
            c.commit()
            original_protocol = research.protocol(c)
            c.armed = True
            with patch.object(research.time, 'monotonic', side_effect=lambda: clock[0]):
                research.tick(c, NOW + 5000)
            self.assertFalse(c.in_transaction)
            self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0], NOW + 5000)
            self.assertEqual(research.protocol(c), original_protocol)
            self.assertGreaterEqual(len(c.reads), 3)
            self.assertIn('NOT GLOB', c.reads[0])
            self.assertTrue(all('research_' in q for q in c.reads[1:]))


class WorkerRetryScheduling(unittest.TestCase):
    def test_actual_worker_loop_only_shortens_transient_busy_delay(self):
        busy = sqlite3.OperationalError('private diagnostic must not be printed')
        busy.sqlite_errorcode = sqlite3.SQLITE_BUSY_SNAPSHOT
        interrupted = sqlite3.OperationalError('private diagnostic must not be printed')
        interrupted.sqlite_errorcode = sqlite3.SQLITE_INTERRUPT
        for error, delay in ((busy, 1), (interrupted, 5), (TimeoutError('secret'), 5), (ValueError('secret'), 5), (None, 5)):
            with self.subTest(error=type(error).__name__):
                with tempfile.TemporaryDirectory() as folder:
                    path=Path(folder)/'worker.sqlite';path.touch()
                    connection=sqlite3.connect(':memory:')
                    clock=[NOW/1000];sleep_calls=[];output=io.StringIO()
                    def sleep(seconds):
                        sleep_calls.append(seconds);clock[0]+=seconds
                        if len(sleep_calls)==2:raise StopIteration('stop bounded fixture')
                    with patch.object(sys, 'argv', ['worker','worker','--db',str(path)]), patch.object(research.sqlite3, 'connect', return_value=connection), patch.object(research.time, 'time', side_effect=lambda:clock[0]), patch.object(research.time, 'sleep', side_effect=sleep), patch.object(research, 'tick', side_effect=[error,None]) as tick, patch.object(research,'CapacityBaseline') as baseline, patch('sys.stdout',output):
                        baseline.return_value.connect.return_value.__enter__.return_value=connection
                        baseline.return_value.__enter__.return_value=baseline.return_value
                        with self.assertRaises(StopIteration):research.main()
                    self.assertEqual(sleep_calls,[delay,5])
                    self.assertIs(tick.call_args_list[0].kwargs.get('capacity'),baseline.return_value.__enter__.return_value)
                    self.assertEqual(tick.call_args_list[1].args[1]-tick.call_args_list[0].args[1], delay*1000)
                    self.assertNotIn('secret',output.getvalue())
                    self.assertNotIn('private diagnostic',output.getvalue())
                    if error is not None:
                        self.assertIn('researchFailureDetail',output.getvalue())
                        self.assertIn('sqliteExtendedCode',output.getvalue())


if __name__ == '__main__':
    unittest.main()

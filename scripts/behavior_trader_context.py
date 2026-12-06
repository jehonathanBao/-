"""Forward trader-context research. Own namespace only; no network or trading.

Paper observations never enter actual receipt tables. The fixed protocol cannot
promote a detector, rating or notification. Existing comparison rules stay intact.
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from contextlib import closing
from dataclasses import dataclass
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import random
import re
import sqlite3
import time
from trader_context_capacity import CapacityBaseline, CapacityUnavailable, CapacityPreparationChanged, CapacityIdentityLost, CapacityConnectionUnusable
from trader_context_admission_state import AdmissionState as _AdmissionState

DAY = 86400000
HORIZON = 900000
PREFIX = 'contract_trader_context_'
HARD_BUDGET_BYTES = 250 * 1024 * 1024


def initialize(c, now):
    owned = not c.in_transaction
    active = False
    try:
        if owned:
            c.execute('BEGIN IMMEDIATE')
        c.execute('SAVEPOINT research_schema')
        active = True
        _initialize_schema(c, now)
        physical = c.execute("SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]
        if physical > HARD_BUDGET_BYTES:
            raise ValueError('research_namespace_physical_budget_exceeded')
        c.execute('RELEASE research_schema')
        active = False
        if owned:
            c.commit()
    except BaseException:
        _rollback_scope(c, 'research_schema', owned, active)
        raise


def _rollback_scope(c, name, owned, active):
    # SQLITE_INTERRUPT can already have rolled back the complete transaction.
    # Cleanup errors must never replace the original operation/cancellation.
    if active and c.in_transaction:
        try:
            c.execute('ROLLBACK TO ' + name)
            c.execute('RELEASE ' + name)
        except sqlite3.Error:
            pass
    if owned and c.in_transaction:
        try:
            c.rollback()
        except sqlite3.Error:
            pass


def _research_schema_sql():
    return '''
CREATE TABLE IF NOT EXISTS contract_trader_context_research_protocol(id INTEGER PRIMARY KEY CHECK(id=1),payload_json TEXT NOT NULL,sha256 TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_trader_context_research_admissions(policy TEXT NOT NULL,candidate_key TEXT NOT NULL,direction TEXT NOT NULL,admitted_at_ms INTEGER NOT NULL,status TEXT NOT NULL,facts_json TEXT NOT NULL,PRIMARY KEY(policy,candidate_key));
CREATE INDEX IF NOT EXISTS idx_trader_context_research_budget ON contract_trader_context_research_admissions(policy,status,admitted_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_research_paper(policy TEXT NOT NULL,candidate_key TEXT NOT NULL,delay_ms INTEGER NOT NULL,clock_ms INTEGER NOT NULL,status TEXT NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(policy,candidate_key,delay_ms));
CREATE INDEX IF NOT EXISTS idx_trader_context_research_paper_due ON contract_trader_context_research_paper(status,clock_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_research_paper_ordered_due ON contract_trader_context_research_paper(status,clock_ms,policy,candidate_key,delay_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_research_paper_horizons(policy TEXT NOT NULL,candidate_key TEXT NOT NULL,delay_ms INTEGER NOT NULL,horizon_sec INTEGER NOT NULL CHECK(horizon_sec IN (60,300)),clock_ms INTEGER NOT NULL,horizon_end_ms INTEGER NOT NULL,status TEXT NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(policy,candidate_key,delay_ms,horizon_sec));
CREATE INDEX IF NOT EXISTS idx_trader_context_research_short_due ON contract_trader_context_research_paper_horizons(status,horizon_end_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_research_short_ordered_due ON contract_trader_context_research_paper_horizons(status,horizon_end_ms,policy,candidate_key,delay_ms,horizon_sec);
CREATE TABLE IF NOT EXISTS contract_trader_context_research_measurement_contract(id INTEGER PRIMARY KEY CHECK(id=1),payload_json TEXT NOT NULL,sha256 TEXT NOT NULL);

CREATE TABLE IF NOT EXISTS contract_trader_context_research_misses(window_start_ms INTEGER PRIMARY KEY,status TEXT NOT NULL,payload_json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_trader_context_research_health(id INTEGER PRIMARY KEY CHECK(id=1),last_tick_ms INTEGER NOT NULL,gaps INTEGER NOT NULL,overflow INTEGER NOT NULL,last_work_ms INTEGER NOT NULL);
'''


def _initialize_schema(c, now):
    physical = c.execute("SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]
    if physical > HARD_BUDGET_BYTES-128*1024:
        raise ValueError('research_schema_reserve_unavailable')
    # These statements are fixed local DDL, never input or downloaded SQL.
    # executescript would implicitly commit an existing caller transaction.
    for statement in _research_schema_sql().split(';'):
        if statement.strip():
            c.execute(statement)
    frozen = dict(version='trader_context_forward_protocol_v1', start_ms=now,
        end_ms=now + 28 * DAY, split_ms=now + 14 * DAY, purge_ms=HORIZON,
        day_basis='UTC', independent_limit=6, directional_cluster_ms=HORIZON,
        delays_ms=[500, 2000, 5000], reference_max_age_ms=5000,
        coverage_min=.95, max_gap_ms=10000, horizon_ms=HORIZON,
        move_usd=500, selection='online_first_come_no_outcome_selection',
        primary='observed_favorable_500_before_adverse_500_15m',
        equal_count_subset='completed UTC days only; take chronological first min(nA,nB)<=6 per day, independent of labels; observational lower-bound differences, unknown retained',
        controls={'volume_closed60_v1': 'closed UTC60s total >=500 BTC; net flow direction',
            'volume_momentum_closed60_500btc_5bps_v1': 'same closed window >=500BTC and abs move>=5bps aligned with net',
            'legacy_volume_momentum_baseline': 'original rolling60s abs net fraction>=.15 and aligned abs move>=2bps, no500BTC gate',
            'legacy_large_volume_baseline': 'original rolling60s >=500BTC',
            'no_signal_closed60_v1': 'no already known source-qualified behavior in preceding15m'},
        component_probe='quality plus persistence, accepted structure, matched passive book, aligned spot; drop one gate independently. Diagnostic universe differs from production; dependencies not causally identifiable',
        forecast_status='unvalidated', promotion_allowed=False,
        normalized_prior_volatility='prior15m observed price standard deviation; missing is null',
        strata='direction, actual window basis, prior15m USD standard deviation <=100 / <=250 / >250 / unknown; market regime unavailable in compact journal',
        actual_delivery='verified stored platform receipt only; V1 grade process is case key when available',
        coverage='worker gaps and original capture overflow remain explicit; no full-market completeness claim')
    payload = json.dumps(frozen, sort_keys=True, separators=(',', ':'))
    c.execute('INSERT OR IGNORE INTO contract_trader_context_research_protocol VALUES(1,?,?)',
        (payload, hashlib.sha256(payload.encode()).hexdigest()))
    c.execute('INSERT OR IGNORE INTO contract_trader_context_research_health VALUES(1,?,0,0,0)', (now,))
    measurement = dict(version='paper_short_horizons_v1', introduced_at_ms=now,
        horizons_sec=[60, 300], delays_ms=[500, 2000, 5000],
        selection='same_original_admissions_no_historical_backfill',
        coverage_min=.95, max_gap_ms=10000, reference_max_age_ms=5000)
    encoded_measurement = json.dumps(measurement, sort_keys=True, separators=(',', ':'))
    c.execute('INSERT OR IGNORE INTO contract_trader_context_research_measurement_contract VALUES(1,?,?)',
              (encoded_measurement, hashlib.sha256(encoded_measurement.encode()).hexdigest()))


def protocol(c):
    row = c.execute('SELECT payload_json,sha256 FROM contract_trader_context_research_protocol WHERE id=1').fetchone()
    if not row or hashlib.sha256(row[0].encode()).hexdigest() != row[1]:
        raise ValueError('research_protocol_missing_or_changed')
    return json.loads(row[0])


def initialize_worker(c, now):
    """Adopt the complete existing schema without acquiring a writer.

    This grants no capacity and writes no health. The existing capacity proofs
    still precede every worker write. Only missing schema uses cold initialization.
    """
    if c.in_transaction:
        raise ValueError('research_startup_transaction_active')
    prior=c.execute('PRAGMA query_only').fetchone()[0]
    if prior!=0:
        raise CapacityConnectionUnusable('research_startup_connection_readonly')
    expected={}
    normalize=lambda sql:' '.join(sql.strip().split())
    for statement in _research_schema_sql().split(';'):
        if not statement.strip():continue
        name=re.search(r'CREATE (?:TABLE|INDEX) IF NOT EXISTS ([a-z0-9_]+)',statement).group(1)
        expected[name]=normalize(statement.replace(' IF NOT EXISTS ', ' '))
    complete=False
    try:
        # These fixed statements are all reads. Avoid changing connection mode:
        # a failed mode restoration must not poison every later writer attempt.
        c.execute('BEGIN')
        names=tuple(expected)
        actual=dict(c.execute('SELECT name,sql FROM sqlite_schema WHERE name IN ('+','.join('?' for _ in names)+')',names))
        if any(normalize(sql or '')!=expected[name] for name,sql in actual.items()):
            raise ValueError('research_schema_changed')
        complete=len(actual)==len(expected)
        if complete:
            protocol(c)  # Verify the entire original payload against its stored SHA.
            if measurement_contract(c) is None:
                raise ValueError('research_measurement_contract_missing')
        c.commit()
    except BaseException:
        if c.in_transaction:
            try:c.rollback()
            except sqlite3.Error as error:
                raise CapacityConnectionUnusable('research_startup_rollback_failed') from error
        if c.in_transaction:
            raise CapacityConnectionUnusable('research_startup_transaction_not_restored')
        raise
    if not complete:initialize(c,now)
    if c.in_transaction:
        raise CapacityConnectionUnusable('research_startup_transaction_not_restored')


def measurement_contract(c):
    if not exists(c, PREFIX + 'research_measurement_contract'):
        return None
    row = c.execute('SELECT payload_json,sha256 FROM contract_trader_context_research_measurement_contract WHERE id=1').fetchone()
    if not row or hashlib.sha256(row[0].encode()).hexdigest() != row[1]:
        raise ValueError('research_measurement_contract_missing_or_changed')
    return json.loads(row[0])


def admit(c, policy, key, direction, now, facts):
    p = protocol(c)
    if not p['start_ms'] <= now < p['end_ms']:
        return
    if c.execute('SELECT 1 FROM contract_trader_context_research_admissions WHERE policy=? AND candidate_key=?', (policy, key)).fetchone():
        return
    start = now // DAY * DAY
    status = 'accepted'
    if direction not in ('bullish', 'bearish'):
        status = 'direction_unknown'
    elif c.execute('SELECT 1 FROM contract_trader_context_research_admissions WHERE policy=? AND status=\'accepted\' AND direction=? AND admitted_at_ms>? AND admitted_at_ms<=? LIMIT 1', (policy, direction, now - HORIZON, now)).fetchone():
        status = 'direction_cluster'
    elif c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE policy=? AND status=\'accepted\' AND admitted_at_ms>=? AND admitted_at_ms<?', (policy, start, start + DAY)).fetchone()[0] >= 6:
        status = 'daily_budget'
    # Facts are an explicit allowlist. Outcomes and identifiers of recipients cannot be admitted.
    safe = {k: facts[k] for k in ('source_at_ms', 'known_at_ms', 'basis', 'quality', 'persistent', 'structure', 'book', 'spot', 'reason_codes', 'prior_vol_usd') if k in facts}
    safe.update(public_strata_facts(facts))
    owned = not c.in_transaction
    active = False
    try:
        if owned:
            c.execute('BEGIN')
        c.execute('SAVEPOINT research_admission')
        active = True
        inserted = c.execute('INSERT OR IGNORE INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
            (policy, key[:1024], direction, now, status, json.dumps(safe, separators=(',', ':'), allow_nan=False))).rowcount
        if inserted and status == 'accepted':
            introduced = measurement_contract(c)['introduced_at_ms']
            for delay in p['delays_ms']:
                c.execute('INSERT OR IGNORE INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                    (policy, key[:1024], delay, now + delay, 'pending', '{}'))
                if now >= introduced:
                    for horizon in (60, 300):
                        c.execute('INSERT OR IGNORE INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)',
                            (policy, key[:1024], delay, horizon, now + delay, now + delay + horizon * 1000, 'pending', '{}'))
        c.execute('RELEASE research_admission')
    except BaseException:
        _rollback_scope(c, 'research_admission', owned, active)
        raise


@dataclass(frozen=True)
class _AdmissionFacts:
    encoded: str | None
    error: Exception | None = None

    def consume(self):
        if self.error is not None:
            raise self.error
        return self.encoded


def _prepare_admission_facts(facts):
    """Same public projection; defer unused-input errors past the old skip gates."""
    try:
        safe = {k: facts[k] for k in ('source_at_ms', 'known_at_ms', 'basis', 'quality', 'persistent', 'structure', 'book', 'spot', 'reason_codes', 'prior_vol_usd') if k in facts}
        safe.update(public_strata_facts(facts))
        return _AdmissionFacts(json.dumps(safe, separators=(',', ':'), allow_nan=False))
    except (TypeError, ValueError, OverflowError) as error:
        return _AdmissionFacts(None, error)


def _admit_prepared(c, policy, key, direction, now, facts, p, measurement_cache=None, admission_state=None):
    """Tick-only path: pinned protocol, prepared facts, dynamic writer eligibility.

    The caller retains the strict snapshot/epoch upgrade check. No eligibility,
    admission time, paper clock or outcome is decided during facts preparation.
    """
    if not p['start_ms'] <= now < p['end_ms']:
        return
    duplicate = (admission_state.contains(c,policy,key) if admission_state is not None else
                 c.execute('SELECT 1 FROM contract_trader_context_research_admissions WHERE policy=? AND candidate_key=?', (policy, key)).fetchone())
    if duplicate:
        return
    status = admission_state.status(c,policy,direction,now) if admission_state is not None else None
    encoded = facts.consume()
    start = now // DAY * DAY
    owned = not c.in_transaction
    active = False
    try:
        if owned:
            c.execute('BEGIN')
        if admission_state is None:
            c.execute('SAVEPOINT research_admission')
            active = True
            cursor = c.execute('''INSERT OR IGNORE INTO contract_trader_context_research_admissions
SELECT ?,?,?,?,CASE
 WHEN ? THEN 'direction_unknown'
 WHEN EXISTS(SELECT 1 FROM contract_trader_context_research_admissions WHERE policy=? AND status='accepted' AND direction=? AND admitted_at_ms>? AND admitted_at_ms<=?) THEN 'direction_cluster'
 WHEN (SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE policy=? AND status='accepted' AND admitted_at_ms>=? AND admitted_at_ms<?)>=6 THEN 'daily_budget'
 ELSE 'accepted' END,? RETURNING status''',
            (policy, key[:1024], direction, now, direction not in ('bullish', 'bearish'),
             policy, direction, now-HORIZON, now, policy, start, start+DAY, encoded))
            try:
                inserted = cursor.fetchall()  # Exhaust the write statement before any SAVEPOINT release.
            finally:
                cursor.close()
            accepted = bool(inserted) and inserted[0][0] == 'accepted'
        else:
            # The entire optimized tick is the rollback scope. Never recover a
            # failed candidate and continue using this mutated local state.
            cursor = c.execute('INSERT OR IGNORE INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
                               (policy,key[:1024],direction,now,status,encoded))
            try:
                inserted = cursor.rowcount
            finally:
                cursor.close()
            admission_state.inserted(c,policy,key,direction,now,status,inserted)
            accepted = inserted == 1 and status == 'accepted'
        if accepted:
            if measurement_cache is not None and measurement_cache:
                introduced = measurement_cache[0]
            else:
                introduced = measurement_contract(c)['introduced_at_ms']
                if measurement_cache is not None:
                    measurement_cache.append(introduced)
            for delay in p['delays_ms']:
                c.execute('INSERT OR IGNORE INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                          (policy, key[:1024], delay, now+delay, 'pending', '{}'))
                if now >= introduced:
                    for horizon in (60, 300):
                        c.execute('INSERT OR IGNORE INTO contract_trader_context_research_paper_horizons VALUES(?,?,?,?,?,?,?,?)',
                                  (policy, key[:1024], delay, horizon, now+delay, now+delay+horizon*1000, 'pending', '{}'))
        if active:
            c.execute('RELEASE research_admission')
            active = False
    except BaseException:
        if admission_state is not None:
            admission_state.discard()
        _rollback_scope(c, 'research_admission', owned, active)
        raise


def closed_policies(b):
    f = b['flow']
    a, z = b['start']['price'], b['end']['price']
    total = f['buy_btc'] + f['sell_btc']
    if not all(finite(v) for v in (total, a, z, f['coverage'])) or a <= 0 or f['coverage'] < .95 or total < 500:
        return []
    result = ['volume_closed60_v1']
    if abs(10000 * (z / a - 1)) + 1e-9 >= 5 and (z - a) * (f['buy_btc'] - f['sell_btc']) > 0:
        result.append('volume_momentum_closed60_500btc_5bps_v1')
    return result


def component_policies(f):
    if f.get('quality') is not True:
        return []
    gates = ('persistent', 'structure', 'book', 'spot')
    names = [('component_probe_all_v1', None)] + [(f'component_probe_without_{g}_v1', g) for g in gates]
    return [name for name, removed in names if all(f.get(g) is True for g in gates if g != removed)]


def finite(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)


def path_outcome(at, direction, prices, now, horizon_sec=900):
    if horizon_sec not in (60, 300, 900):
        raise ValueError("unsupported_paper_horizon")
    horizon_ms = horizon_sec * 1000
    expected_slots = horizon_ms // 2500
    out = dict(status='pending', coverage=None, max_gap_ms=None, mfe_usd=None,
        mae_usd=None, first_touch='unknown', favorable_500=None, adverse_500=None,
        favorable_first_at_ms=None, adverse_first_at_ms=None, end_change_usd=None,
        net_profit_usd=None, reason='costs_and_executable_prices_unavailable',
        evaluation_version='trader_context_paper_path_v1', clock_kind='paper_not_delivery')
    if now < at + horizon_ms:
        return out
    out['status'] = 'unknown'
    valid = [(t, k, v) for t, k, v in prices if 0 < t <= k <= min(now, at + horizon_ms) and finite(v) and v > 0]
    refs = [p for p in valid if p[0] <= at and p[1] <= at and at - p[0] <= 5000]
    if not refs:
        out['reason'] = 'reference_not_known_at_paper_clock'
        return out
    ref = max(refs)
    unique = {}
    for t, k, v in valid:
        if at < t <= at + horizon_ms:
            if t in unique and unique[t][1] != v:
                out['reason'] = 'conflicting_price_observations'
                return out
            if t not in unique or k < unique[t][0]:
                unique[t] = (k, v)
    ts = sorted(unique)
    slots = {(k - at - 1) // 2500 for k, _ in unique.values() if 0 <= (k - at - 1) // 2500 < expected_slots}
    out['coverage'] = len(slots) / expected_slots
    out['max_gap_ms'] = max((b - a for a, b in zip([at] + ts, ts + [at + horizon_ms])), default=horizon_ms)
    if len(slots) / expected_slots < .95 or out['max_gap_ms'] > 10000:
        out['reason'] = 'price_path_incomplete'
        return out
    out.update(status='complete', reference_price_usd=ref[2], reference_source_at_ms=ref[0],
        reference_received_at_ms=ref[1], end_change_usd=unique[ts[-1]][1] - ref[2], last_source_at_ms=ts[-1])
    if direction not in ('bullish', 'bearish'):
        out['first_touch'] = 'direction_unknown'
        return out
    sign = 1 if direction == 'bullish' else -1
    aligned = [(t, sign * (unique[t][1] - ref[2])) for t in ts]
    favorable = next((t for t, v in aligned if v >= 500), None)
    adverse = next((t for t, v in aligned if v <= -500), None)
    out.update(mfe_usd=max(0, max(v for _, v in aligned)), mae_usd=max(0, max(-v for _, v in aligned)),
        favorable_500=favorable is not None, adverse_500=adverse is not None,
        favorable_first_at_ms=favorable, adverse_first_at_ms=adverse,
        first_touch=('favorable' if adverse is None or favorable is not None and favorable < adverse else 'adverse') if favorable or adverse else 'none')
    return out


def split_at(p, at):
    if not p['start_ms'] <= at < p['end_ms']:
        return 'outside'
    if p['split_ms'] - HORIZON < at < p['split_ms'] + HORIZON:
        return 'purged'
    return 'development' if at < p['split_ms'] else 'holdout'


def public_strata_facts(facts):
    """Only public labels known at admission; never infer missing old facts."""
    behaviors = {'persistent_buy_pressure_unattributed', 'persistent_sell_pressure_unattributed',
                 'persistent_buy_pressure', 'persistent_sell_pressure', 'initiative_long_build',
                 'initiative_short_build', 'downside_absorption', 'upside_suppression',
                 'short_covering', 'long_unwind', 'long_liquidation_cascade', 'short_squeeze', 'baseline'}
    sources = {'binance:perp', 'okx:perp', 'bybit:perp', 'binance:spot',
               'coinbase:spot', 'bitfinex:spot', 'kraken:spot'}
    behavior = facts.get('behavior_type')
    coverage = facts.get('source_coverage')
    valid_coverage = (isinstance(coverage, list) and 0 < len(coverage) <= 12
                      and all(isinstance(x, str) and x in sources for x in coverage))
    return dict(behavior_type=behavior if isinstance(behavior, str) and behavior in behaviors else 'unknown',
                source_coverage=sorted(set(coverage)) if valid_coverage else None)


def context_strata_facts(context, cutoff):
    """Public snapshot facts only, with clocks bounded by its evidence cutoff.

    Confluence sources already share the source window in the Rust producer.
    This set describes observed activity, never total feed completeness.
    """
    coverage = []
    confluence = context.get('confluence')
    sources = confluence.get('sources', []) if isinstance(confluence, dict) else []
    if isinstance(sources, list) and len(sources) <= 12 and type(cutoff) is int:
        for source in sources:
            if not isinstance(source, dict) or source.get('status') != 'available':
                continue
            start, end, at, known = (source.get(k) for k in
                ('windowStartAtMs', 'windowEndAtMs', 'sourceAtMs', 'knownAtMs'))
            activity, net = source.get('activityCoverage'), source.get('netNotionalUsd')
            if (not all(type(v) is int for v in (start, end, at, known))
                    or not 0 < start < end == at <= known <= cutoff
                    or type(activity) not in (int, float) or not math.isfinite(activity)
                    or not .95 <= activity <= 1
                    or type(net) not in (int, float) or not math.isfinite(net)):
                continue
            venue, market = source.get('venue'), source.get('market')
            if isinstance(venue, str) and isinstance(market, str):
                coverage.append(venue + ':' + market)
    return public_strata_facts(dict(behavior_type=context.get('behavior'), source_coverage=coverage))


def baseline_strata_facts(flow, source, end, known):
    """Identify the baseline rule and its recorded execution activity sources."""
    facts = dict(behavior_type='baseline', source_coverage=None)
    if not isinstance(flow, dict):
        return facts
    start, finish, received = (flow.get(k) for k in ('start_ms','end_ms','known_at_ms'))
    activity, venues = flow.get('coverage'), flow.get('venue')
    if (not all(type(v) is int for v in (start,finish,received,end,known))
            or not 0 < start < finish == end <= received == known or end-start != 60000
            or type(activity) not in (int,float) or not math.isfinite(activity) or not .95 <= activity <= 1
            or flow.get('market') != 'perp' or not isinstance(venues,str) or len(venues)>40
            or flow.get('source') != source or source != venues+'_perp_execution'):
        return facts
    parts = venues.split('+')
    if (not 1 <= len(parts) <= 3 or len(set(parts)) != len(parts)
            or any(v not in ('binance','okx','bybit') for v in parts)):
        return facts
    return public_strata_facts(dict(behavior_type='baseline',source_coverage=[v+':perp' for v in parts]))


def receipt_strata_facts(anchor):
    """Never reconstruct a send-time stratum from a later snapshot."""
    unknown = dict(behavior_type='unknown', source_coverage=None)
    x = anchor.get('contextAtDelivery')
    if not isinstance(x, dict):
        return unknown
    asof, send, ack = (anchor.get(k) for k in ('contextAsOfMs','sendStartedAtMs','deliveryAckAtMs'))
    event, known, expires = (x.get(k) for k in ('eventAtMs','sourceKnownAtMs','expiresAtMs'))
    if (anchor.get('associationStatus') != 'context_attached_at_send'
            or anchor.get('caseIdentityVersion') != 'cwm_execution_process_v2'
            or not all(type(v) is int for v in (asof,send,ack,event,known,expires))
            or not 0 < event <= known <= asof <= send <= ack
            or send - asof >= 15000 or expires <= send
            or anchor.get('sourceEventAtMs') != event
            or any(not isinstance(x.get(k),str) or not x[k] or x[k] != anchor.get(k)
                   for k in ('caseId','executionProcessId','sourceEventId'))
            or x['executionProcessId'] != x['caseId']
            or x.get('gradeProcessId') != anchor.get('gradeProcessId')):
        return unknown
    return context_strata_facts(x, asof)


def receipt_strata(data, protocol):
    # An unknown identity prevents a trustworthy independent-case denominator.
    if data['identity_errors']:
        return []
    result = []
    for horizon, rows in data['rows'].items():
        first = {}
        for ack, anchor, outcome in rows:
            first.setdefault(anchor.get('gradeProcessId') or anchor['caseId'], (ack,anchor,outcome))
        groups = defaultdict(list)
        for ack, anchor, outcome in first.values():
            facts = receipt_strata_facts(anchor)
            source = ','.join(facts['source_coverage']) if facts['source_coverage'] else 'unknown'
            direction = anchor.get('direction') if anchor.get('direction') in ('bullish','bearish') else 'unknown'
            groups[(split_at(protocol,ack),direction,facts['behavior_type'],source)].append((ack,outcome))
        for (split,direction,behavior,source), group in sorted(groups.items()):
            valid = [(ack,o) for ack,o in group if o['status']=='complete'
                     and o['first_touch'] in ('none','favorable','adverse')]
            result.append(dict(horizon_sec=horizon,split=split,direction=direction,
                behavior_type=behavior,source_coverage=source,n=len(group),evaluable=len(valid),
                pending=sum(o['status']=='pending' for _,o in group),unknown=len(group)-len(valid)-sum(o['status']=='pending' for _,o in group),
                primary_rate=sum(o['first_touch']=='favorable' for _,o in valid)/len(valid) if valid else None,
                mfe_mean_usd=mean([o['mfe_usd'] for _,o in valid if finite(o['mfe_usd']) and o['mfe_usd']>=0]),
                mae_mean_usd=mean([o['mae_usd'] for _,o in valid if finite(o['mae_usd']) and o['mae_usd']>=0]),
                clock_kind='actual_delivery_ack',denominator_status='complete_receipt_identity'))
    return result


def receipt_rows(c, p, now):
    """Batch-read receipt identities and outcomes; preserve unverifiable rows."""
    by_horizon = {h: [] for h in (60, 300, 900)}
    if not exists(c, PREFIX + 'anchors'):
        return dict(rows=by_horizon, identity_errors=0, messages=0)
    columns = 'SELECT a.platform,a.message_id,a.case_id,a.delivery_ack_at_ms,a.payload_json,'
    joined = exists(c, PREFIX + 'outcomes')
    sql = (columns + 'o.horizon_sec,o.payload_json FROM contract_trader_context_anchors a '
           'LEFT JOIN contract_trader_context_outcomes o ON o.platform=a.platform '
           'AND o.message_id=a.message_id AND o.horizon_sec IN (60,300,900)' if joined else
           columns + 'NULL,NULL FROM contract_trader_context_anchors a')
    sql += (' WHERE a.delivery_ack_at_ms>=? AND a.delivery_ack_at_ms<? AND a.delivery_ack_at_ms<=? '
            'ORDER BY a.delivery_ack_at_ms,a.message_id')
    identities = {}
    for platform, message, case, ack, raw, horizon, payload in c.execute(sql, (p['start_ms'], p['end_ms'], now)):
        identity = (platform, message)
        if identity not in identities:
            try:
                anchor = json.loads(raw)
            except (TypeError, ValueError):
                anchor = None
            valid = (isinstance(anchor, dict) and platform == 'discord' and valid_id(message)
                     and isinstance(case, str) and 0 < len(case) <= 512
                     and anchor.get('platform') == platform and anchor.get('messageId') == message
                     and anchor.get('caseId') == case and anchor.get('deliveryAckAtMs') == ack
                     and (anchor.get('gradeProcessId') is None or
                          isinstance(anchor['gradeProcessId'], str) and 0 < len(anchor['gradeProcessId']) <= 512))
            identities[identity] = dict(ack=ack, anchor=anchor if valid else None, outcomes={})
        if horizon is not None:
            outcomes = identities[identity]['outcomes']
            # An impossible duplicate persisted key cannot select a good result.
            outcomes[horizon] = payload if horizon not in outcomes else None
    errors = sum(row['anchor'] is None for row in identities.values())
    for row in identities.values():
        ack, anchor = row['ack'], row['anchor']
        if anchor is None:
            continue  # Count remains in messages; all case ratios become unavailable below.
        for horizon in by_horizon:
            raw = row['outcomes'].get(horizon)
            try:
                outcome = json.loads(raw) if raw is not None else {}
            except (TypeError, ValueError):
                outcome = {}
            outcome = outcome if isinstance(outcome, dict) else {}
            evaluated = outcome.get('evaluatedAtMs')
            matured = now >= ack + horizon * 1000
            known = type(evaluated) is int and ack + horizon * 1000 <= evaluated <= now
            status = 'pending' if not matured or type(evaluated) is int and evaluated > now else 'unknown'
            if outcome.get('status') == 'pending':
                status = 'pending'
            if matured and known and outcome.get('status') in ('complete', 'unknown'):
                status = outcome['status']
            if (outcome.get('horizonSec', horizon) != horizon
                    or outcome.get('deliveryAckAtMs', ack) != ack
                    or outcome.get('horizonEndMs', ack + horizon * 1000) != ack + horizon * 1000):
                status = 'unknown' if matured else 'pending'
            value = dict(status=status, first_touch=outcome.get('firstTouch', 'unknown') if known else 'unknown',
                         evaluated_at_ms=evaluated if known else None,
                         mfe_usd=outcome.get('mfeUsd') if known else None,
                         mae_usd=outcome.get('maeUsd') if known else None,
                         favorable_first_at_ms=outcome.get('favorableFirstAtMs') if known else None)
            by_horizon[horizon].append((ack, anchor, value))
    return dict(rows=by_horizon, identity_errors=errors, messages=len(identities))


def receipt_horizon_summaries(c, p, now, receipt_data=None):
    """Three real-receipt horizons, with unknown identity disabling ratios."""
    data = receipt_data if receipt_data is not None else receipt_rows(c, p, now)
    summaries = []
    for horizon, rows in data['rows'].items():
        unique = {}
        for ack, anchor, outcome in rows:
            unique.setdefault(anchor.get('gradeProcessId') or anchor['caseId'], (ack, outcome))
        valid = [(ack, o) for ack, o in unique.values()
                 if o['status'] == 'complete' and o['first_touch'] in ('none', 'favorable', 'adverse')]
        unavailable = data['identity_errors'] > 0
        successes = sum(o['first_touch'] == 'favorable' for _, o in valid)
        waits = [o['favorable_first_at_ms'] - ack for ack, o in valid
                 if type(o.get('favorable_first_at_ms')) is int
                 and ack <= o['favorable_first_at_ms'] <= ack + horizon * 1000]
        summaries.append(dict(horizon_sec=horizon, messages=data['messages'],
            denominator_status='unavailable_identity' if unavailable else 'complete_receipt_identity',
            identity_unknown_messages=data['identity_errors'],
            independent_cases=None if unavailable else len(unique), evaluable=0 if unavailable else len(valid),
            pending=None if unavailable else sum(o['status'] == 'pending' for _, o in unique.values()),
            unknown=None if unavailable else sum(o['status'] == 'unknown' or o['status'] == 'complete'
                       and o['first_touch'] not in ('none', 'favorable', 'adverse') for _, o in unique.values()),
            primary_rate=successes/len(valid) if valid and not unavailable else None,
            primary_rate_all_cases_lower_bound=successes/len(unique) if unique and not unavailable else None,
            mfe_mean_usd=mean([o['mfe_usd'] for _, o in valid if finite(o['mfe_usd']) and o['mfe_usd'] >= 0]) if not unavailable else None,
            mae_mean_usd=mean([o['mae_usd'] for _, o in valid if finite(o['mae_usd']) and o['mae_usd'] >= 0]) if not unavailable else None,
            mfe_observations=sum(finite(o['mfe_usd']) and o['mfe_usd'] >= 0 for _, o in valid) if not unavailable else 0,
            mae_observations=sum(finite(o['mae_usd']) and o['mae_usd'] >= 0 for _, o in valid) if not unavailable else 0,
            lead_mean_ms=mean(waits) if not unavailable else None,
            lead_observations=len(waits) if not unavailable else 0,
            daily_block_interval=daily_interval(valid) if not unavailable else
                dict(status='unavailable_receipt_identity', days=None, lower=None, upper=None),
            net_profit_usd=None, clock_kind='actual_delivery_ack'))
    return summaries


def paper_horizon_metrics(rows, horizon):
    valid = [(at, x) for at, status, x in rows if status == 'complete'
             and x.get('first_touch') in ('none', 'favorable', 'adverse')]
    return dict(horizon_sec=horizon, n=len(rows), complete=len(valid),
        pending=sum(status == 'pending' for _, status, _ in rows),
        unknown=sum(status == 'unknown' for _, status, _ in rows),
        primary_rate=sum(x['first_touch'] == 'favorable' for _, x in valid)/len(valid) if valid else None,
        mfe_mean_usd=mean([x.get('mfe_usd') for _, x in valid]),
        mae_mean_usd=mean([x.get('mae_usd') for _, x in valid]),
        mfe_prior_vol_units=mean([x.get('mfe_prior_vol_units') for _, x in valid]),
        mae_prior_vol_units=mean([x.get('mae_prior_vol_units') for _, x in valid]),
        lead_mean_ms=mean([x['favorable_first_at_ms']-at for at, x in valid if x.get('favorable_first_at_ms')]),
        daily_block_interval=daily_interval(valid),
        unknown_reasons=dict(Counter(x.get('reason', 'unavailable_paper_outcome')
                                     for _, status, x in rows if status == 'unknown')),
        net_profit_usd=None, clock_kind='paper_latency_assumption')


def report(c, now):
    p = protocol(c)
    paper = defaultdict(list)
    paper_horizons = defaultdict(list)
    short = {}
    if exists(c, PREFIX + 'research_paper_horizons'):
        for pol, key, delay, horizon, clock, end, status, payload in c.execute('SELECT h.* FROM contract_trader_context_research_paper_horizons h JOIN contract_trader_context_research_admissions a USING(policy,candidate_key) WHERE a.admitted_at_ms<=?', (now,)):
            short[(pol, key, delay, horizon)] = (clock, end, status, payload)
    strata = defaultdict(list)
    for pol, key, delay, clock, status, payload, direction, facts in c.execute('SELECT p.*,a.direction,a.facts_json FROM contract_trader_context_research_paper p JOIN contract_trader_context_research_admissions a USING(policy,candidate_key) WHERE a.admitted_at_ms<=? ORDER BY clock_ms,p.policy,p.candidate_key', (now,)):
        x = json.loads(payload)
        if now < clock + HORIZON or not isinstance(x.get('evaluated_at_ms'), int) or x['evaluated_at_ms'] > now:
            status, x = 'pending', {}
        paper[(pol, delay, split_at(p, clock))].append((clock, status, x))
        for horizon in (60, 300, 900):
            if horizon == 900:
                hstatus, result = status, x
            else:
                item = short.get((pol, key, delay, horizon))
                if item is None:
                    hstatus = 'pending' if now < clock + horizon * 1000 else 'unknown'
                    result = dict(reason='measurement_not_collected_before_introduction')
                else:
                    hclock, end, hstatus, raw = item
                    try:
                        result = json.loads(raw)
                    except (TypeError, ValueError):
                        result = {}
                    result = result if isinstance(result, dict) else {}
                    evaluated = result.get('evaluated_at_ms')
                    if hclock != clock or end != clock + horizon * 1000:
                        hstatus, result = 'unknown', dict(reason='paper_horizon_clock_identity_mismatch')
                    elif now < end or type(evaluated) is int and evaluated > now or hstatus == 'pending':
                        hstatus, result = 'pending', {}
                    elif (hstatus not in ('complete', 'unknown') or type(evaluated) is not int
                          or evaluated < end or result.get('horizon_sec') != horizon):
                        hstatus, result = 'unknown', dict(reason='paper_horizon_payload_unavailable')
            paper_horizons[(pol, delay, split_at(p, clock), horizon)].append((clock, hstatus, result))

        f = json.loads(facts)
        v = f.get('prior_vol_usd')
        band = 'unknown' if not finite(v) else 'le100usd' if v <= 100 else 'le250usd' if v <= 250 else 'gt250usd'
        dimensions = public_strata_facts(f)
        sources = ','.join(dimensions['source_coverage']) if dimensions['source_coverage'] else 'unknown'
        strata[(pol, delay, split_at(p, clock), direction, f.get('basis', 'unavailable'), band,
                dimensions['behavior_type'], sources)].append((status, x))
    summary = []
    for (pol, delay, split), rows in sorted(paper.items()):
        valid = [(at, x) for at, status, x in rows if status == 'complete' and x.get('first_touch') in ('none', 'favorable', 'adverse')]
        metrics = dict(policy=pol, delay_ms=delay, split=split, n=len(rows), complete=len(valid),
            pending=sum(s == 'pending' for _, s, _ in rows), unknown=sum(s == 'unknown' for _, s, _ in rows),
            primary_rate=sum(x['first_touch'] == 'favorable' for _, x in valid) / len(valid) if valid else None,
            mfe_mean_usd=mean([x.get('mfe_usd') for _, x in valid]),
            mae_mean_usd=mean([x.get('mae_usd') for _, x in valid]),
            mfe_prior_vol_units=mean([x.get('mfe_prior_vol_units') for _, x in valid]),
            mae_prior_vol_units=mean([x.get('mae_prior_vol_units') for _, x in valid]),
            lead_mean_ms=mean([x['favorable_first_at_ms'] - at for at, x in valid if x.get('favorable_first_at_ms')]),
            daily_block_interval=daily_interval(valid), net_profit_usd=None)
        metrics['horizons'] = [paper_horizon_metrics(paper_horizons[(pol, delay, split, h)], h) for h in (60, 300, 900)]
        summary.append(metrics)
    stratified = []
    for (pol, delay, split, direction, basis, band, behavior, sources), rows in sorted(strata.items()):
        valid_rows = [x for status, x in rows if status == 'complete' and x.get('first_touch') in ('none', 'favorable', 'adverse')]
        stratified.append(dict(policy=pol, delay_ms=delay, split=split, direction=direction, basis=basis,
            prior_volatility_band=band, behavior_type=behavior, source_coverage=sources,
            n=len(rows), evaluable=len(valid_rows),
            unknown=sum(status == 'unknown' for status, _ in rows), pending=sum(status == 'pending' for status, _ in rows),
            primary_rate=sum(x['first_touch'] == 'favorable' for x in valid_rows)/len(valid_rows) if valid_rows else None))
    # One batch supplies both the legacy 15m view and the horizon table.
    receipt_data = receipt_rows(c, p, now)
    actual = receipt_data['rows'][900]
    unique = {}
    for ack, a, o in actual:
        # V1 process identity collapses candidate/confirmation across optional V2 association.
        unique.setdefault(a.get('gradeProcessId') or a['caseId'], (ack, a, o))
    valid = [(at, o) for at, _, o in unique.values() if o.get('status') == 'complete' and o.get('evaluated_at_ms', now + 1) <= now and o.get('first_touch') in ('favorable', 'adverse', 'none')]
    actual_summary = dict(messages=len(actual), independent_cases=len(unique), evaluable=len(valid),
        pending=sum(o.get('status') == 'pending' for _, _, o in unique.values()),
        unknown=sum(o.get('status') == 'unknown' for _, _, o in unique.values()),
        primary_rate=sum(o['first_touch'] == 'favorable' for _, o in valid) / len(valid) if valid else None,
        daily_block_interval=daily_interval(valid),
        context_attached_messages=sum(a.get('associationStatus') == 'context_attached_at_send' for _, a, _ in actual),
        net_profit_usd=None)
    latency = sorted(at-a['sendStartedAtMs'] for at,a,_ in actual if isinstance(a.get('sendStartedAtMs'),int) and 0<a['sendStartedAtMs']<=at)
    actual_summary['send_to_ack_ms'] = dict(n=len(latency), mean=mean(latency), p95=latency[max(0,math.ceil(.95*len(latency))-1)] if latency else None)
    actual_summary['invalidation_updates_within15m'] = None
    if exists(c, PREFIX+'message_updates'):
        updates = Counter()
        for status, finished in c.execute('SELECT u.status,u.updated_at_ms FROM contract_trader_context_message_updates u JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE a.delivery_ack_at_ms>=? AND a.delivery_ack_at_ms<? AND u.observed_at_ms>=a.delivery_ack_at_ms AND u.observed_at_ms<=a.delivery_ack_at_ms+? AND u.observed_at_ms<=?', (p['start_ms'],p['end_ms'],HORIZON,now)):
            updates['update_unknown' if status=='prepared' or finished>now else status] += 1
        actual_summary['invalidation_updates_within15m'] = dict(updates)
    subset = {}
    for at, a, o in actual:
        x = a.get('contextAtDelivery') or {}
        if (a.get('associationStatus') == 'context_attached_at_send' and
                x.get('behaviorStage') in ('confirmed', 'strengthened') and
                x.get('currentPriceValidation') == 'accepted' and
                (x.get('opportunity') or {}).get('state') == 'context_available'):
            subset.setdefault(a.get('gradeProcessId') or a['caseId'], (at, o))
    subset_valid = [(at, o) for at, o in subset.values() if o.get('status') == 'complete' and o.get('first_touch') in ('none', 'favorable', 'adverse')]
    actual_summary['context_shadow_at_actual_send'] = dict(independent_cases=len(subset), evaluable=len(subset_valid),
        primary_rate=sum(o['first_touch'] == 'favorable' for _, o in subset_valid)/len(subset_valid) if subset_valid else None,
        semantics='frozen_actually_attached_context_not_later_reconstruction')
    health = c.execute('SELECT * FROM contract_trader_context_research_health WHERE id=1').fetchone()
    capture = c.execute('SELECT start_ms,last_ms,gaps FROM contract_trader_context_research_capture WHERE id=1').fetchone() if exists(c, PREFIX + 'research_capture') else None
    rejected = [dict(policy=a, status=b, n=n) for a, b, n in c.execute('SELECT policy,status,COUNT(*) FROM contract_trader_context_research_admissions WHERE admitted_at_ms<=? GROUP BY policy,status', (now,))]
    misses = Counter()
    if exists(c, PREFIX + 'research_misses'):
        for status, payload in c.execute('SELECT status,payload_json FROM contract_trader_context_research_misses WHERE window_start_ms+?<=?', (HORIZON, min(now, p['end_ms']))):
            x = json.loads(payload)
            if not isinstance(x.get('evaluated_at_ms'), int) or x['evaluated_at_ms'] > now:
                status, x = 'pending', {}
            misses[status] += 1
            if x.get('large_move'):
                misses['large_move_windows'] += 1
                misses['without_prior_accepted_behavior'] += not x.get('prior_accepted_behavior', False)
    overflow = c.execute("SELECT value FROM contract_trader_context_meta WHERE key='intake_overflow'").fetchone()[0] if exists(c, PREFIX + 'meta') else None
    expected_windows = max(0, (min(now - 5000, p['end_ms']) // HORIZON - (p['start_ms'] + HORIZON - 1) // HORIZON))
    misses['unobserved_windows'] = max(0, expected_windows - sum(misses.get(k, 0) for k in ('complete', 'unknown', 'pending')))
    # Unknown/pending remain visible in the full admitted denominator.
    actual_summary['primary_rate_all_cases_lower_bound'] = sum(o['first_touch'] == 'favorable' for _, o in valid) / len(unique) if unique else None
    horizons = receipt_horizon_summaries(c, p, now, receipt_data)
    actual_summary.update(next(row for row in horizons if row['horizon_sec'] == 900))
    actual_summary['horizons'] = horizons
    actual_summary['strata'] = receipt_strata(receipt_data, p)
    if receipt_data['identity_errors']:
        actual_summary['context_attached_messages'] = None
        actual_summary['context_shadow_at_actual_send'] = dict(independent_cases=None, evaluable=0,
            primary_rate=None, status='unavailable_receipt_identity',
            semantics='frozen_actually_attached_context_not_later_reconstruction')
    return dict(version='trader_context_forward_report_v1', protocol=p,
        protocol_sha256=c.execute('SELECT sha256 FROM contract_trader_context_research_protocol').fetchone()[0],
        as_of_ms=now, forecast_status='unvalidated', promotion_allowed=False,
        readiness='retention_expired_no_complete_denominator' if now > p['start_ms']+90*DAY else 'pending_28_natural_days' if now < p['end_ms'] else 'requires_independent_statistical_review',
        measurement_contract=measurement_contract(c), paper=summary, strata=stratified, comparisons=matched_comparisons(c, p, now), actual_receipts=actual_summary, admissions=rejected, missed_moves=dict(misses),
        coverage=dict(worker=health, capture=capture, intake_overflow=overflow,
            completeness='not_proven' if not capture or capture[2] or overflow or health and health[2] else 'observed_intervals_only'),
        limitations=['paper is not an actual receipt', 'component probes are diagnostic subsets, not causal production ablations',
            'unknown paths remain in denominator', 'no calibrated forecast or profit claim',
            'uncovered windows cannot be counted as no missed move', 'whole-market and hidden-account activity are not observable'])


def mean(values):
    values = [x for x in values if finite(x)]
    return sum(values) / len(values) if values else None


def matched_comparisons(c, p, now):
    rows = defaultdict(list)
    for pol, key, clock, status, raw in c.execute('SELECT policy,candidate_key,clock_ms,status,payload_json FROM contract_trader_context_research_paper WHERE delay_ms=2000 ORDER BY clock_ms,candidate_key'):
        if (clock // DAY + 1) * DAY + HORIZON > now:
            continue
        split = split_at(p, clock)
        if split not in ('development', 'holdout'):
            continue
        out = json.loads(raw)
        if not isinstance(out.get('evaluated_at_ms'), int) or out['evaluated_at_ms'] > now:
            status, out = 'pending', {}
        rows[(pol, split, clock // DAY)].append((status, out.get('first_touch')))
    pairs = [('context_shadow_v1', q) for q in ('current_source_admission_v1', 'volume_closed60_v1', 'volume_momentum_closed60_500btc_5bps_v1', 'legacy_volume_momentum_baseline', 'no_signal_closed60_v1')]
    pairs += [('component_probe_all_v1', f'component_probe_without_{g}_v1') for g in ('persistent', 'structure', 'book', 'spot')]
    result = []
    for a, b in pairs:
        for split in ('development', 'holdout'):
            blocks = []
            unknown = [0, 0]
            n = 0
            for day in sorted({d for pol, s, d in rows if s == split and pol in (a, b)}):
                ar, br = rows[(a, split, day)], rows[(b, split, day)]
                count = min(len(ar), len(br), 6)
                if not count:
                    continue
                selected = [ar[:count], br[:count]]
                counts = [sum(s == 'complete' and f == 'favorable' for s, f in x) for x in selected]
                for i, x in enumerate(selected):
                    unknown[i] += sum(s != 'complete' or f not in ('favorable', 'adverse', 'none') for s, f in x)
                blocks.append((count, counts[0], counts[1]))
                n += count
            delta = (sum(x[1] - x[2] for x in blocks) / n) if n else None
            interval = None
            if len(blocks) >= 7:
                rng = random.Random(20261020)
                estimates = []
                for _ in range(1000):
                    sample = [rng.choice(blocks) for _ in blocks]
                    estimates.append(sum(x[1] - x[2] for x in sample) / sum(x[0] for x in sample))
                estimates.sort()
                interval = [estimates[24], estimates[974]]
            result.append(dict(policy_a=a, policy_b=b, split=split, independent_days=len(blocks),
                matched_n_each=n, unknown_a=unknown[0], unknown_b=unknown[1],
                observed_success_lower_bound_delta=delta, daily_block_interval=interval,
                causal_gain_status='unidentifiable_observational_subsets', forecast_status='unvalidated'))
    return result


def daily_interval(valid):
    days = defaultdict(list)
    for at, x in valid:
        days[at // DAY].append(x['first_touch'] == 'favorable')
    if len(days) < 7:
        return dict(status='insufficient_independent_days', days=len(days), lower=None, upper=None)
    blocks = list(days.values())
    rng = random.Random(20261020)
    estimates = []
    for _ in range(1000):
        sample = [v for _ in blocks for v in rng.choice(blocks)]
        estimates.append(sum(sample) / len(sample))
    estimates.sort()
    return dict(status='observational_daily_block_95pct', days=len(days), lower=estimates[24], upper=estimates[974])


def valid_id(s):
    return isinstance(s, str) and s.isascii() and s.isdigit() and 17 <= len(s) <= 22


def exists(c, table):
    return c.execute('SELECT 1 FROM sqlite_master WHERE type=\'table\' AND name=?', (table,)).fetchone() is not None


def load_prices(c, begin, end):
    # Same original 2.5s sampler, never synthetic prices or an exchange request.
    if not exists(c, 'tof_alert_price_observations'):
        return []
    rows = c.execute("SELECT source_ts_ms,received_at_ms,price FROM tof_alert_price_observations WHERE reference_source='monitor_btc_composite_mid' AND source_ts_ms>=? AND source_ts_ms<=? AND received_at_ms<=? ORDER BY source_ts_ms LIMIT 50001", (begin, end, end)).fetchall()
    if len(rows) >= 50001:
        raise ValueError('bounded_price_path_overflow')
    return rows


def prior_volatility(c, at):
    prices = load_prices(c, at - HORIZON, at)
    return observed_volatility(prices, at)


def observed_volatility(prices, at):
    if path_outcome(at-HORIZON, 'unknown', prices, at)['status'] != 'complete':
        return None
    prices = [x for x in prices if at-HORIZON <= x[0] <= x[1] <= at]
    if len(prices) < 342:
        return None
    values = [x[2] for x in prices if finite(x[2]) and x[2] > 0]
    if len(values) < 342:
        return None
    avg = mean(values)
    return math.sqrt(sum((v - avg) ** 2 for v in values) / len(values))


def due_paper_jobs(c, now):
    primary = c.execute("SELECT policy,candidate_key,delay_ms,clock_ms,900,clock_ms+900000 FROM contract_trader_context_research_paper WHERE status='pending' AND clock_ms<=? ORDER BY clock_ms,policy,candidate_key,delay_ms LIMIT 6", (now - 905000,)).fetchall()
    short = c.execute("SELECT policy,candidate_key,delay_ms,clock_ms,horizon_sec,horizon_end_ms FROM contract_trader_context_research_paper_horizons WHERE status='pending' AND horizon_end_ms<=? ORDER BY horizon_end_ms,policy,candidate_key,delay_ms,horizon_sec LIMIT 6", (now - 5000,)).fetchall()
    return sorted(primary + short, key=lambda row: (row[5], row[0], row[1], row[2], row[4]))[:6]


def namespace_capacity_bytes(c, *, research_only):
    # sqlite_master.tbl_name includes every index of the selected tables.
    # The worker only mutates research_* tables, never source/current tables.
    selector = ("tbl_name GLOB 'contract_trader_context_research_*'" if research_only else
                "tbl_name GLOB 'contract_trader_context_*' AND tbl_name NOT GLOB 'contract_trader_context_research_*'")
    return c.execute('SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE aggregate=TRUE AND name IN '
                     '(SELECT name FROM sqlite_master WHERE ' + selector + ')').fetchone()[0]


def research_write_authorizer(action, table, _column, database, _origin):
    # Covers direct DML plus trigger and foreign-key cascade side effects.
    # Only research tables in main may change while the fixed partition is reused.
    if action in (sqlite3.SQLITE_INSERT, sqlite3.SQLITE_UPDATE, sqlite3.SQLITE_DELETE):
        if _origin is not None or database != 'main' or not table.startswith('contract_trader_context_research_'):
            return sqlite3.SQLITE_DENY
    return sqlite3.SQLITE_OK


def validate_research_write_schema(c):
    # Cascades need not carry a trigger origin in SQLite's authorizer callback.
    # This worker's fixed schema uses no foreign keys; reject unsupported ones.
    for database in ('main', 'temp'):
        names = c.execute("SELECT name FROM " + database + ".sqlite_master WHERE type='table' AND name GLOB 'contract_trader_context_research_*'").fetchall()
        for (name,) in names:
            quoted = '"' + name.replace('"', '""') + '"'
            if c.execute('PRAGMA ' + database + '.foreign_key_list(' + quoted + ')').fetchone():
                raise sqlite3.DatabaseError('research_foreign_key_side_effect_unsupported')


def prepare_path_work(c, now, protocol_data, sample, check, actual_clock):
    """Bounded CPU work in the pinned read snapshot, before any writer lock."""
    updates = []
    for pol, key, delay, clock, horizon, _end in due_paper_jobs(c, now):
        check()
        direction, facts = c.execute('SELECT direction,facts_json FROM contract_trader_context_research_admissions WHERE policy=? AND candidate_key=?', (pol, key)).fetchone()
        result = path_outcome(clock, direction, sample, now, horizon)
        v = json.loads(facts).get('prior_vol_usd')
        for field in ('mfe', 'mae'):
            result[field + '_prior_vol_units'] = result.get(field + '_usd') / v if finite(v) and v > 0 and result.get(field + '_usd') is not None else None
        result['evaluated_at_ms'] = actual_clock()
        if horizon != 900:
            result.update(horizon_sec=horizon, measurement_version='paper_short_horizons_v1')
        updates.append((pol, key, delay, horizon, result['status'], json.dumps(result, separators=(',', ':'))))
    miss = None
    start = (now - 5000) // HORIZON * HORIZON - HORIZON
    if protocol_data['start_ms'] <= start and start + HORIZON <= protocol_data['end_ms'] and not c.execute('SELECT 1 FROM contract_trader_context_research_misses WHERE window_start_ms=?', (start,)).fetchone():
        check()
        bull = path_outcome(start, 'bullish', sample, now)
        bear = path_outcome(start, 'bearish', sample, now)
        large = bull.get('favorable_500') is True or bear.get('favorable_500') is True
        touches = [x['favorable_first_at_ms'] for x in (bull, bear) if x.get('favorable_first_at_ms')]
        touch = min(touches) if touches else None
        direction = 'bullish' if touch is not None and touch == bull.get('favorable_first_at_ms') else 'bearish'
        prior = c.execute("SELECT 1 FROM contract_trader_context_research_admissions WHERE policy IN ('context_shadow_v1','current_source_admission_v1') AND status='accepted' AND direction=? AND admitted_at_ms>=? AND admitted_at_ms<? LIMIT 1", (direction, start - HORIZON, touch or start)).fetchone() is not None
        value = dict(large_move=large if bull['status'] == 'complete' else None, prior_accepted_behavior=prior,
            favorable_first_at_ms=touch, up=bull.get('mfe_usd'), down=bear.get('mfe_usd'), evaluated_at_ms=actual_clock(),
            semantics='retrospective_fixed_price_label_not_directional_forecast', coverage=bull['coverage'], max_gap_ms=bull['max_gap_ms'])
        miss = (start, bull['status'], json.dumps(value, separators=(',', ':')))
    check()
    return updates, miss


def prepare_candidate_work(c, p, now, intake, check):
    """Decode and derive only cutoff-known candidates in the pinned read phase."""
    universe, candidates = [], []
    def accept(policy, key, direction, facts, *, expires=None):
        check()
        # Inclusive ten-second source gate; context expiry remains exclusive.
        limit = facts['known_at_ms'] + 10001 if expires is None else expires
        candidates.append((policy, key, direction, facts, limit))
    if intake and exists(c, PREFIX + 'research_sources'):
        # All candidates, including source rejections; not the twenty displayed cases.
        rows = c.execute('SELECT source_event_id,evidence_key,source_at_ms,observed_at_ms,payload_json FROM contract_trader_context_research_sources WHERE source_at_ms>=? AND observed_at_ms>=? AND observed_at_ms<=? AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_admissions a WHERE a.policy=\'source_universe_v1\' AND a.candidate_key=source_event_id||\':\'||evidence_key) ORDER BY observed_at_ms,source_event_id,evidence_key LIMIT 64', (p['start_ms'], p['start_ms'], now)).fetchall()
        for source, key, at, known, raw in rows:
            check()
            try:
                f = json.loads(raw)
                if (not isinstance(f, dict) or f.get('direction') not in ('bullish', 'bearish', 'unknown')
                        or (f.get('grade_process_id') is not None and (not isinstance(f['grade_process_id'], str) or not 1 <= len(f['grade_process_id']) <= 512 or not f['grade_process_id'].isascii()))
                        or any(f.get(g) is not None and type(f[g]) is not bool for g in ('quality', 'source_qualified', 'source_admitted', 'persistent', 'structure', 'book', 'spot'))
                        or not isinstance(f.get('reason_codes'), list) or len(f['reason_codes']) > 64
                        or any(not isinstance(r, str) or len(r) > 256 for r in f['reason_codes'])):
                    raise ValueError('malformed_candidate')
            except (ValueError, TypeError):
                universe.append((source+':'+key, 'unknown', 'source_payload_unavailable', '{"reason_codes":["malformed_compact_candidate"]}'))
                continue
            f.update(source_at_ms=at, known_at_ms=known, basis='forward_source_components_not_production_gate_replacement')
            identity = source + ':' + key
            # Universe rows are observations, not admitted paper messages.
            universe.append((identity, f['direction'], 'source_admitted' if f.get('source_qualified') else 'source_rejected', json.dumps(f, separators=(',', ':'))))
            if f.get('source_qualified'):
                accept('current_source_admission_v1', f.get('grade_process_id') or source, f['direction'], f)
            for pol in component_policies(f):
                accept(pol, f.get('grade_process_id') or source, f['direction'], f)
    if intake and exists(c, PREFIX + 'current'):
        for case, at, cutoff, raw in c.execute('SELECT case_id,observed_at_ms,evidence_cutoff_ms,payload_json FROM contract_trader_context_current WHERE observed_at_ms>=? AND observed_at_ms<=? ORDER BY observed_at_ms LIMIT 128', (max(p['start_ms'], now - 15000), now)).fetchall():
            check()
            x = json.loads(raw)
            if x.get('eventAtMs', 0) < p['start_ms'] or not cutoff <= at <= now < x.get('expiresAtMs', 0):
                continue
            if x.get('behaviorStage') in ('confirmed', 'strengthened') and x.get('currentPriceValidation') == 'accepted' and (x.get('opportunity') or {}).get('state') == 'context_available':
                accept('context_shadow_v1', x.get('gradeProcessId') or case, x.get('direction', 'unknown'), dict(source_at_ms=x['eventAtMs'], known_at_ms=at, basis='same_source_fresh_context_at_local_admission', **context_strata_facts(x, cutoff)), expires=min(x['expiresAtMs'], at+15001))
    if intake and exists(c, PREFIX + 'pressure_windows'):
        for source, end, known, raw in c.execute('SELECT source,end_ms,known_at_ms,payload_json FROM contract_trader_context_pressure_windows WHERE window_ms=60000 AND end_ms>=? AND known_at_ms>=? AND known_at_ms<=? ORDER BY known_at_ms,end_ms LIMIT 4', (max(p['start_ms'] + 60000, now - 180000), p['start_ms'], now)).fetchall():
            check()
            b = json.loads(raw)
            f = b['flow']
            key = source + ':' + str(end)
            direction = 'bullish' if f['buy_btc'] > f['sell_btc'] else 'bearish' if f['sell_btc'] > f['buy_btc'] else 'unknown'
            facts = dict(source_at_ms=end, known_at_ms=known, basis='closed_UTC60s_real_execution', **baseline_strata_facts(f, source, end, known))
            policies = closed_policies(b)
            observed_signal = c.execute("SELECT 1 FROM contract_trader_context_research_admissions WHERE policy='source_universe_v1' AND status='source_admitted' AND admitted_at_ms>? AND admitted_at_ms<=? LIMIT 1", (now - HORIZON, now)).fetchone() or any(row[2]=='source_admitted' for row in universe)
            if not observed_signal:
                policies += ['no_signal_closed60_v1']
            for pol in policies:
                accept(pol, key, direction, facts)
    if intake and exists(c, 'contract_behavior_anchors'):
        for pid, phase, direction, at, source_at, raw in c.execute("SELECT process_id,behavior,direction,anchor_at_ms,source_at_ms,features_json FROM contract_behavior_anchors WHERE phase='control' AND behavior IN ('large_volume_baseline','volume_momentum_baseline') AND anchor_at_ms>=? AND anchor_at_ms<=? ORDER BY anchor_at_ms,process_id LIMIT 16", (max(p['start_ms'], now - 10000), now)).fetchall():
            accept('legacy_' + phase, pid, direction, dict(source_at_ms=source_at, known_at_ms=at, basis='existing_rolling_rule_unchanged', behavior_type='baseline'))
    return universe, candidates


def tick(c, now, budget_ms=1000, *, capacity=None, observation=None):
    """One bounded research transaction. Failed/cancelled work commits nothing."""
    began = time.monotonic()
    total_deadline = deadline = began + budget_ms / 1000
    writer_deadline = None
    admission_state = None
    phase,phase_started='begin_read',began
    if observation is not None:
        observation.update(committed=False,stages=[])
    def mark(name):
        nonlocal phase,phase_started
        clock=time.monotonic()
        if observation is not None:
            if len(observation['stages'])<20:
                observation['stages'].append({'stage':phase,'elapsedMs':round((clock-phase_started)*1000,1)})
            if name=='post_commit':observation['committed']=True
        phase,phase_started=name,clock
    def record():
        if observation is not None:
            try:
                clock=time.monotonic()
                observation.update(stage=phase,elapsedMs=round((clock-began)*1000,1),
                    stageElapsedMs=round((clock-phase_started)*1000,1),remainingTotalMs=round((total_deadline-clock)*1000,1),
                    remainingWriterMs=round((writer_deadline-clock)*1000,1) if writer_deadline is not None else None)
            except Exception:
                pass  # Observation failure cannot change a durable result.
    c.set_progress_handler(lambda: int(time.monotonic() >= deadline), 2000)
    def check():
        if time.monotonic() >= deadline:
            raise TimeoutError('research_work_budget_exceeded')
    def actual_clock():
        return now + int((time.monotonic()-began)*1000)
    try:
        if capacity is not None:capacity.check_connection(c)
        c.execute('BEGIN')
        mark('capacity_read')
        read = capacity.read_view(c) if capacity is not None else None
        mark('protocol')
        p = protocol(c)
        # Copy original sampler data before taking any writer lock. All CPU path
        # evaluation uses this finite local copy; original sampler is never queried
        # inside the research write transaction.
        mark('load_prices')
        sample = load_prices(c, now - 2 * 3600000, now)
        prior = observed_volatility(sample, now)
        if capacity is None:
            # Exact same-snapshot path for isolated/non-WAL callers. Production
            # supplies an explicit capacity owner with guarded commit/abort.
            c.set_authorizer(research_write_authorizer)
            validate_research_write_schema(c)
            unchanged_physical = namespace_capacity_bytes(c, research_only=False)
            physical = unchanged_physical + namespace_capacity_bytes(c, research_only=True)
            intake = physical < 242 * 1024 * 1024 and now < p['end_ms']
        else:
            physical = read.upper_bytes
            intake = read.intake_available and now < p['end_ms']
        mark('candidate_prepare')
        prepared_universe, prepared_candidates = prepare_candidate_work(c, p, now, intake, check)
        mark('path_prepare')
        prepared_updates, prepared_miss = prepare_path_work(c, now, p, sample, check, actual_clock)
        last = c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health WHERE id=1').fetchone()[0]
        if observation is not None:observation['previousHealthTickMs']=last
        mark('admission_prepare')
        prepared_facts = {}
        admissions = []
        for policy, key, direction, facts, expires in prepared_candidates:
            check()
            if actual_clock() >= expires:
                continue
            identity = id(facts)
            if identity not in prepared_facts:
                prepared_facts[identity] = _prepare_admission_facts(dict(facts, prior_vol_usd=prior))
            admissions.append((policy, key, direction, prepared_facts[identity], expires))
        admission_state = _AdmissionState.prepare(c,admissions,now,now+int(budget_ms),check)
        check()
        writer_deadline = deadline = min(deadline, time.monotonic() + .100)
        write = capacity.enter_writer(c,read,trace=mark) if capacity is not None else None
        mark('write_rows')
        c.execute('UPDATE contract_trader_context_research_health SET gaps=gaps+?,last_tick_ms=? WHERE id=1', (int(now - last > 10000 and now < p['end_ms']+HORIZON+5000), now))
        # Only an exact observation can produce an actual overflow count.
        if physical >= 242 * 1024 * 1024 and (read is None or read.exact_snapshot):
            c.execute('UPDATE contract_trader_context_research_health SET overflow=overflow+1 WHERE id=1')
        admission_state.activate(c)
        commit_expiries = []
        measurement_cache = []  # Filled only by an actual new accepted insert.
        def accept(policy, key, direction, facts, expires):
            check()
            if not admission_state.contains(c,policy,key):
                admission_at = actual_clock()
                if admission_at >= expires:
                    return
                _admit_prepared(c, policy, key, direction, admission_at, facts, p, measurement_cache, admission_state)
                commit_expiries.append(expires)
        for identity, direction, status, encoded in prepared_universe:
            check()
            c.execute('INSERT OR IGNORE INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
                      ('source_universe_v1', identity, direction, actual_clock(), status, encoded))
        for policy, key, direction, facts, expires in admissions:
            if actual_clock() < expires:
                accept(policy, key, direction, facts, expires)
        # CPU evaluation and JSON encoding completed before the first write.
        for pol, key, delay, horizon, status, encoded in prepared_updates:
            check()
            if horizon == 900:
                c.execute("UPDATE contract_trader_context_research_paper SET status=?,payload_json=? WHERE policy=? AND candidate_key=? AND delay_ms=? AND status='pending'", (status, encoded, pol, key, delay))
            else:
                c.execute("UPDATE contract_trader_context_research_paper_horizons SET status=?,payload_json=? WHERE policy=? AND candidate_key=? AND delay_ms=? AND horizon_sec=? AND status='pending'", (status, encoded, pol, key, delay, horizon))
        if prepared_miss is not None:
            c.execute('INSERT INTO contract_trader_context_research_misses VALUES(?,?,?)', prepared_miss)
        # No pending or denominator pruning. Entire protocol is bounded to28 days;
        # mature research rows can expire after90 days, never before that.
        c.execute("DELETE FROM contract_trader_context_research_paper_horizons WHERE rowid IN (SELECT h.rowid FROM contract_trader_context_research_paper_horizons h WHERE h.horizon_end_ms<? AND h.status!='pending' AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper p WHERE p.policy=h.policy AND p.candidate_key=h.candidate_key AND p.status='pending') AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper_horizons q WHERE q.policy=h.policy AND q.candidate_key=h.candidate_key AND q.status='pending') LIMIT 256)", (now-90*DAY,))
        c.execute("DELETE FROM contract_trader_context_research_paper WHERE rowid IN (SELECT p.rowid FROM contract_trader_context_research_paper p WHERE p.clock_ms+?<? AND p.status!='pending' AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper q WHERE q.policy=p.policy AND q.candidate_key=p.candidate_key AND q.status='pending') AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper_horizons h WHERE h.policy=p.policy AND h.candidate_key=p.candidate_key) LIMIT 256)", (HORIZON, now-90*DAY))
        c.execute("DELETE FROM contract_trader_context_research_admissions WHERE rowid IN (SELECT a.rowid FROM contract_trader_context_research_admissions a WHERE admitted_at_ms<? AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper p WHERE p.policy=a.policy AND p.candidate_key=a.candidate_key) AND NOT EXISTS(SELECT 1 FROM contract_trader_context_research_paper_horizons h WHERE h.policy=a.policy AND h.candidate_key=a.candidate_key) LIMIT 256)", (now - 90 * DAY,))
        c.execute('DELETE FROM contract_trader_context_research_misses WHERE window_start_ms IN (SELECT window_start_ms FROM contract_trader_context_research_misses WHERE window_start_ms+?<? LIMIT 256)', (HORIZON, now-90*DAY))
        check()
        c.execute('UPDATE contract_trader_context_research_health SET last_work_ms=? WHERE id=1', (int((time.monotonic() - began) * 1000),))
        def commit_check():
            check()
            if commit_expiries and actual_clock() >= min(commit_expiries):
                raise ValueError('research_prepared_input_expired')
        if capacity is None:
            mark('final_capacity')
            physical = unchanged_physical + namespace_capacity_bytes(c, research_only=True)
            if physical > 250 * 1024 * 1024:
                raise ValueError('research_namespace_physical_budget_exceeded')
            mark('commit_validation');commit_check();mark('commit')
            c.commit()
            mark('post_commit')
        else:
            capacity.commit(c,write,before_commit=commit_check,trace=mark)
        record()
    except BaseException:
        record()
        try:
            capacity.abort(c) if capacity is not None else c.rollback()
        except Exception:
            pass  # Preserve the original cancellation/failure.
        raise
    finally:
        if admission_state is not None:
            admission_state.discard()
        # Cleanup is not allowed to relabel an already committed transaction.
        cleanups=() if capacity is not None and (capacity.identity_lost or capacity.connection_unusable) else (lambda:c.set_authorizer(None),lambda:c.set_progress_handler(None,0))
        for cleanup in cleanups:
            try:
                cleanup()
            except Exception:
                pass


def has_pending_paper(c):
    return c.execute("SELECT 1 FROM contract_trader_context_research_paper WHERE status='pending' UNION ALL SELECT 1 FROM contract_trader_context_research_paper_horizons WHERE status='pending' LIMIT 1").fetchone() is not None


def worker_failure_class(error):
    """Fixed public codes only; exception text can contain private diagnostics."""
    if error is None:
        return 'none'
    if isinstance(error,CapacityPreparationChanged):
        return 'transient_database_busy'
    code = getattr(error, 'sqlite_errorcode', None)
    if isinstance(error, sqlite3.Error) and type(code) is int and (code & 255) in (sqlite3.SQLITE_BUSY, sqlite3.SQLITE_LOCKED):
        return 'transient_database_busy'
    if isinstance(error, TimeoutError) or code == sqlite3.SQLITE_INTERRUPT:
        return 'budget_unavailable'
    return 'research_input_or_database_unavailable'


def worker_failure_details(error,observation):
    """Only fixed classes, numeric codes and internal phase facts are public."""
    code=getattr(error,'sqlite_errorcode',None)
    code=code if isinstance(error,sqlite3.Error) and type(code) is int and 0<=code<=0x7fffffff else None
    primary=code&255 if code is not None else None
    reason='other_unavailable'
    if isinstance(error,CapacityPreparationChanged):
        reason='preparation_changed_'+error.when
    elif primary==sqlite3.SQLITE_BUSY:reason='sqlite_busy'
    elif primary==sqlite3.SQLITE_LOCKED:reason='sqlite_locked'
    elif primary==sqlite3.SQLITE_INTERRUPT or isinstance(error,TimeoutError):reason='budget_unavailable'
    result={'reason':reason,'sqlitePrimaryCode':primary,'sqliteExtendedCode':code}
    result.update({key:observation[key] for key in ('stage','elapsedMs','stageElapsedMs','remainingTotalMs',
        'remainingWriterMs','previousHealthTickMs','committed','stages','attemptStartedAtMs','refreshElapsedMs') if key in observation})
    return result


def worker_sleep_seconds(error, elapsed, pending):
    if elapsed > HORIZON+5000 and not pending:
        return 300
    return 1 if worker_failure_class(error) == 'transient_database_busy' else 5


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['worker', 'report'])
    parser.add_argument('--db', required=True, type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--once', action='store_true')
    args = parser.parse_args()
    if not args.db.is_file() or args.db.is_symlink():
        raise SystemExit('existing regular database required')
    uri = args.db.resolve().as_uri() + ('?mode=ro' if args.mode == 'report' else '?mode=rw')
    capacity = None if args.mode == 'report' else CapacityBaseline(args.db.resolve(), identity_loss_handler=terminate_identity_lost,
                                                                 connection_failure_handler=terminate_connection_unusable)
    connection = closing(sqlite3.connect(uri, uri=True, timeout=.005)) if capacity is None else capacity.connect()
    with connection as c:
        if args.mode == 'report':
            c.execute('PRAGMA query_only=ON')
            c.execute('BEGIN')
            result = report(c, int(time.time() * 1000))
            encoded = json.dumps(result, ensure_ascii=False, indent=2, allow_nan=False)
            if args.output:
                args.output.mkdir(parents=True, exist_ok=False)
                (args.output / 'report.json').write_text(encoded, encoding='utf-8')
                with (args.output / 'paper.csv').open('w', encoding='utf-8-sig', newline='') as f:
                    rows = result['paper']
                    if rows:
                        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
                        writer.writeheader()
                        writer.writerows(rows)
                allowed = []
                for pol, key, direction, at, status, raw, paper_status, paper_raw in c.execute('SELECT a.*,p.status,p.payload_json FROM contract_trader_context_research_admissions a LEFT JOIN contract_trader_context_research_paper p ON p.policy=a.policy AND p.candidate_key=a.candidate_key AND p.delay_ms=2000 WHERE a.admitted_at_ms<=? ORDER BY admitted_at_ms,a.policy,a.candidate_key LIMIT 500001', (result['as_of_ms'],)):
                    if len(allowed) >= 500000:
                        raise ValueError('case_export_bounded_limit')
                    facts = json.loads(raw)
                    outcome = json.loads(paper_raw) if paper_raw else {}
                    if paper_status is not None and (not isinstance(outcome.get('evaluated_at_ms'), int) or outcome['evaluated_at_ms'] > result['as_of_ms']):
                        paper_status, outcome = 'pending', {}
                    allowed.append(dict(policy=pol, candidate_key=key, direction=direction,
                        admitted_at_ms=at, status=status, source_at_ms=facts.get('source_at_ms'),
                        known_at_ms=facts.get('known_at_ms'), basis=facts.get('basis'),
                        reason_codes=';'.join(facts.get('reason_codes', [])),
                        paper_2s_status=paper_status, mfe_usd=outcome.get('mfe_usd') if paper_status == 'complete' else None,
                        mae_usd=outcome.get('mae_usd') if paper_status == 'complete' else None,
                        observed_first_touch=outcome.get('first_touch') if paper_status == 'complete' else None))
                with (args.output / 'cases.csv').open('w', encoding='utf-8-sig', newline='') as f:
                    if allowed:
                        writer = csv.DictWriter(f, fieldnames=list(allowed[0]))
                        writer.writeheader()
                        writer.writerows(allowed)
                text = '# BTC 交易上下文前向观察报告\n\n'
                text += '当前状态：尚未验证。真实回执与模拟时钟分开统计；费用和可执行价格缺失，不计算利润。\n\n'
                text += f"真实消息 {result['actual_receipts']['messages']} 条，独立案例 {result['actual_receipts']['independent_cases']} 个。\n\n"
                text += '固定观察期至少28个自然日，前14日开发、后14日留出，边界隔离15分钟；每天每规则先到先用最多6例，同向间隔15分钟。\n\n'
                text += '组件移除仅为观察性诊断，不能证明生产策略因果增益；未覆盖的时间不能判断没有漏报。详细分母、缺失、预算拒绝和日块区间见 JSON/CSV。\n'
                (args.output / 'report.md').write_text(text, encoding='utf-8')
                from trader_context_report_exports import write_horizon_exports
                write_horizon_exports(result, args.output)
                (args.output / 'manifest.json').write_text(json.dumps({p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in args.output.iterdir() if p.is_file()}, sort_keys=True), encoding='utf-8')
            else:
                print(encoded)
            return
        with capacity:
            run_worker(c,args,capacity)


def terminate_identity_lost():
    """Do not roll back, checkpoint or gracefully close an orphan connection."""
    try:
        print(json.dumps({'researchFatal':'sqlite_connection_identity_lost',
                          'unknownCommitState':True,'executionEnabled':False}),flush=True)
    finally:
        os._exit(74)


def terminate_connection_unusable():
    """A failed restoration cannot become another attempt on the same handle."""
    try:
        print(json.dumps({'researchFatal':'sqlite_connection_restore_failed',
                          'executionEnabled':False}),flush=True)
    finally:
        os._exit(75)


def run_worker(c,args,capacity):
    print(json.dumps({'researchWorkerScheduleVersion':'wal_capacity_v1',
                      'scheduleStartedAtMs':int(time.time()*1000),
                      'busyDelaySec':1,'normalDelaySec':5,
                      'capacityRefreshAttemptBudgetMs':5000}), flush=True)
    initialized=False
    while True:
        failure = None
        elapsed,pending=0,True  # Unknown housekeeping cannot select the idle delay.
        observation={'attemptStartedAtMs':time.time_ns()//1000000,'committed':False,'stage':'tick','stages':[]}
        try:
            if not initialized:
                observation['stage']='initialize'
                initialize_worker(c,int(time.time()*1000))
                initialized=True
            if capacity.needs_refresh:
                began=time.monotonic()
                observation['stage']='refresh'
                try:
                    capacity.refresh(began+5)
                finally:
                    elapsed=round((time.monotonic()-began)*1000,1)
                    observation.update(refreshElapsedMs=elapsed,elapsedMs=elapsed,stageElapsedMs=elapsed,
                                       remainingTotalMs=round(5000-elapsed,1),remainingWriterMs=None)
                print(json.dumps({'capacityBaselineRefreshed':True,
                                  'elapsedMs':round((time.monotonic()-began)*1000,1)}),flush=True)
            # Refresh is a separately measured read-only phase, never a tick
            # success. Admission clocks begin only after that phase completes.
            tick(c,int(time.time()*1000),capacity=capacity,observation=observation)
            observation['stage']='housekeeping'
            capacity.check_connection(c)
            elapsed=int(time.time()*1000)-protocol(c)['end_ms']
            pending=has_pending_paper(c)
            if elapsed>=90*DAY+HORIZON+5000 and not pending and not c.execute('SELECT 1 FROM contract_trader_context_research_admissions LIMIT 1').fetchone():
                print('research_retention_complete_no_strategy_promotion',flush=True)
                return
        except (CapacityIdentityLost,CapacityConnectionUnusable):
            raise
        except (sqlite3.Error,TimeoutError,ValueError,OSError) as error:
            if observation['stage']=='initialize' and worker_failure_class(error) not in ('transient_database_busy','budget_unavailable'):
                raise
            failure=error
            pending=True  # Includes a failed final retention query after pending=False.
            if isinstance(error,CapacityUnavailable) and not isinstance(error,CapacityPreparationChanged):
                capacity.close()
            print('research_tick_unavailable_no_delivery_effect',flush=True)
            print('research_failure_class='+worker_failure_class(error),flush=True)
            print(json.dumps({'researchFailureDetail':worker_failure_details(error,observation),
                              'atMs':time.time_ns()//1000000},sort_keys=True),flush=True)
        if args.once:
            return
        time.sleep(worker_sleep_seconds(failure,elapsed,pending))


if __name__ == '__main__':
    main()

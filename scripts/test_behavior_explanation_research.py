"""Synthetic-only counterexamples for bounded H1/H2 research; no natural DB."""
from __future__ import annotations

import copy
from contextlib import closing
import hashlib
import importlib
import json
from pathlib import Path
import re
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

try:
    research = importlib.import_module('behavior_explanation_research')
except ModuleNotFoundError:
    research = None

T = 1_800_057_600_000  # UTC midnight; synthetic
DAY = 86_400_000
REF = 'monitor_btc_composite_mid'


def explanation(at, source='source', hypothesis='H1'):
    return dict(schemaVersion='cwm_behavior_explanation_v1', evidenceScope='latest_frozen_source_window',
        sourceEventId=source, sourceKnownAtMs=at-1000, evidenceCutoffMs=at-500,
        windowStartMs=at-67000, windowEndMs=at-7000, availability='available',
        sourceQuality=True, sourceAdmitted=True, sourcePriceAccepted=True, sourceQualified=True,
        processPriceBasis=REF, processEvidenceScope='existing_process_summary',support=[],conflicts=[],missing=[],
        timing=dict(confirmationDelayMs=None,priceChangeUsd=None,priceChangeBps=None,
            priceBasis=REF,returnConvention='simple_bps',reasonCodes=['confirmation_anchor_pending']),
        processConfirmed=True, sameVenueAcceptanceProven=False, validationStatus='unvalidated',
        hypotheses=[dict(id=h, side=s if h==hypothesis else 'unknown',
            sourceState='established' if h==hypothesis else 'missing', priceState='unknown',
            quantityBasis=('q' if h=='H1' else 'nq') if h==hypothesis else 'unknown',
            priceBasis='unknown', returnConvention='unknown',alignedResponseBps=None,
            persistence=dict(observedBins=6,expectedBins=6,alignedBinFraction=1.,netParticipation=.5)
                if h=='H1' and h==hypothesis else None,
            passive=dict(quantityBasis='nq',matchedNormalNotionalUsd=1000000.,
                replenishedNormalNotionalUsd=250000.,independentBins=3,activityCoverage=1.,
                pairedSideNormalNotionalUsd=None,pairedTotalNormalNotionalUsd=None,coveredDurationMs=None)
                if h=='H2' and h==hypothesis else None,
            support=[], conflicts=[], missing=[], alternatives=[])
            for h,s in [('H1','active_buy'),('H2','passive_bid')]])


def case(at, key='exec', source='source', hypothesis='H1'):
    # Full typed envelope; these perturbed cases are synthetic Python test data.
    fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
    result=copy.deepcopy(next(r['context'] for r in fixture['cases'] if r['id']==hypothesis+'_confirmed'))
    partial=dict(caseId=key, executionProcessId=key, gradeProcessId='grade', sourceEventId=source,
        eventAtMs=at-7001, sourceKnownAtMs=at-1000, expiresAtMs=at+60000,
        behavior='persistent_buy_pressure', behaviorStage='confirmed', direction='bullish',
        behaviorExplanation=explanation(at, source,hypothesis), confluence=dict(sources=[dict(status='available',
            venue='binance', market='perp', windowStartAtMs=at-67000, windowEndAtMs=at-7000,
            sourceAtMs=at-7000, knownAtMs=at-1000, activityCoverage=1,
            netNotionalUsd=1)]))
    partial['confluence']={**result['confluence'],**partial['confluence']}
    result.update(partial)
    return result


def outcome(at, key='grade', phase='delivered', success=True):
    return dict(processId=key, phase=phase, behaviorVersion='cwm_behavior_process_v1' if phase!='control'
        else 'cwm_execution_process_v2', evaluationVersion='cwm_observation_path_v2', horizonSec=900,
        sourceAtMs=at-7001, anchorAtMs=at, evaluatedAtMs=at+905000, status='complete',
        behavior='persistent_buy_pressure' if phase!='control' else 'volume_momentum_baseline',
        direction='bullish', referenceSource=REF, quoteCurrency='mixed_usd_usdt', referencePrice=100000.,
        referenceSourceTsMs=at-1000, coverage=1., maxGapMs=2500, oneSided500=True,
        directionalApplicable=True, signedReturnBps=60. if success else -60.,
        directionalMfe=600. if success else 0., directionalMae=0. if success else 600.,
        observedFirstTouch='up' if success else 'down', observedFirstTouchAfterMs=2500,
        features=dict(volumeBtc=700., precedingMoveBps=6., asOfMs=at-1000, lookbackSec=60))


def receipt(at, c):
    return dict(platform='discord', messageId='123456789012345678', channelId='223456789012345678',
        routeKey='synthetic', caseId=c['caseId'], executionProcessId=c['caseId'],
        caseIdentityVersion='cwm_execution_process_v2', gradeProcessId=c['gradeProcessId'],
        sourceEventId=c['sourceEventId'], sourceEventAtMs=c['eventAtMs'], ruleVersion='trader_context_v1',
        deliveryRuleVersion='synthetic', stage='confirmed', associationStatus='context_attached_at_send',
        direction='bullish',directionBasis='used_context_direction',
        sendStartedAtMs=at-100, contextAsOfMs=at-500, deliveryAckAtMs=at, contextAtDelivery=c,
        messageEmbeds=[], referencePrice=dict(status='unavailable', value=None,unit='USD',source='',
            sourceAtMs=None,receivedAtMs=None,reasonCodes=['synthetic_missing']))


def phase_rows(o, source='source', message='123456789012345678'):
    sql = dict(process_id=o['processId'], phase=o['phase'], behavior_version=o['behaviorVersion'],
        evaluation_version=o['evaluationVersion'], horizon_sec=900, anchor_at_ms=o['anchorAtMs'],
        status=o['status'], payload_json=json.dumps(o))
    a = dict(process_id=o['processId'], phase=o['phase'], behavior_version=o['behaviorVersion'],
        source_event_id=source, source_at_ms=o['sourceAtMs'], anchor_at_ms=o['anchorAtMs'],
        behavior=o['behavior'], direction=o['direction'], features_json=json.dumps(o['features']),
        reference_price=o['referencePrice'], reference_source_ts_ms=o['referenceSourceTsMs'], message_id=message)
    return sql, a


def delivered_bundle(at=T+1800000, hypothesis='H1'):
    c=case(at,hypothesis=hypothesis); r=receipt(at,c); s,a=phase_rows(outcome(at))
    co,ca=phase_rows(outcome(at-1800000, 'control', 'control', False), source='control-source', message=None)
    t=dict(platform='discord', message_id=r['messageId'], case_id=c['caseId'], source_event_id=c['sourceEventId'],
        rule_version='trader_context_v1', delivery_ack_at_ms=at, payload_json=json.dumps(r))
    return dict(readStartedAtMs=at+DAY, readCompletedAtMs=at+DAY+1, tables={
        'contract_behavior_phase_outcomes':[s,co], 'contract_behavior_anchors':[a,ca],
        'contract_trader_context_anchors':[t]})


def baseline(at):
    end=(at-5000)//60000*60000
    flow=dict(source='binance_perp_execution', venue='binance', market='perp',
        start_ms=end-60000,end_ms=end,known_at_ms=at-500,buy_btc=500.,sell_btc=200.,
        buy_usd=50000000.,sell_usd=20000000.,coverage=1.)
    return dict(source=flow['source'], window_ms=60000,end_ms=flow['end_ms'],known_at_ms=flow['known_at_ms'],
        payload_json=json.dumps(dict(flow=flow,
        start=dict(source=REF,source_at_ms=end-60000,received_at_ms=end-60000,price=99940.),
        end=dict(source=REF,source_at_ms=end,received_at_ms=end,price=100000.))))


def prices(at, positive=True):
    return [dict(reference_source=REF, source_ts_ms=at+i, received_at_ms=at+i,
        price=100000. if i<=0 else 100600. if positive else 99400.)
        for i in range(-2500,902500,2500)]


def memory_bundle(at=T+5407000, forward=False):
    c=case(at); b=baseline(at-1800000)
    tables={'contract_trader_context_pressure_windows':[b,baseline(at)],
        'tof_alert_price_observations':prices(at-1800000,False)+prices(at,True)}
    row=dict(case_id=c['caseId'],source_event_id=c['sourceEventId'],observed_at_ms=at,
        transition_key='synthetic',payload_json=json.dumps(c),evidence_cutoff_ms=at-500)
    if forward:
        tables['contract_trader_context_current']=[row]
        # Controls were actually first read 30 minutes earlier, not backdated from the later frame.
        first=dict(readStartedAtMs=at-1800100,readCompletedAtMs=at-1800000,
            tables={'contract_trader_context_pressure_windows':[b],
                'tof_alert_price_observations':prices(at-1800000,False)[:2]})
        second=dict(readStartedAtMs=at-100,readCompletedAtMs=at,tables={
            k:v for k,v in tables.items() if k!='tof_alert_price_observations'})
        second['tables']['tof_alert_price_observations']=prices(at,True)[:2]
        later=dict(readStartedAtMs=at+905000,readCompletedAtMs=at+905100,
            tables={'tof_alert_price_observations':tables['tof_alert_price_observations']})
        return [first,second,later]
    tables['contract_trader_context_snapshots']=[row]
    return [dict(readStartedAtMs=at+905000,readCompletedAtMs=at+905100,tables=tables)]


def protocol():
    return dict(protocolVersion='behavior_explanation_protocol_v1', startMs=T-1000, splitMs=T+14*DAY,
        endMs=T-1000+28*DAY, purgeMs=900000, freezeAtMs=T-2000,
        primaryBaseline='volume_momentum_baseline', hypotheses=['H1','H2'], familySize=2,
        bootstrapSeed=20261026, bootstrapSamples=2000, minimumIndependentDays=7,
        explanationVersion='cwm_behavior_explanation_v1', prospectiveProof='local_attestation_only',
        signalVersion='cwm_behavior_process_v1', controlVersion='cwm_execution_process_v2',
        evaluationVersion='cwm_observation_path_v2')


def create_synthetic_db(path, tables=None):
    """Use the real local Rust SQL schema, including its keys and indexes."""
    root=Path(__file__).resolve().parents[1]
    with closing(sqlite3.connect(path)) as c:
        for name in ('src/storage/trader_context_repo.rs','src/contract_whale_monitor/behavior_evaluation.rs'):
            text=(root/name).read_text(encoding='utf8')
            schema=re.search(r'(?:pub )?const SCHEMA: &str = r#"(.*?)"#;',text,re.S).group(1)
            c.executescript(schema)
        text=(root/'src/toxicity/tof_alert_outcome.rs').read_text(encoding='utf8')
        sql=re.search(r'CREATE TABLE IF NOT EXISTS tof_alert_price_observations\s*\(.*?\);',text,re.S).group(0)
        c.execute(sql)
        for table,rows in (tables or {}).items():
            cols={x[1] for x in c.execute('PRAGMA table_info('+table+')')}
            for row in rows:
                usable={k:v for k,v in row.items() if k in cols}
                c.execute('INSERT OR REPLACE INTO '+table+'('+','.join(usable)+') VALUES('+','.join('?' for _ in usable)+')',tuple(usable.values()))
        c.commit()


def capture_synthetic_frames(db, root, frames):
    """Only this test fixture advances an injected synthetic clock, never natural data."""
    p=root/'protocol.json';research.freeze_protocol(db,p,T-1000,now_ms=T-2000)
    paths=[]
    # The rolling reader must actually export the control's path before that
    # path ages out; a later old-price backfill cannot silently defeat the window.
    control_at=frames[0]['readCompletedAtMs']
    control_path=dict(readStartedAtMs=control_at+905000,readCompletedAtMs=control_at+905100,
        tables={'tof_alert_price_observations':prices(control_at,False)})
    scheduled=sorted(frames+[control_path],key=lambda f:f['readCompletedAtMs'])
    for i,frame in enumerate(scheduled):
        create_synthetic_db(db,frame['tables'])
        out=root/f'synthetic-capture-{i}.jsonl'
        with patch.object(research,'now_ms',return_value=frame['readCompletedAtMs']):
            status=research.capture(db,p,out,duration_sec=0,max_bytes=1000000)
        if status['status']!='bounded_complete':
            raise AssertionError(status)
        paths.append(out)
    return p,paths


class ExplanationResearchTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(research, 'P1-2 independent research entry point is missing')

    def report(self, bundles, mode='A', asof=T+2*DAY):
        return research.make_report(protocol(), bundles, mode, asof)

    def ablation_report(self, bundles, mode='A', asof=T+2*DAY):
        p=protocol();p.update(protocolVersion='behavior_explanation_protocol_v2',
            componentAblation=getattr(research,'ablation_contract',lambda: {})())
        r=research.make_report(p,bundles,mode,asof)
        self.assertIn('componentAblation',r,'new protocol must deliver the frozen component experiments')
        return r

    def test_final_R2_delete_response_changes_research_rule_not_budget_or_main_results(self):
        for h in ('H1','H2'):
            b=delivered_bundle(hypothesis=h);t=b['tables']['contract_trader_context_anchors'][0]
            a=json.loads(t['payload_json']);e=a['contextAtDelivery']['behaviorExplanation']
            x=next(x for x in e['hypotheses'] if x['id']==h)
            x.update(priceState='weak_or_opposing',priceBasis='binance_perp_last',returnConvention='simple_bps',alignedResponseBps=-1.)
            t['payload_json']=json.dumps(a);before=self.report([b]);after=self.ablation_report([b])
            for field in ('cohortSelection','strata','behaviorStages','stageTransitions'):
                self.assertEqual(before[field],after[field])
            ab=after['componentAblation'];self.assertEqual(len(ab['attempts']),7)
            item=next(z for z in ab['ledger'] if z['hypothesis']==h)
            self.assertIs(item['selectors']['available_core'],False)
            self.assertIs(item['selectors']['without_same_window_response'],True)
            group=next(z for z in ab['groups'] if z['hypothesis']==h)
            variant=next(z for z in group['attempts'] if z['id']=='without_same_window_response')
            self.assertEqual(variant['coreToVariant']['false->true'],1)
            subset=variant['subsets']['only_variant']
            self.assertEqual(subset['selectedSignals'],1)
            self.assertEqual(subset['evaluablePairs'],1)
            self.assertEqual(subset['conditionalPairMeanDifference'],1)
            self.assertNotIn('randomizationP',variant)

    def test_final_R2_unknown_is_not_false_and_all_attempts_remain(self):
        r=self.ablation_report([delivered_bundle()]);ab=r['componentAblation']
        item=next(x for x in ab['ledger'] if x['hypothesis']=='H1')
        self.assertIsNone(item['selectors']['available_core'])
        self.assertIs(item['selectors']['without_same_window_response'],True)
        group=next(x for x in ab['groups'] if x['hypothesis']=='H1')
        attempts={x['id']:x for x in group['attempts']}
        self.assertEqual(attempts['full_reference']['status'],'not_identifiable')
        self.assertEqual(attempts['without_structure_position']['status'],'not_identifiable')
        self.assertEqual(attempts['without_oi_spot_background']['status'],'not_identifiable')
        self.assertEqual(attempts['without_paired_refill']['status'],'not_applicable')
        self.assertEqual(attempts['without_same_window_response']['coreToVariant']['unknown->true'],1)
        self.assertEqual(len({json.dumps(x['denominators'],sort_keys=True) for x in group['attempts']}),1)

    def test_final_R2_known_same_direction_and_false_with_missing_evidence(self):
        for state,response,expected in [('same_direction',1.,True),('weak_or_opposing',-1.,False)]:
            b=delivered_bundle();t=b['tables']['contract_trader_context_anchors'][0];a=json.loads(t['payload_json'])
            h=a['contextAtDelivery']['behaviorExplanation']['hypotheses'][0]
            h.update(priceState=state,alignedResponseBps=response,priceBasis='binance_perp_last',returnConvention='simple_bps')
            t['payload_json']=json.dumps(a);item=self.ablation_report([b])['componentAblation']['ledger'][0]
            self.assertIs(item['selectors']['available_core'],expected)
            h.update(sourceState='not_established',persistence=None,quantityBasis='unknown')
            t['payload_json']=json.dumps(a);item=self.ablation_report([b])['componentAblation']['ledger'][0]
            self.assertIs(item['selectors']['available_core'],None if expected else False)
            self.assertIs(item['selectors']['without_persistence'],expected)

    def test_final_R2_unmatched_pending_and_original_BC_clock_domains_retained(self):
        for mode in ('B','C'):
            bundles=memory_bundle(forward=mode=='C');before=self.report(bundles,mode)
            after=self.ablation_report(bundles,mode)
            self.assertEqual(before['strata'],after['strata'])
            self.assertEqual(before['cohortSelection'],after['cohortSelection'])
            self.assertTrue(all(x['evaluationVersion'].endswith('_'+mode) for x in after['componentAblation']['ledger']))
        b=delivered_bundle();b['tables']['contract_behavior_phase_outcomes']=b['tables']['contract_behavior_phase_outcomes'][:1]
        r=self.ablation_report([b],asof=T+1800001)['componentAblation']
        self.assertEqual(r['denominators']['unmatchedSignals'],1)
        self.assertEqual(r['denominators']['pending'],1)
        self.assertTrue(all(x['controlId'] is None for x in r['ledger']))

    def test_final_R2_missing_persistence_and_fixed_side_gates(self):
        b=delivered_bundle();t=b['tables']['contract_trader_context_anchors'][0]
        a=json.loads(t['payload_json']);e=a['contextAtDelivery']['behaviorExplanation'];h=e['hypotheses'][0]
        h.update(sourceState='not_established',persistence=None,quantityBasis='unknown',
            priceState='same_direction',priceBasis='binance_perp_last',returnConvention='simple_bps',alignedResponseBps=1.)
        t['payload_json']=json.dumps(a);r=self.ablation_report([b]);item=r['componentAblation']['ledger'][0]
        self.assertIsNone(item['evidence']['persistence']);self.assertIs(item['selectors']['without_persistence'],True)
        self.assertEqual(r['strata'][0]['primaryComparisons']['H1']['labelAvailable'],0)
        h['side']='active_sell';t['payload_json']=json.dumps(a)
        item=self.ablation_report([b])['componentAblation']['ledger'][0]
        self.assertTrue(all(x is None for x in item['selectors'].values()))
        self.assertIn('frozen_side_incompatible',item['reasons'])

    def test_final_R2_common_proof_failure_cannot_be_deleted(self):
        for mutation in ('sourceQuality','clock','quantity','window'):
            b=delivered_bundle();t=b['tables']['contract_trader_context_anchors'][0];a=json.loads(t['payload_json'])
            e=a['contextAtDelivery']['behaviorExplanation']
            if mutation=='sourceQuality':e['sourceQuality']=False
            elif mutation=='clock':e['evidenceCutoffMs']=T+99*DAY
            elif mutation=='quantity':e['hypotheses'][0]['quantityBasis']='nq'
            else:e['windowStartMs']+=1
            t['payload_json']=json.dumps(a);r=self.ablation_report([b]);ab=r['componentAblation']
            self.assertEqual(ab['denominators']['selectedSignals'],1)
            self.assertEqual(ab['denominators']['matchedPairs'],1)
            self.assertTrue(all(v is None for x in ab['ledger'] for v in x['selectors'].values()))

    def test_final_R2_rejected_malformed_payload_is_never_reparsed_as_component_evidence(self):
        b=delivered_bundle();t=b['tables']['contract_trader_context_anchors'][0];a=json.loads(t['payload_json'])
        a['contextAtDelivery']['behaviorExplanation']['hypotheses']=None;t['payload_json']=json.dumps(a)
        try:r=self.ablation_report([b])
        except TypeError as error:self.fail('rejected payload must remain unknown, not crash component extraction: '+str(error))
        self.assertTrue(all(v is None for x in r['componentAblation']['ledger'] for v in x['selectors'].values()))

    def test_response_guard_original_DTO_conflicting_summary_keeps_primary_budget(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        for record in fixture['cases']:
            c=copy.deepcopy(record['context']);e=c['behaviorExplanation'];ident=record['id'][:2]
            h=next(h for h in e['hypotheses'] if h['id']==ident);at=e['evidenceCutoffMs']
            reason=research.labels(c,at,research_side=True)[1];direction=research.SIDES[h['side']]
            self.assertTrue(research.component_facts(c,reason,direction)[ident]['commonProven'])
            h.update(alignedResponseBps=-10.,priceState='weak_or_opposing')
            label,reason=research.labels(c,at,research_side=True)
            self.assertIn(ident,label)
            with self.subTest(case=record['id']):
                self.assertFalse(research.component_facts(c,reason,direction)[ident]['commonProven'])
            if not record['id'].endswith('_confirmed'):continue
            ack=at+200;o=outcome(ack,c['gradeProcessId']);o.update(sourceAtMs=c['eventAtMs'],behavior=c['behavior'])
            s,a=phase_rows(o,c['sourceEventId']);co,ca=phase_rows(outcome(ack-1800000,'control','control',False),'control-source',None)
            rc=receipt(ack,c);rc.update(contextAsOfMs=at,sendStartedAtMs=at+100)
            sql=dict(platform='discord',message_id=rc['messageId'],case_id=c['caseId'],source_event_id=c['sourceEventId'],
                rule_version='trader_context_v1',delivery_ack_at_ms=ack,payload_json=json.dumps(rc))
            b=dict(readStartedAtMs=at,readCompletedAtMs=at,tables={'contract_behavior_phase_outcomes':[s,co],
                'contract_behavior_anchors':[a,ca],'contract_trader_context_anchors':[sql]})
            p=protocol();p.update(startMs=at-3600000,splitMs=at+14*DAY,endMs=at+28*DAY,
                protocolVersion='behavior_explanation_protocol_v2',componentAblation=research.ablation_contract())
            r=research.make_report(p,[b],'A',at+2*DAY);ledger=next(x for x in r['componentAblation']['ledger'] if x['hypothesis']==ident)
            self.assertTrue(all(v is None for v in ledger['selectors'].values()))
            self.assertEqual(r['componentAblation']['denominators']['matchedPairs'],1)
            self.assertEqual(r['strata'][0]['primaryComparisons'][ident]['labelAvailable'],1)

    def test_response_guard_matching_available_proof_cannot_be_corrupted_to_bypass_check(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        original=fixture['cases'][0]['context']
        for mutation in ('returnConvention','priceEligibility','future','endpoint','coverage','outer_value','outer_unit','nonfinite','fence','legacy_conflict'):
            c=copy.deepcopy(original);e=c['behaviorExplanation'];s=c['confluence']['sources'][0];p=s['pricePath']
            if mutation=='returnConvention':p['returnConvention']='log_bps'
            elif mutation=='priceEligibility':p['priceEligibility']='normal_quantity_positive_only'
            elif mutation=='future':p['responseBps']['receivedAtMs']=e['evidenceCutoffMs']+1
            elif mutation=='endpoint':p['end']['price']+=100
            elif mutation=='coverage':p['nativeSlotCoverage']=.94
            elif mutation=='outer_value':s['priceResponseBps']['value']=-10
            elif mutation=='outer_unit':s['priceResponseBps']['unit']='USD'
            elif mutation=='nonfinite':p['responseBps']['value']=float('nan')
            elif mutation=='fence':p['end']['activationFenceMs']=p['end']['sampleCommitWitnessAtMs']
            else:s['pricePath']=None;s['priceResponseBps']['value']=-10
            reason=research.labels(c,e['evidenceCutoffMs'],research_side=True)[1]
            with self.subTest(mutation=mutation):
                self.assertFalse(research.component_facts(c,reason,'bullish')['H1']['commonProven'])

    def test_response_guard_absent_unrelated_or_unavailable_background_cannot_replace_summary(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        for mutation in ('absent','venue','window','known','unavailable'):
            c=copy.deepcopy(fixture['cases'][0]['context']);e=c['behaviorExplanation'];h=e['hypotheses'][0]
            h.update(alignedResponseBps=-10.,priceState='weak_or_opposing');s=c['confluence']['sources'][0]
            if mutation=='absent':c['confluence']['sources']=[]
            elif mutation=='venue':s['venue']='okx'
            elif mutation=='window':s['windowStartAtMs']-=1000
            elif mutation=='known':s['knownAtMs']+=1
            else:
                for m in (s['priceResponseBps'],s['pricePath']['responseBps']):m.update(status='unavailable',value=None)
            reason=research.labels(c,e['evidenceCutoffMs'],research_side=True)[1];f=research.component_facts(c,reason,'bullish')['H1']
            self.assertTrue(f['commonProven'],mutation);self.assertIs(f['evidence']['same_window_response'],False)

    def test_response_guard_legacy_path_metadata_sell_side_and_original_tolerances(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        for ident in ('H1','H2'):
            original=next(x['context'] for x in fixture['cases'] if x['id']==ident+'_confirmed')
            for mutation in ('legacy_metric','legacy_metadata','sell_side','aligned_negative','tolerance','summary_unknown'):
                c=copy.deepcopy(original);e=c['behaviorExplanation'];h=next(h for h in e['hypotheses'] if h['id']==ident)
                s=c['confluence']['sources'][0];p=s['pricePath'];direction='bullish'
                if mutation=='legacy_metric':s['pricePath']=None
                elif mutation=='legacy_metadata':p.pop('returnConvention');p.pop('priceEligibility')
                elif mutation=='sell_side':
                    h.update(side='active_sell' if ident=='H1' else 'passive_ask',alignedResponseBps=-10.,priceState='weak_or_opposing');direction='bearish'
                elif mutation=='aligned_negative':
                    h.update(alignedResponseBps=-10.,priceState='weak_or_opposing');p['end']['price']=p['start']['price']*.999
                    p['responseBps']['value']=-10.;s['priceResponseBps']['value']=-10.
                elif mutation=='tolerance':h['alignedResponseBps']+=.5e-8;p['nativeSlotCoverage']-=.5e-9
                else:h.update(alignedResponseBps=None,priceState='unknown',priceBasis='unknown',returnConvention='unknown')
                reason=research.labels(c,e['evidenceCutoffMs'],research_side=True)[1];f=research.component_facts(c,reason,direction)[ident]
                self.assertTrue(f['commonProven'],(ident,mutation))
                if mutation=='summary_unknown':self.assertIsNone(f['evidence']['same_window_response'])

    def test_enum_guard_rejects_JSON_container_types_without_throwing(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        for field in ('direction','id','side','sourceState','priceState','quantityBasis','metric.status'):
            for bad in ([],{}):
                c=copy.deepcopy(fixture['cases'][0]['context']);e=c['behaviorExplanation']
                if field=='direction':c[field]=bad
                elif field=='metric.status':c['firstSeenPrice']['status']=bad
                else:e['hypotheses'][0][field]=bad
                with self.subTest(field=field,type=type(bad).__name__):
                    try:label,reason=research.labels(c,e['evidenceCutoffMs'],research_side=True)
                    except TypeError as error:self.fail('malformed enum must be rejected structurally: '+str(error))
                    self.assertEqual(label,{})

    def test_enum_guard_report_preserves_SQL_identity_and_unknown_candidate(self):
        for mode in ('B','C'):
            for field in ('direction','side','behaviorStage','caseId','metric.status'):
                bundles=memory_bundle(forward=mode=='C');baseline=self.ablation_report(bundles,mode)
                table='contract_trader_context_snapshots' if mode=='B' else 'contract_trader_context_current'
                row=next(r for b in bundles for r in b['tables'].get(table,[]));c=json.loads(row['payload_json'])
                if field=='side':c['behaviorExplanation']['hypotheses'][0]['side']=[]
                elif field=='metric.status':c['firstSeenPrice']['status']={}
                else:c[field]=[]
                row['payload_json']=json.dumps(c)
                with self.subTest(mode=mode,field=field):
                    try:r=self.ablation_report(bundles,mode)
                    except (TypeError,AttributeError) as error:self.fail('malformed case must remain one unknown SQL candidate: '+str(error))
                    self.assertEqual(r['cohortSelection']['selectedSignals'],1)
                    ab=r['componentAblation'];self.assertEqual(ab['denominators']['unknown'],1)
                    self.assertEqual(ab['ledger'][0]['signalId'],baseline['componentAblation']['ledger'][0]['signalId'])
                    self.assertTrue(all(x['signalStatus']=='unknown' for x in ab['ledger']))
                    self.assertTrue(all(v is None for x in ab['ledger'] for v in x['selectors'].values()))

    def test_final_R2_selectors_do_not_depend_on_future_outcome_and_are_reproducible(self):
        b=delivered_bundle();a=self.ablation_report([b])['componentAblation']
        self.assertEqual(a,self.ablation_report([b])['componentAblation'])
        sql=b['tables']['contract_behavior_phase_outcomes'][0];o=json.loads(sql['payload_json'])
        o.update(status='unknown',signedReturnBps=None,observedFirstTouch=None);sql.update(status='unknown',payload_json=json.dumps(o))
        z=self.ablation_report([b])['componentAblation']
        self.assertEqual([x['selectors'] for x in a['ledger']],[x['selectors'] for x in z['ledger']])
        self.assertEqual(z['denominators']['unknown'],1)

    def test_final_R2_new_freeze_binds_all_attempts_and_rejects_modified_registry(self):
        with tempfile.TemporaryDirectory() as td:
            db=Path(td)/'synthetic.db';create_synthetic_db(db);out=research.namespace_root(db)/'new-v2.json'
            p=research.freeze_protocol(db,out,T,now_ms=T-1)
            self.assertEqual(p['protocolVersion'],'behavior_explanation_protocol_v2')
            self.assertEqual(len(p['componentAblation']['attempts']),7)
            p['componentAblation']['attempts'].pop();p['protocolHash']=research.digest({k:v for k,v in p.items() if k!='protocolHash'})
            out.write_bytes(research.canonical(p))
            with self.assertRaisesRegex(ValueError,'incompatible_frozen_protocol'):research.load_protocol(out)

    def test_A_real_frozen_context_and_original_baseline_produce_numbers(self):
        r=self.report([delivered_bundle()]); g=r['strata'][0]
        self.assertEqual(g['denominators']['rawSignals'],1)
        for h in ['H1','H2']:
            x=self.report([delivered_bundle(hypothesis=h)])['strata'][0]['primaryComparisons'][h]
            self.assertEqual(x['matchedPairs'],1)
            self.assertEqual(x['conditional_on_evaluable_pairs']['meanUtcDayDifference'],1.)
        self.assertFalse(r['userDisplayProven']); self.assertFalse(r['promotionAllowed'])

    def test_missing_at_send_cannot_borrow_current_or_later_context(self):
        b=delivered_bundle(); t=b['tables']['contract_trader_context_anchors'][0]
        a=json.loads(t['payload_json']); del a['contextAtDelivery']['behaviorExplanation']
        t['payload_json']=json.dumps(a)
        b['tables']['contract_trader_context_current']=[dict(payload_json=json.dumps(case(T+1800000)))]
        r=self.report([b])['strata'][0]
        self.assertEqual(r['denominators']['rawSignals'],1)
        self.assertEqual(r['associationReasons']['missing_at_send'],1)
        self.assertEqual(r['primaryComparisons']['H1']['labelAvailable'],0)

    def test_A_identity_and_both_ack_clocks_are_strict(self):
        for mutate,reason in [
            (lambda a:a.update(messageId='323456789012345678'),'context_sql_identity_mismatch'),
            (lambda a:a.update(gradeProcessId='exec'),'grade_execution_source_mismatch'),
            (lambda a:a.update(deliveryAckAtMs=a['deliveryAckAtMs']+1),'context_sql_identity_mismatch'),
            (lambda a:a['contextAtDelivery']['behaviorExplanation'].update(sourceEventId='other'),'explanation_identity_mismatch'),
            (lambda a:a['contextAtDelivery']['behaviorExplanation'].update(evidenceCutoffMs=T+1800001),'explanation_clock_invalid')]:
            with self.subTest(reason=reason):
                b=delivered_bundle(); t=b['tables']['contract_trader_context_anchors'][0]
                a=json.loads(t['payload_json']); mutate(a); t['payload_json']=json.dumps(a)
                r=self.report([b])['strata'][0]
                self.assertEqual(r['associationReasons'].get(reason),1)
                self.assertEqual(r['primaryComparisons']['H1']['matchedPairs'],0)

    def test_future_nested_evidence_and_direction_conflict_do_not_supply_labels(self):
        for key,value in [('timing',{'confirmationDelayMs':1,'knownAtMs':T+9999999}),
                          ('hypotheses',[dict(id='H1',side='active_sell',sourceState='established')])]:
            b=delivered_bundle(); t=b['tables']['contract_trader_context_anchors'][0]; a=json.loads(t['payload_json'])
            a['contextAtDelivery']['behaviorExplanation'][key]=value; t['payload_json']=json.dumps(a)
            r=self.report([b])['strata'][0]
            self.assertEqual(r['primaryComparisons']['H1']['matchedPairs'],0)

    def test_unknown_ambiguous_and_pending_are_not_false(self):
        a=outcome(T); b=outcome(T)
        for touch in [None,'unknown','ambiguous']:
            a['observedFirstTouch']=touch
            self.assertIsNone(research.primary_value(a))
        a['status']='pending'; a['observedFirstTouch']='up'
        result=research.pair_statistics([(a,b)],protocol())
        self.assertEqual(result['worstCaseAllMatchedPairDifference'],[-1.,0.])
        self.assertIsNone(result['conditional_on_evaluable_pairs']['meanUtcDayDifference'])

    def test_worst_bounds_are_not_subtraction_of_lower_rates(self):
        a=outcome(T); b=outcome(T); b['status']='unknown'
        result=research.pair_statistics([(a,b)],protocol())
        self.assertEqual(result['worstCaseAllMatchedPairDifference'],[0.,1.])

    def test_required_explanation_evidence_cannot_be_forged_by_schema_label(self):
        for hypothesis in ('H1','H2'):
            for field in ('sourceAdmitted','sourceQuality','processPriceBasis','processEvidenceScope','timing'):
                with self.subTest(hypothesis=hypothesis,field=field):
                    c=case(T+1800000,hypothesis=hypothesis); del c['behaviorExplanation'][field]
                    self.assertEqual(research.labels(c,T+1800000)[0],{})
            c=case(T+1800000,hypothesis=hypothesis); h=c['behaviorExplanation']['hypotheses'][0 if hypothesis=='H1' else 1]
            h['quantityBasis']='normal_notional_usd'
            self.assertEqual(research.labels(c,T+1800000)[0],{})
            c=case(T+1800000,hypothesis=hypothesis); h=c['behaviorExplanation']['hypotheses'][0 if hypothesis=='H1' else 1]
            h['persistence' if hypothesis=='H1' else 'passive']=None
            self.assertEqual(research.labels(c,T+1800000)[0],{})

    def test_exact_source_window_and_unconfirmed_parent_cannot_be_strengthened(self):
        c=case(T+1800000);c['behaviorExplanation']['windowEndMs']-=1
        self.assertEqual(research.labels(c,T+1800000)[0],{})
        c=case(T+1800000);c['behaviorStage']='forming';c['direction']='unknown'
        c['behaviorExplanation']['processConfirmed']=False
        self.assertEqual(research.labels(c,T+1800000)[0],{})

    def test_pending_and_all_phase_exclusion_remain_in_full_denominators(self):
        at=T+1800000; b=delivered_bundle(at)
        g=self.report([b],asof=at+100)['strata'][0]
        self.assertEqual(g['denominators']['rawSignals'],1)
        self.assertEqual(g['denominators']['selectedStates']['pending'],1)
        # A suppressed/detected phase must exclude its overlapping control,
        # while it must never enter the delivered candidate budget itself.
        detected=outcome(T-500,'other','detected');s,a=phase_rows(detected)
        b['tables']['contract_behavior_phase_outcomes'].append(s);b['tables']['contract_behavior_anchors'].append(a)
        g=self.report([b])['strata'][0]
        self.assertEqual(g['denominators']['rawSignals'],1)
        self.assertEqual(g['denominators']['matchedPairs'],0)

    def test_C_rejects_future_read_frames_not_observed_by_asof(self):
        r=self.report(memory_bundle(forward=True),'C',asof=T+5407001)['strata'][0]
        self.assertEqual(r['denominators']['rawSignals'],1)
        self.assertEqual(r['primaryComparisons']['H1']['signalUnknown'],1)

    def test_source_coverage_combined_venues_is_not_single_binance(self):
        bundles=memory_bundle();c=json.loads(bundles[0]['tables']['contract_trader_context_snapshots'][0]['payload_json'])
        c['confluence']['sources'].append(dict(c['confluence']['sources'][0],venue='okx'))
        bundles[0]['tables']['contract_trader_context_snapshots'][0]['payload_json']=json.dumps(c)
        r=self.report(bundles,'B')['strata'][0]
        self.assertEqual(r['sourceCoverage'],['binance:perp','okx:perp'])
        self.assertEqual(r['primaryComparisons']['H1']['matchedPairs'],0)

    def test_C_waiting_unknown_product_direction_uses_frozen_research_side(self):
        for hypothesis in ('H1','H2'):
            frames=memory_bundle(forward=True)
            sql=frames[1]['tables']['contract_trader_context_current'][0]
            c=case(T+5407000,hypothesis=hypothesis)
            c.update(behaviorStage='waiting',direction='unknown')
            c['behaviorExplanation']['processConfirmed']=False
            sql['payload_json']=json.dumps(c)
            r=self.report(frames,'C')['strata'][0]
            x=r['primaryComparisons'][hypothesis]
            self.assertEqual(x['matchedPairs'],1)
            self.assertEqual(x['conditional_on_evaluable_pairs']['meanUtcDayDifference'],1.)
            self.assertEqual(r['denominators']['productNoDirection'],1)
            self.assertFalse(r['delivered'])

    def test_later_explanation_cannot_overwrite_earliest_observation_label(self):
        frames=memory_bundle(forward=True)
        early=frames[1]['tables']['contract_trader_context_current'][0]
        old=json.loads(early['payload_json']);old.pop('behaviorExplanation');early['payload_json']=json.dumps(old)
        late=dict(early,observed_at_ms=T+5417000,evidence_cutoff_ms=T+5416500,payload_json=json.dumps(case(T+5417000)))
        frames.append(dict(readStartedAtMs=T+5417000,readCompletedAtMs=T+5417001,
            tables={'contract_trader_context_current':[late]}))
        r=self.report(frames,'C')['strata'][0]
        self.assertEqual(r['denominators']['selectedSignals'],1)
        self.assertEqual(r['primaryComparisons']['H1']['labelAvailable'],0)

    def test_real_no_crossing_null_is_known_failure_but_unknown_touch_is_not(self):
        a=outcome(T);a.update(oneSided500=False,directionalMfe=20.,directionalMae=10.,observedFirstTouch=None)
        self.assertEqual(research.primary_value(a),0)
        a['observedFirstTouch']='unknown'
        self.assertIsNone(research.primary_value(a))

    def test_reports_export_actual_separate_episodes_and_results_exclusively(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite'
            with closing(sqlite3.connect(db)) as c:c.execute('CREATE TABLE contract_trader_context_meta(key TEXT,value INTEGER)');c.commit()
            root=research.namespace_root(db);root.mkdir();out=root/'report'
            result=self.report(memory_bundle(forward=True),'C')
            research.write_report(result,out,db)
            self.assertTrue((out/'episodes.jsonl').exists())
            self.assertIn('signal', (out/'episodes.jsonl').read_text())
            self.assertIn('signedReturnBps',(out/'outcomes.csv').read_text())
            with self.assertRaises(FileExistsError):research.write_report(result,out,db)

    def test_real_schema_db_capture_load_report_roundtrip_has_A_B_C_numeric_results(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir()
            frames=memory_bundle(forward=True)
            p,paths=capture_synthetic_frames(db,root,frames)
            captures=[b for path in paths for b in research.load_capture(path)]
            frozen=research.load_protocol(p)
            result=research.make_report(frozen,captures,'C',T+2*DAY)
            self.assertEqual(result['strata'][0]['primaryComparisons']['H1']['matchedPairs'],1)
            self.assertEqual(result['strata'][0]['primaryComparisons']['H1']['evaluablePairs'],1)
            for mode,b in [('A',delivered_bundle()),('B',memory_bundle()[0])]:
                create_synthetic_db(db,b['tables'])
                before=hashlib.sha256(db.read_bytes()).hexdigest()
                view=research.read_database(db,T-10000,T+2*DAY)
                r=research.make_report(frozen,[view],mode,T+2*DAY)
                self.assertEqual(r['strata'][0]['primaryComparisons']['H1']['matchedPairs'],1)
                self.assertEqual(r['strata'][0]['primaryComparisons']['H1']['evaluablePairs'],1)
                self.assertEqual(hashlib.sha256(db.read_bytes()).hexdigest(),before)

    def test_capture_after_several_days_does_not_reexport_old_protocol_history(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            with closing(sqlite3.connect(db)) as c:
                for i in range(30):
                    c.execute('INSERT INTO contract_trader_context_snapshots VALUES(?,?,?,?,?)',
                        (str(i),'source',T+i,'synthetic',json.dumps(case(T,str(i)))))
                c.commit()
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json'
            research.freeze_protocol(db,p,T,now_ms=T-1)
            with patch.object(research,'now_ms',return_value=T+5*DAY):
                status=research.capture(db,p,root/'day5.jsonl',max_records=5,max_bytes=100000)
            self.assertEqual(status['status'],'bounded_complete')
            frames=research.load_capture(root/'day5.jsonl')
            self.assertGreater(frames[0]['sourceWindowStartMs'],T+4*DAY)

    def test_protocol_cannot_capture_a_different_database_identity(self):
        with tempfile.TemporaryDirectory() as d:
            a=Path(d)/'a.sqlite';b=Path(d)/'b.sqlite';create_synthetic_db(a);create_synthetic_db(b)
            ra=research.namespace_root(a);rb=research.namespace_root(b);ra.mkdir();rb.mkdir()
            research.freeze_protocol(a,ra/'protocol.json',T,now_ms=T-1)
            (rb/'protocol.json').write_bytes((ra/'protocol.json').read_bytes())
            with self.assertRaisesRegex(ValueError,'source_database_identity'):
                research.capture(b,rb/'protocol.json',rb/'capture.jsonl')

    def test_report_has_cpu_and_aggregate_bytes_limits(self):
        with self.assertRaises(TimeoutError):
            research.make_report(protocol(),[delivered_bundle()],'A',T+2*DAY,time_budget_seconds=0)
        with self.assertRaisesRegex(ValueError,'report_byte_limit'):
            research.make_report(protocol(),[delivered_bundle()],'A',T+2*DAY,max_bytes=512)

    def test_chunk_loader_enforces_aggregate_bytes_and_source_identity(self):
        self.assertTrue(hasattr(research,'load_inputs'),'bounded multi-file input loader is missing')
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir()
            p,paths=capture_synthetic_frames(db,root,memory_bundle(forward=True))
            limit=max(x.stat().st_size for x in paths)+1
            with self.assertRaisesRegex(ValueError,'aggregate_capture_byte_limit'):
                research.load_inputs(paths,research.load_protocol(p),max_bytes=limit)
            loaded=research.load_inputs(paths,research.load_protocol(p))
            self.assertEqual(len(loaded),len(paths))

    def test_A_wrong_control_producer_never_supplies_the_primary_baseline(self):
        b=delivered_bundle()
        row=b['tables']['contract_behavior_phase_outcomes'][1];a=b['tables']['contract_behavior_anchors'][1]
        o=json.loads(row['payload_json']);o['behaviorVersion']='cwm_behavior_process_v1'
        row.update(behavior_version=o['behaviorVersion'],payload_json=json.dumps(o));a['behavior_version']=o['behaviorVersion']
        r=self.report([b])['strata'][0]
        self.assertEqual(r['denominators']['matchedPairs'],0)

    def test_C_short_horizon_secondary_controls_are_recomputed_independently(self):
        r=self.report(memory_bundle(forward=True),'C')['strata'][0]['primaryComparisons']['H1']
        self.assertIn('secondaryHorizons',r)
        for h in ('60','300'):
            self.assertIn(h,r['secondaryHorizons'])
            self.assertEqual(r['secondaryHorizons'][h]['signedReturnBps']['evaluablePairs'],1)
            self.assertAlmostEqual(r['secondaryHorizons'][h]['signedReturnBps']['meanPairDifference'],120.)

    def test_rehashed_protocol_cannot_change_frozen_cpu_or_primary_scope(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json'
            original=research.freeze_protocol(db,p,T,now_ms=T-1)
            for k,v in [('bootstrapSamples',1000000000),('sampleIntervalMs',0),
                        ('primaryScope',dict(mode='A',sourceCoverage=None,period='discovery'))]:
                forged=dict(original);forged[k]=v
                forged['protocolHash']=research.digest({a:b for a,b in forged.items() if a!='protocolHash'})
                q=root/(k+'.json');q.write_bytes(research.canonical(forged))
                with self.assertRaisesRegex(ValueError,'incompatible_frozen_protocol'):
                    research.load_protocol(q)

    def test_review_R1_cross_scope_and_split_do_not_refund_first_process_budget(self):
        frames=memory_bundle(forward=True)
        early=frames[1]['tables']['contract_trader_context_current'][0]
        c=json.loads(early['payload_json']);c.pop('behaviorExplanation');c['confluence']['sources']=[]
        early['payload_json']=json.dumps(c)
        for at in (T+5417000,protocol()['splitMs']+7000):
            later=dict(early,observed_at_ms=at,evidence_cutoff_ms=at-500,payload_json=json.dumps(case(at)))
            frames.append(dict(readStartedAtMs=at,readCompletedAtMs=at+1,
                tables={'contract_trader_context_current':[later]}))
        r=self.report(frames,'C',asof=T+15*DAY)
        self.assertEqual(sum(s['denominators']['selectedSignals'] for s in r['strata']),1)
        self.assertEqual(sum(s['primaryComparisons']['H1']['labelAvailable'] for s in r['strata']),0)

    def test_review_R2_real_nearest_endpoints_accepted_impossible_windows_rejected(self):
        at=T+5407000;r=baseline(at)
        for change in ('zero_delay','unaligned','nearest'):
            row=copy.deepcopy(r);b=json.loads(row['payload_json']);f=b['flow']
            if change=='zero_delay':row['known_at_ms']=f['known_at_ms']=f['end_ms']
            elif change=='unaligned':
                row['end_ms']+=1
                for k in ('start_ms','end_ms'):f[k]+=1
                for k in ('start','end'):
                    for t in ('source_at_ms','received_at_ms'):b[k][t]+=1
            else:
                for k in ('start','end'):
                    for t in ('source_at_ms','received_at_ms'):b[k][t]-=1000
            row['payload_json']=json.dumps(b);facts=research.baseline_facts(row,at)
            self.assertEqual(facts is not None,change=='nearest',change)

    def test_review_R3_read_view_rechecks_identity_but_allows_mtime_change(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            initial=research.source_identity(db)
            with patch.object(research,'source_identity',side_effect=[initial,dict(initial,inode=initial['inode']+1)]*10):
                with self.assertRaisesRegex(ValueError,'source_database_identity'):
                    research.read_database(db,T,T+DAY)
            calls=0
            def advancing(_):
                nonlocal calls
                calls+=1;return dict(initial,mtimeNs=initial['mtimeNs']+calls,size=initial['size']+calls)
            with patch.object(research,'source_identity',side_effect=advancing):
                research.read_database(db,T,T+DAY)
            self.assertGreaterEqual(calls,3)

    def test_review_R3_capture_rejects_frame_from_replaced_database(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json'
            research.freeze_protocol(db,p,T,now_ms=T-1)
            view=research.read_database(db,T,T+DAY)
            view['databaseIdentity']['inode']+=1
            with patch.object(research,'read_database',return_value=view):
                status=research.capture(db,p,root/'capture.jsonl')
            self.assertEqual(status['status'],'incomplete')

    def test_review_R4_sql_metadata_has_preallocation_limit(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            with closing(sqlite3.connect(db)) as c:
                c.execute('INSERT INTO contract_behavior_anchors(process_id,phase,behavior_version,source_event_id,behavior,direction,anchor_at_ms,source_at_ms,features_json) VALUES(?,?,?,?,?,?,?,?,?)',
                    ('x'*70000,'control','v','s','volume_momentum_baseline','bullish',T,T-1,'{}'));c.commit()
            with self.assertRaisesRegex(ValueError,'sql_field_byte_limit'):
                research.read_database(db,T,T+DAY)

    def test_review_R4_sqlite_runtime_also_bounds_value_materialization(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            with closing(sqlite3.connect(db)) as c:
                c.execute('INSERT INTO contract_behavior_anchors(process_id,phase,behavior_version,source_event_id,behavior,direction,anchor_at_ms,source_at_ms,features_json) VALUES(?,?,?,?,?,?,?,?,?)',
                    ('x'*(300*1024),'control','v','s','volume_momentum_baseline','bullish',T,T-1,'{}'));c.commit()
            with closing(research.connect_readonly(db,research.time.monotonic()+5)) as c:
                self.assertLessEqual(c.getlimit(sqlite3.SQLITE_LIMIT_LENGTH),256*1024)

    def test_review_R4_capture_uses_bounded_readline_and_rejects_growth(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json'
            research.freeze_protocol(db,p,T,now_ms=T-1);out=root/'capture.jsonl'
            research.capture(db,p,out,max_bytes=100000)
            real_open=Path.open;seen=[]
            class GrowingReader:
                def __init__(self,f):self.f=f;self.once=False
                def __enter__(self):return self
                def __exit__(self,*args):self.f.close()
                def fileno(self):return self.f.fileno()
                def readline(self,size=-1):
                    seen.append(size);data=self.f.readline(size)
                    if not self.once:
                        self.once=True
                        with real_open(out,'ab') as writer:writer.write(b' '*1024)
                    return data
                def __iter__(self):return iter(self.f)
            def opener(path,*args,**kwargs):
                f=real_open(path,*args,**kwargs)
                return GrowingReader(f) if path==out and args and args[0]=='rb' else f
            with patch.object(Path,'open',opener):
                with self.assertRaises(ValueError):research.load_capture(out,max_bytes=100000)
            self.assertTrue(seen and all(0<n<=100001 for n in seen),'unbounded file iterator was used')

    def test_review_R5_all_writers_obey_one_namespace_lease(self):
        self.assertTrue(hasattr(research,'namespace_lease'),'shared output lease is missing')
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json'
            research.freeze_protocol(db,p,T,now_ms=T-1)
            with research.namespace_lease(root):
                for write in (lambda:research.freeze_protocol(db,root/'second.json',T,now_ms=T-1),
                    lambda:research.capture(db,p,root/'capture.jsonl'),
                    lambda:research.write_report(self.report([delivered_bundle()]),root/'report',db)):
                    with self.assertRaises(FileExistsError):write()

    def test_review_R6_stage_material_inherits_budget_and_keeps_unselected_paths(self):
        frames=memory_bundle(forward=True);at=T+5407000
        row=frames[1]['tables']['contract_trader_context_current'][0]
        c=case(at);c.update(behaviorStage='waiting',direction='unknown');c['behaviorExplanation']['processConfirmed']=False
        row['payload_json']=json.dumps(c)
        for offset,stage in ((10000,'confirmed'),(20000,'invalidated')):
            later=case(at+offset);later.update(behaviorStage=stage)
            later['behaviorExplanation']['processConfirmed']=stage=='confirmed'
            if stage=='invalidated':later['behaviorExplanation']['availability']='invalidated'
            nextrow=dict(row,observed_at_ms=at+offset,evidence_cutoff_ms=at+offset-500,payload_json=json.dumps(later))
            frames.append(dict(readStartedAtMs=at+offset,readCompletedAtMs=at+offset,
                tables={'contract_trader_context_current':[nextrow],
                    'tof_alert_price_observations':[p for p in prices(at) if p['received_at_ms']<=at+offset]}))
        r=self.report(frames,'C')
        self.assertIn('behaviorStages',r)
        stages={s['stage']:s for s in r['behaviorStages']}
        self.assertEqual(stages['waiting']['selected'],1)
        self.assertEqual(stages['confirmed']['selected'],0)
        self.assertEqual(stages['confirmed']['unselectedDescriptive'],1)
        self.assertIn('900',stages['confirmed']['futureOutcomes'])
        self.assertIn('60',stages['waiting']['futureOutcomes'])
        self.assertEqual(r['stageTransitions'][0]['discoveryToConfirmationDelayMs'],10000)
        self.assertIsNotNone(r['stageTransitions'][0]['observedPriceChangeUsd'])

    def test_review_R7_partial_parent_is_not_a_production_DTO(self):
        for field in ('firstSeenAtMs','firstSeenPrice','confirmationPrice','deliveryReferencePrice','currentPriceValidation','timeline','missingReasons'):
            c=case(T+1800000);c.pop(field)
            self.assertEqual(research.labels(c,T+1800000)[0],{},field)

    def test_review_R7_batch_carries_protocol_inputs_and_executable_reproduction(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir()
            protocol_path,paths=capture_synthetic_frames(db,root,memory_bundle(forward=True))
            import subprocess,sys
            out=root/'report'
            args=[sys.executable,str(Path(research.__file__)),'report','--db',str(db),'--protocol',str(protocol_path),
                '--mode','C','--as-of',research.comparison.datetime.fromtimestamp((T+2*DAY)/1000,research.comparison.timezone.utc).isoformat(),'--output',str(out)]
            for path in paths:args.extend(['--capture',str(path)])
            done=subprocess.run(args,capture_output=True,text=True)
            self.assertEqual(done.returncode,0,done.stdout+done.stderr)
            self.assertTrue((out/'protocol.json').exists())
            manifest=json.loads((out/'source-manifest.json').read_bytes())
            self.assertEqual(len(manifest['inputs']),len(paths))
            self.assertTrue(all(r.get('sha256') and r.get('relativePath') for r in manifest['inputs']))
            reproduce=json.loads((out/'reproduce.json').read_bytes())
            self.assertIn('--expected-capture-sha256',reproduce['argv'])
            self.assertTrue((out/'reproduce.ps1').exists())
            rerun=subprocess.run(reproduce['argv'],capture_output=True,text=True)
            self.assertEqual(rerun.returncode,0,rerun.stdout+rerun.stderr)

    def test_review_R5_report_write_failure_leaves_counted_incomplete(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();out=root/'report';real=Path.open
            def fail_csv(path,*args,**kwargs):
                if path.name=='outcomes.csv':raise OSError('synthetic_disk_failure')
                return real(path,*args,**kwargs)
            with patch.object(Path,'open',fail_csv):
                with self.assertRaises(OSError):research.write_report(self.report([delivered_bundle()]),out,db)
            self.assertTrue((out/'incomplete.json').is_file())
            self.assertFalse((root/'.research-output-lease').exists())

    def test_review_R5_concurrent_writer_cannot_pass_the_same_capacity_check(self):
        import threading
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();entered=threading.Event();release=threading.Event();errors=[]
            actual=research.capacity_check
            def hold(*args,**kwargs):
                entered.set();release.wait(5);return actual(*args,**kwargs)
            def first():
                try:research.freeze_protocol(db,root/'one.json',T,now_ms=T-1)
                except Exception as error:errors.append(error)
            with patch.object(research,'capacity_check',side_effect=hold) as check:
                worker=threading.Thread(target=first);worker.start();self.assertTrue(entered.wait(2))
                try:
                    with self.assertRaises(FileExistsError):research.freeze_protocol(db,root/'two.json',T,now_ms=T-1)
                    self.assertEqual(check.call_count,1)
                finally:release.set();worker.join(5)
            self.assertFalse(worker.is_alive());self.assertEqual(errors,[])

    def test_review_R3_actual_temp_database_replacement_before_connect_is_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';other=Path(d)/'replacement.sqlite'
            create_synthetic_db(db);create_synthetic_db(other)
            original=research.connect_readonly
            def replace_then_open(path,deadline):
                other.replace(db)
                return original(path,deadline)
            with patch.object(research,'connect_readonly',side_effect=replace_then_open):
                with self.assertRaisesRegex(ValueError,'source_database_identity'):
                    research.read_database(db,T,T+DAY)

    def test_review_R7_original_Rust_DTOs_pass_without_field_or_clock_changes(self):
        path=Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json'
        fixture=json.loads(path.read_bytes())
        self.assertEqual(len(fixture['cases']),4)
        for record in fixture['cases']:
            original=copy.deepcopy(record['context']);c=record['context'];at=record['clock']['observedAtMs']
            self.assertTrue(research.full_case_schema(c))
            labels,reason=research.labels(c,at,research_side=True)
            self.assertIn(record['id'][:2],labels,reason)
            self.assertEqual(c,original)
            self.assertEqual(c['gradeProcessId'],record['gradeAnchor']['gradeProcessId'])

    def test_final_R1_production_window_and_persistence_bin_contract(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        for row in fixture['cases']:
            original=row['context'];at=row['clock']['researchCollectionAnchorMs']
            self.assertIn(row['id'][:2],research.labels(original,at,research_side=True)[0])
            c=copy.deepcopy(original);e=c['behaviorExplanation']
            if row['id'].startswith('H2'):
                for name in ('pairedSideNormalNotionalUsd','pairedTotalNormalNotionalUsd','coveredDurationMs'):
                    e['hypotheses'][1]['passive'][name]=None
                self.assertIn('H2',research.labels(c,at,research_side=True)[0])
                e['windowStartMs']+=1
            else:
                e['hypotheses'][0]['persistence']['expectedBins']+=1
            with self.subTest(case=row['id']):
                self.assertEqual(research.labels(c,at,research_side=True)[0],{})
        h=explanation(T)['hypotheses'][0]
        for width,expected in ((60000,6),(300000,5),(900000,15),(3600000,60)):
            h['persistence'].update(observedBins=expected,expectedBins=expected)
            self.assertTrue(research.hypothesis_schema(h,width))
            h['persistence']['expectedBins']+=1
            self.assertFalse(research.hypothesis_schema(h,width))

    def test_final_R1_rejected_structure_keeps_frozen_budget_and_unknown_denominator(self):
        b=delivered_bundle();before=self.report([b]);t=b['tables']['contract_trader_context_anchors'][0]
        a=json.loads(t['payload_json']);a['contextAtDelivery']['behaviorExplanation']['hypotheses'][0]['persistence']['expectedBins']=7
        t['payload_json']=json.dumps(a);after=self.report([b])
        self.assertEqual(before['cohortSelection'],after['cohortSelection'])
        self.assertEqual(before['strata'][0]['denominators'],after['strata'][0]['denominators'])
        self.assertEqual(before['strata'][0]['pairAssignments'],after['strata'][0]['pairAssignments'])
        self.assertEqual(after['strata'][0]['primaryComparisons']['H1']['labelAvailable'],0)
        self.assertEqual(after['availabilityAudit']['explanation_evidence_schema_invalid'],1)

    def test_review_R7_passive_summary_rejects_intrinsic_quantity_duration_contradictions(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        row=next(r for r in fixture['cases'] if r['id']=='H2_confirmed');original=row['context'];at=row['clock']['researchCollectionAnchorMs']
        mutations=[dict(matchedNormalNotionalUsd=0,replenishedNormalNotionalUsd=1e18,
            pairedSideNormalNotionalUsd=1,pairedTotalNormalNotionalUsd=1,coveredDurationMs=0),
            dict(matchedNormalNotionalUsd=0),dict(replenishedNormalNotionalUsd=1000000.+2e-6),
            dict(matchedNormalNotionalUsd=2000000.+2e-6),dict(coveredDurationMs=0),
            dict(coveredDurationMs=60001),dict(activityCoverage=.999+2e-9)]
        for mutation in mutations:
            with self.subTest(mutation=mutation):
                c=copy.deepcopy(original);c['behaviorExplanation']['hypotheses'][1]['passive'].update(mutation)
                self.assertEqual(research.labels(c,at)[0],{})

    def test_review_R7_valid_v2_v3_tolerances_and_missing_summary_remain_legal(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        row=next(r for r in fixture['cases'] if r['id']=='H2_confirmed');at=row['clock']['researchCollectionAnchorMs']
        v2=copy.deepcopy(row['context']);passive=v2['behaviorExplanation']['hypotheses'][1]['passive']
        passive.update(pairedSideNormalNotionalUsd=None,pairedTotalNormalNotionalUsd=None,coveredDurationMs=None,
            replenishedNormalNotionalUsd=passive['matchedNormalNotionalUsd'])
        self.assertIn('H2',research.labels(v2,at)[0])
        invalid_v2=copy.deepcopy(v2);invalid_v2['behaviorExplanation']['hypotheses'][1]['passive']['replenishedNormalNotionalUsd']+=.5e-6
        self.assertEqual(research.labels(invalid_v2,at)[0],{})
        v3=copy.deepcopy(row['context']);passive=v3['behaviorExplanation']['hypotheses'][1]['passive'];matched=passive['matchedNormalNotionalUsd']
        passive.update(replenishedNormalNotionalUsd=matched+.5e-6,pairedSideNormalNotionalUsd=matched-.5e-6,
            activityCoverage=passive['coveredDurationMs']/60000+.5e-9)
        self.assertIn('H2',research.labels(v3,at)[0])
        missing=next(r for r in fixture['cases'] if r['id']=='H1_confirmed')
        labels,reason=research.labels(missing['context'],missing['clock']['researchCollectionAnchorMs'])
        self.assertIn('H1',labels);self.assertNotIn('H2',labels);self.assertEqual(reason,'label_available')

    def test_closing_R7_established_passive_requires_positive_refill_only(self):
        fixture=json.loads((Path(__file__).resolve().parents[1]/'tests/fixtures/behavior_explanation_full_synthetic_v1.json').read_bytes())
        row=next(r for r in fixture['cases'] if r['id']=='H2_confirmed');c=copy.deepcopy(row['context']);at=row['clock']['researchCollectionAnchorMs']
        h=c['behaviorExplanation']['hypotheses'][1];h['passive']['replenishedNormalNotionalUsd']=0.
        self.assertEqual(research.labels(c,at)[0],{})
        h['sourceState']='missing'
        self.assertEqual(research.labels(c,at)[1],'direction_or_source_state_mismatch')

    def test_closing_R3_CLI_rejects_actual_view_from_other_protocol_database(self):
        import sys
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json';research.freeze_protocol(db,p,T,now_ms=T-1)
            view=research.read_database(db,T,T+DAY);view['databaseIdentity']['inode']+=1
            argv=['research','report','--db',str(db),'--protocol',str(p),'--mode','A','--as-of',research.datetime_utc(T+DAY),'--output',str(root/'report')]
            with patch.object(sys,'argv',argv),patch.object(research,'read_database',return_value=view),patch.object(research,'write_report') as writer:
                result=research.main()
            self.assertEqual(result,2)
            writer.assert_not_called()

    def test_closing_R3_CLI_rejects_replacement_after_evaluation_before_write(self):
        import sys
        with tempfile.TemporaryDirectory() as d:
            db=Path(d)/'synthetic.sqlite';create_synthetic_db(db)
            root=research.namespace_root(db);root.mkdir();p=root/'protocol.json';research.freeze_protocol(db,p,T,now_ms=T-1)
            state={'evaluated':False};original_report=research.make_report;original_identity=research.source_identity
            def evaluate(*args,**kwargs):
                value=original_report(*args,**kwargs);state['evaluated']=True;return value
            def identity(path):
                value=original_identity(path)
                return dict(value,inode=value['inode']+1) if state['evaluated'] else value
            argv=['research','report','--db',str(db),'--protocol',str(p),'--mode','A','--as-of',research.datetime_utc(T+DAY),'--output',str(root/'report')]
            with patch.object(sys,'argv',argv),patch.object(research,'make_report',side_effect=evaluate),patch.object(research,'source_identity',side_effect=identity),patch.object(research,'write_report') as writer:
                result=research.main()
            self.assertEqual(result,2)
            writer.assert_not_called()

    def test_review_R6_missing_stage_keeps_delay_unknown(self):
        r=self.report(memory_bundle(),'B')
        self.assertIsNone(r['stageTransitions'][0]['discoveryToConfirmationDelayMs'])
        self.assertEqual(r['stageTransitions'][0]['reason'],'missing_ordered_discovery_or_confirmation_stage')

    def test_holm_fixed_family_missing_h2_and_known_hand_calculation(self):
        self.assertEqual(research.holm([.01,.04]),[.02,.04])
        self.assertEqual(research.holm([.03,.01]),[.03,.02])
        self.assertEqual(research.holm([.03,None]),[.06,None])
        self.assertEqual(research.holm([.03,.03]),[.06,.06])

    def test_utc_day_seed_determinism_and_insufficient_days(self):
        pairs=[(outcome(T+i*DAY),outcome(T+i*DAY,success=False)) for i in range(8)]
        a=research.pair_statistics(pairs,protocol()); b=research.pair_statistics(list(reversed(pairs)),protocol())
        self.assertEqual(a,b)
        self.assertEqual(a['conditional_on_evaluable_pairs']['utcDays'],8)
        self.assertIn('bonferroniSimultaneousFamily95',a)
        self.assertIsNone(research.pair_statistics(pairs[:1],protocol())['randomizationP'])

    def test_memory_clock_recomputes_and_does_not_claim_db_visibility(self):
        r=self.report(memory_bundle(), 'B'); g=r['strata'][0]
        self.assertEqual(g['clockDomain'],'producer_memory_domain')
        self.assertEqual(g['dbVisibleAtAnchor'],'unknown')
        self.assertEqual(g['primaryComparisons']['H1']['matchedPairs'],1)
        self.assertEqual(g['primaryComparisons']['H1']['conditional_on_evaluable_pairs']['meanUtcDayDifference'],1.)

    def test_C_first_read_completed_recomputes_without_borrowing_old_phase(self):
        frames=memory_bundle(forward=True)
        r=self.report(frames,'C'); g=r['strata'][0]
        self.assertEqual(g['clockDomain'],'exporter_read_completed')
        self.assertEqual(g['primaryComparisons']['H1']['matchedPairs'],1)
        self.assertEqual(g['primaryComparisons']['H1']['conditional_on_evaluable_pairs']['meanUtcDayDifference'],1.)
        self.assertFalse(g['delivered']); self.assertEqual(g['sourceCoverageStatus'],'coverage_unproven')

    def test_C_missing_prices_unknown_and_no_old_phase_fallback(self):
        frames=memory_bundle(forward=True)[:2]
        frames[-1]['tables'].update(delivered_bundle()['tables'])
        x=self.report(frames,'C')['strata'][0]['primaryComparisons']['H1']
        self.assertEqual(x['matchedPairs'],1)
        self.assertEqual(x['signalUnknown'],1)
        self.assertIsNone(x['conditional_on_evaluable_pairs']['meanUtcDayDifference'])

    def test_frozen_reference_cannot_use_price_first_read_after_anchor(self):
        frames=memory_bundle(forward=True)
        # No anchor-reference observed in the earlier frames.
        r=self.report(frames,'C')['strata'][0]
        # The fixture supplies it explicitly to the signal read view below; removing it must fail.
        rows=research.recompute_path(T+1800000,'bullish',[
            dict(sourceAtMs=T+1799000,receivedAtMs=T+1799000,price=100000.,
                 source=REF,readCompletedAtMs=T+1800001)],T+3000000,'C')
        self.assertEqual(rows['status'],'unknown')
        self.assertIn('reference_not_frozen_at_anchor',rows['reasonCodes'])

    def test_later_received_prices_and_timestamp_conflicts_fail_closed(self):
        pts=[dict(source=REF,sourceAtMs=p['source_ts_ms'],receivedAtMs=p['received_at_ms'],price=p['price'])
             for p in prices(T)]
        conflict=dict(pts[4],price=95000.); pts.append(conflict)
        result=research.recompute_path(T,'bullish',pts,T+1000000,'B')
        self.assertEqual(result['status'],'unknown')
        self.assertIn('conflicting_price_timestamp',result['reasonCodes'])

    def test_closing_export_delay_is_null_for_incomparable_future_synthetic_clock(self):
        samples=[dict(source=REF,sourceAtMs=p['source_ts_ms'],receivedAtMs=p['received_at_ms'],
            price=p['price'],readCompletedAtMs=T-1) for p in prices(T)]
        result=research.recompute_path(T,'bullish',samples,T+1000000,'B')
        self.assertEqual(result['status'],'complete')
        self.assertIsNone(result['maxExportReadDelayMs'])
        self.assertEqual(result.get('exportReadDelayStatus'),'clock_domains_not_comparable')
        normal=[dict(p,readCompletedAtMs=p['receivedAtMs']+1000) for p in samples]
        again=research.recompute_path(T,'bullish',normal,T+1000000,'B')
        self.assertEqual(again['maxExportReadDelayMs'],1000)
        self.assertEqual(again.get('exportReadDelayStatus'),'observed_nonnegative')
        for field in ('status','coverage','maxGapMs','observedFirstTouch','signedReturnBps','directionalMfe','directionalMae'):
            self.assertEqual(result[field],again[field])

    def test_unknown_labels_still_consume_original_selection_budget(self):
        b=delivered_bundle(); s=b['tables']['contract_behavior_phase_outcomes'][0]; old=json.loads(s['payload_json'])
        s['payload_json']=json.dumps(dict(old,status='unknown'))
        # SQL/payload status consistent; earliest unknown remains selected.
        s['status']='unknown'
        c=case(T+1800000); del c['behaviorExplanation']
        t=b['tables']['contract_trader_context_anchors'][0]; a=json.loads(t['payload_json']);a['contextAtDelivery']=c
        t['payload_json']=json.dumps(a)
        r=self.report([b])['strata'][0]
        self.assertEqual(r['denominators']['selectedSignals'],1)
        self.assertEqual(r['denominators']['matchedPairs'],1)
        self.assertEqual(r['primaryComparisons']['H1']['matchedPairs'],0)

    def test_version_and_future_evaluation_do_not_mix_into_valid_numeric_results(self):
        for change in [dict(evaluationVersion='trader_context_receipt_path_v1'),dict(evaluatedAtMs=T+99*DAY)]:
            b=delivered_bundle(); sql=b['tables']['contract_behavior_phase_outcomes'][0]
            o=json.loads(sql['payload_json']);o.update(change);sql['payload_json']=json.dumps(o)
            r=self.report([b])['strata'][0]
            self.assertEqual(r['primaryComparisons']['H1']['evaluablePairs'],0)

    def test_json_and_csv_boundary_is_strict(self):
        for value in ['=x',' +1','\t@x','\r-x','\n=1']:
            self.assertTrue(research.csv_safe(value).startswith("'"))
        self.assertEqual(research.csv_safe('BTC'),'BTC')
        for raw in ['{"a":NaN}','{"a":1e999}','{"a":1,"a":2}','['*40+'0'+']'*40]:
            with self.assertRaises(ValueError): research.strict_json(raw)

    def test_database_missing_readonly_and_bounded_query(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'synthetic.sqlite'
            with self.assertRaises((ValueError,sqlite3.Error)): research.read_database(p,T,T+DAY)
            self.assertFalse(p.exists())
            with closing(sqlite3.connect(p)) as c:
                c.execute('CREATE TABLE contract_trader_context_current(case_id TEXT, observed_at_ms INTEGER, evidence_cutoff_ms INTEGER, transition_key TEXT, payload_json TEXT)')
                c.executemany('INSERT INTO contract_trader_context_current VALUES(?,?,?,?,?)',
                    [(str(i),T,T-1,'synthetic',json.dumps(case(T,str(i)))) for i in range(3)])
                c.commit()
            before=p.read_bytes()
            with self.assertRaisesRegex(ValueError,'record_limit'): research.read_database(p,T,T+DAY,max_records=2)
            research.read_database(p,T,T+DAY)
            self.assertEqual(p.read_bytes(),before)

    def test_protocol_freeze_exclusive_and_namespace_capacity_includes_files(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'synthetic.sqlite'
            with closing(sqlite3.connect(p)) as c: c.execute('CREATE TABLE contract_trader_context_meta(key TEXT,value INTEGER)');c.commit()
            root=research.namespace_root(p);root.mkdir()
            q=root/'protocol.json'
            x=research.freeze_protocol(p,q,T,now_ms=T-1)
            self.assertEqual(x['endMs']-x['startMs'],28*DAY)
            self.assertEqual(x['splitMs']-x['startMs'],14*DAY)
            with self.assertRaises(FileExistsError):research.freeze_protocol(p,q,T,now_ms=T-1)
            with self.assertRaisesRegex(ValueError,'freeze_after_start'):research.freeze_protocol(p,root/'late.json',T,now_ms=T+1)
            (root/'unrelated.dat').write_bytes(b'x'*4096)
            with self.assertRaisesRegex(ValueError,'namespace_capacity'):research.capacity_check(p,root,5000,soft_limit=8000)

    def test_capture_actual_read_completed_hash_and_limits_are_explicit(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'synthetic.sqlite'
            with closing(sqlite3.connect(p)) as c: c.execute('CREATE TABLE contract_trader_context_meta(key TEXT,value INTEGER)');c.commit()
            root=research.namespace_root(p);root.mkdir();q=root/'protocol.json'
            research.freeze_protocol(p,q,9_000_000_000_000)
            out=root/'capture.jsonl'
            status=research.capture(p,q,out,duration_sec=0,max_records=10,max_bytes=100000)
            self.assertEqual(status['status'],'bounded_complete')
            frames=research.load_capture(out)
            self.assertGreaterEqual(frames[0]['readCompletedAtMs'],frames[0]['readStartedAtMs'])
            self.assertFalse(status['concurrentWriterReservationProven'])
            with self.assertRaises(FileExistsError):research.capture(p,q,out,duration_sec=0)
            bad=root/'tiny.jsonl'
            status=research.capture(p,q,bad,duration_sec=0,max_bytes=512)
            self.assertEqual(status['status'],'incomplete')
            with self.assertRaisesRegex(ValueError,'incomplete'):research.load_capture(bad)


if __name__=='__main__':
    unittest.main()

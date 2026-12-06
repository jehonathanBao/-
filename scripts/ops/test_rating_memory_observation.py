import datetime
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import unittest

path=Path(__file__).with_name('rating_memory_observation.py')
spec=importlib.util.spec_from_file_location('rating_memory_observation',path) if path.exists() else None
module=importlib.util.module_from_spec(spec) if spec else None
if spec: spec.loader.exec_module(module)

def samples(n=1441):
    start=datetime.datetime(2026,1,1,tzinfo=datetime.timezone.utc)
    rows=[]
    for i in range(n):
        memory=int((1000+i/60*4)*1024*1024)
        rows.append({'index':i,'at':(start+datetime.timedelta(seconds=i*60)).isoformat(),
            'containerId':'generation-1','startedAt':'start-1','restart':0,'health':'healthy',
            'sameGeneration':True,'revisionMatches':True,
            'healthz':{'ok':True,'sourceRevision':'revision-1'},
            'ready':{'ok':True,'runtime':'ready','storage':'ready'},
            'memory':{'status':'available','limitBytes':4*1024**3,'currentBytes':memory,'anonymousBytes':memory,'workingSetBytes':memory,
                      'memoryEvents':{'max':0,'oom':0,'oom_kill':0}},
            'pair':{'sources':{'binance':{'connected':True,'gaps':1},'bitfinex':{'connected':True,'gaps':2}}}})
    return rows

class MemoryObservationTests(unittest.TestCase):
    def test_complete_is_evidence_not_automatic_release(self):
        rows=samples()
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertEqual(result['observationState'],'complete')
        self.assertEqual(result['validSamples'],1441)
        self.assertAlmostEqual(result['warmHourlyMedianSlopeMiBPerHour'],4.0,places=2)
        self.assertAlmostEqual(result['lastThreeHoursAnonymousSlopeMiBPerHour'],4.0,places=2)
        self.assertEqual(result['referenceTrendSignal'],'within_reference_unverified')
        self.assertEqual(result['gapCounters']['binance']['observedDelta'],0)
        self.assertFalse(result['releaseApproved'])

    def test_unhealthy_or_unknown_application_health_invalidates_observation(self):
        for mutation in ('false', 'missing', 'missing_healthz'):
            rows=samples()
            if mutation=='false': rows[20]['healthz']['ok']=False
            elif mutation=='missing': del rows[20]['healthz']['ok']
            else: del rows[20]['healthz']
            result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
            with self.subTest(mutation=mutation):
                self.assertNotEqual(result['observationState'],'complete')
                self.assertIn('application_health_unknown_or_unhealthy',result['reasons'])
                self.assertLess(result['validSamples'],1441)
                self.assertFalse(result['releaseApproved'])

    def test_growth_and_gap_changes_are_signaled_not_automatically_approved(self):
        rows=samples()
        for row in rows:
            change=int(row['index']/60*20*1024*1024)
            row['memory']['anonymousBytes']+=change
            row['pair']['sources']['binance']['gaps']=3 if row['index']>=1000 else 1
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertEqual(result['referenceTrendSignal'],'exceeds_reference')
        self.assertAlmostEqual(result['lastThreeHoursAnonymousSlopeMiBPerHour'],24.0,places=2)
        self.assertEqual(result['gapCounters']['binance']['observedDelta'],2)
        self.assertFalse(result['releaseApproved'])
        self.assertEqual(result['sameLoadState'],'unverified')

    def test_slope_uses_elapsed_time_when_sample_interval_changes(self):
        for first_interval, second_interval in ((90, 30), (30, 90)):
            rows=samples()
            start=datetime.datetime.fromisoformat(rows[0]['at'])
            elapsed=0
            for i,row in enumerate(rows):
                if i: elapsed += first_interval if i<=720 else second_interval
                row['at']=(start+datetime.timedelta(seconds=elapsed)).isoformat()
                amount=int((1000+6*elapsed/3600)*1024*1024)
                for key in ('currentBytes','anonymousBytes','workingSetBytes'):row['memory'][key]=amount
            result=module.evaluate(rows,now=start+datetime.timedelta(seconds=elapsed))
            with self.subTest(first_interval=first_interval):
                self.assertAlmostEqual(result['warmHourlyMedianSlopeMiBPerHour'],6.0,places=2)
                self.assertEqual(result['referenceTrendSignal'],'exceeds_reference')
                self.assertFalse(result['releaseApproved'])

    def test_hour_has_to_elapse_before_it_can_be_complete(self):
        rows=samples(120)
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']),warmup_hours=0)
        self.assertEqual(result['warmFullHours'],1)
        self.assertIsNone(result['warmHourlyMedianSlopeMiBPerHour'])
        self.assertEqual(result['referenceTrendSignal'],'unknown')

    def test_recent_three_hours_uses_clock_window_not_181_records(self):
        rows=samples(361)
        start=datetime.datetime.fromisoformat(rows[0]['at'])
        for i,row in enumerate(rows):
            elapsed=i*90
            row['at']=(start+datetime.timedelta(seconds=elapsed)).isoformat()
            amount=int((1000+30*max(0,elapsed-6*3600)/3600)*1024*1024)
            for key in ('currentBytes','anonymousBytes','workingSetBytes'):row['memory'][key]=amount
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertAlmostEqual(result['lastThreeHoursAnonymousSlopeMiBPerHour'],30.0,places=2)

    def test_incomplete_period_is_collecting(self):
        rows=samples(180)
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertEqual(result['observationState'],'collecting')
        self.assertFalse(result['releaseApproved'])

    def test_rounded_span_does_not_hide_short_of_24_hours(self):
        rows=samples()
        last=datetime.datetime.fromisoformat(rows[-1]['at'])-datetime.timedelta(seconds=1)
        rows[-1]['at']=last.isoformat()
        result=module.evaluate(rows,now=last)
        self.assertEqual(result['spanHours'],24.0)
        self.assertEqual(result['spanSeconds'],86_399.0)
        self.assertFalse(result['durationRequirementMet'])
        self.assertTrue(result['sampleCountRequirementMet'])
        self.assertEqual(result['observationState'],'collecting')

    def test_unknown_gap_restart_and_oom_are_not_healthy(self):
        for change in ('unknown','missing_index','restart','oom'):
            rows=samples()
            if change=='unknown': rows[20]['sameGeneration']=None
            if change=='missing_index': rows.pop(20)
            if change=='restart': rows[20]['restart']=1
            if change=='oom': rows[20]['memory']['memoryEvents']['oom_kill']=1
            with self.subTest(change=change):
                result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
                self.assertNotEqual(result['observationState'],'complete')
                self.assertFalse(result['releaseApproved'])

    def test_readiness_must_be_observed_in_every_sample(self):
        for mutation in ('missing','not_ready','runtime_unknown','storage_unknown'):
            rows=samples()
            if mutation=='missing': del rows[20]['ready']
            elif mutation=='not_ready': rows[20]['ready']['ok']=False
            elif mutation=='runtime_unknown': rows[20]['ready']['runtime']=None
            else: rows[20]['ready']['storage']=None
            result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
            with self.subTest(mutation=mutation):
                self.assertEqual(result['observationState'],'needs_review')
                self.assertIn('readiness_unknown_or_not_ready',result['reasons'])
                self.assertLess(result['validSamples'],1441)

    def test_missing_changed_or_invalid_memory_limit_is_not_complete(self):
        for mutation in ('missing','zero','changed','above_limit','status_unknown'):
            rows=samples()
            if mutation=='missing': del rows[20]['memory']['limitBytes']
            elif mutation=='zero': rows[20]['memory']['limitBytes']=0
            elif mutation=='changed': rows[20]['memory']['limitBytes']=3*1024**3
            elif mutation=='above_limit': rows[20]['memory']['currentBytes']=5*1024**3
            else: rows[20]['memory']['status']='unknown'
            result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
            with self.subTest(mutation=mutation):
                self.assertEqual(result['observationState'],'needs_review')
                self.assertLess(result['validSamples'],1441)
                self.assertFalse(result['releaseApproved'])

    def test_stale_future_or_disconnected_source_is_not_complete(self):
        rows=samples()
        now=datetime.datetime.fromisoformat(rows[-1]['at'])
        self.assertNotEqual(module.evaluate(rows,now=now+datetime.timedelta(minutes=5))['observationState'],'complete')
        self.assertNotEqual(module.evaluate(rows,now=now-datetime.timedelta(seconds=10))['observationState'],'complete')
        rows[10]['pair']['sources']['bitfinex']['connected']=False
        result=module.evaluate(rows,now=now)
        self.assertEqual(result['disconnectedSamples']['bitfinex'],1)
        self.assertFalse(result['releaseApproved'])

    def test_missing_memory_clock_discontinuity_and_gap_reset_are_unknown(self):
        rows=samples()
        rows[20]['memory']['anonymousBytes']=None
        rows[21]['at']=rows[20]['at']
        rows[30]['pair']['sources']['binance']['gaps']=0
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertEqual(result['observationState'],'needs_review')
        self.assertLess(result['validSamples'],result['totalSamples'])
        self.assertIn('memory_unknown',result['reasons'])
        self.assertIn('timestamp_gap_or_clock_change',result['reasons'])
        self.assertEqual(result['gapCounters']['binance']['counterState'],'unknown')
        self.assertIsNone(result['gapCounters']['binance']['observedDelta'])

    def test_cli_rejects_oversized_or_invalid_json_without_report(self):
        for raw in (b'x\n', b' '* (module.MAX_INPUT_BYTES+1)):
            result=subprocess.run([sys.executable,str(path)],input=raw,capture_output=True,timeout=10)
            self.assertEqual(result.returncode,2)
            self.assertEqual(result.stdout,b'')

    def test_sensitivity_shows_all_assumptions_and_cannot_choose_a_pass(self):
        rows=samples()
        for row in rows:
            amount=int((1000+min(row['index'],360)/60*80)*1024*1024)
            row['memory']['anonymousBytes']=amount
            row['memory']['currentBytes']=amount
            row['memory']['workingSetBytes']=amount
        result=module.evaluate_sensitivity(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        self.assertEqual([r['warmupHoursAssumed'] for r in result['comparisons']],[3,6,9])
        self.assertEqual(result['comparisons'][0]['referenceTrendSignal'],'exceeds_reference')
        self.assertEqual(result['comparisons'][1]['referenceTrendSignal'],'within_reference_unverified')
        self.assertEqual(result['warmupSelectionState'],'not_pre_registered')
        self.assertFalse(result['releaseApproved'])

    def test_source_time_relation_keeps_future_and_missing_unknown(self):
        rows=samples(3)
        at=int(datetime.datetime.fromisoformat(rows[0]['at']).timestamp()*1000)
        rows[0]['pair']['sources']['bitfinex']['lastSourceAtMs']=at-45_000
        rows[1]['pair']['sources']['bitfinex']['lastSourceAtMs']=at+62_000
        result=module.evaluate(rows,now=datetime.datetime.fromisoformat(rows[-1]['at']))
        times=result['sourceTimeRelations']['bitfinex']
        self.assertEqual(times['nonnegativeDifferenceSamples'],1)
        self.assertEqual(times['sampleAtLeast30SecondsAfterSourceSamples'],1)
        self.assertEqual(times['maxNonnegativeDifferenceSeconds'],45.0)
        self.assertEqual(times['sourceAfterSampleAtSamples'],1)
        self.assertEqual(times['unknownSamples'],1)
        self.assertEqual(result['sourceTimeRelationState'],'unverified_clocks_and_non_atomic_sample')
        self.assertFalse(result['releaseApproved'])

    def test_first_day_window_survives_longer_observer_history(self):
        rows=samples(1501)
        raw=''.join(json.dumps(row)+'\n' for row in rows).encode()
        full=subprocess.run([sys.executable,str(path)],input=raw,capture_output=True,timeout=10)
        self.assertEqual(full.returncode,2)
        selected=subprocess.run([sys.executable,str(path),'--first-24h'],input=raw,capture_output=True,timeout=10)
        self.assertEqual(selected.returncode,0)
        report=json.loads(selected.stdout)
        self.assertEqual(report['totalSamples'],1441)
        self.assertEqual(report['inputSelection'],'first_day_minimum_1441_samples')
        self.assertFalse(report['laterSamplesExamined'])
        self.assertFalse(report['releaseApproved'])

        too_long=subprocess.run([sys.executable,str(path),'--first-24h'],
                                input=b'x'*(module.MAX_INPUT_BYTES+1),capture_output=True,timeout=10)
        self.assertEqual(too_long.returncode,2)
        self.assertEqual(too_long.stdout,b'')
        sensitivity=subprocess.run([sys.executable,str(path),'--first-24h','--sensitivity'],
                                   input=raw,capture_output=True,timeout=10)
        self.assertEqual(sensitivity.returncode,0)
        comparison=json.loads(sensitivity.stdout)
        self.assertFalse(comparison['laterSamplesExamined'])
        self.assertEqual(len(comparison['comparisons']),3)

    def test_first_day_includes_next_sample_when_clock_jitter_shortens_span(self):
        rows=samples(1442)
        rows[0]['at']=(datetime.datetime.fromisoformat(rows[0]['at'])+datetime.timedelta(seconds=2)).isoformat()
        raw=''.join(json.dumps(row)+'\n' for row in rows).encode()
        result=subprocess.run([sys.executable,str(path),'--first-24h'],input=raw,capture_output=True,timeout=10)
        self.assertEqual(result.returncode,0)
        report=json.loads(result.stdout)
        self.assertEqual(report['totalSamples'],1442)
        self.assertGreaterEqual(report['spanHours'],24.0)
        self.assertFalse(report['releaseApproved'])

if __name__=='__main__': unittest.main()

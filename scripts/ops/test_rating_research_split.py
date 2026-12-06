import importlib.util
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest

path=Path(__file__).with_name('rating_research_split.py')
spec=importlib.util.spec_from_file_location('rating_research_split',path) if path.exists() else None
module=importlib.util.module_from_spec(spec) if spec else None
if spec:spec.loader.exec_module(module)

def row(i,t,cluster=None,**changes):
    result={'eventId':f'e{i}','decisionId':f'd{i}','clusterId':cluster or f'c{i}',
        'symbol':'BTC','sourcePolicy':'binance_perp_v1','gradeVersion':'grade_v1',
        'labelVersion':'label_v1','clusterVersion':'cluster_v1','horizonMs':100,'decisionAtMs':t,
        'clusterKnownAtMs':t,'qualificationKnownAtMs':t,'qualified':True,
        'windows':[{'windowMs':10,'startMs':t-10,'endMs':t,'availableAtMs':t}],
        'labelEndMs':t+100,'labelAvailableAtMs':t+100}
    result.update(changes);return result

class ResearchSplitTests(unittest.TestCase):
    def split(self,rows,**options):
        self.assertIsNotNone(module,'research split module missing')
        args={'test_start_ms':1000,'test_end_ms':2000,'as_of_ms':2500,'embargo_ms':10,'truncated':False}
        args.update(options)
        return module.build_split(rows,**args)

    def cli(self, raw, *args):
        return subprocess.run([sys.executable,str(path),*args],input=raw,capture_output=True,timeout=10)

    def test_whitespace_identity_variants_cannot_inflate_samples(self):
        for key in ("eventId", "decisionId", "clusterId", "symbol", "sourcePolicy", "gradeVersion", "labelVersion", "clusterVersion"):
            with self.subTest(key=key):
                record=row(1,100);record[key]=" "+record[key]
                with self.assertRaises(ValueError): self.split([record])
        first=row(1,100);second=row(2,200,eventId="e1 ")
        with self.assertRaises(ValueError): self.split([first,second])

    def test_cli_binds_output_to_exact_supplied_bytes(self):
        document={'rows':[row(1,100)],'testStartMs':1000,'testEndMs':2000,
                  'asOfMs':2500,'embargoMs':10,'truncated':False}
        raw=json.dumps(document).encode('utf8')
        result=self.cli(raw)
        self.assertEqual(result.returncode,0,result.stderr)
        output=json.loads(result.stdout)
        self.assertEqual(output['inputSha256'],hashlib.sha256(raw).hexdigest())
        self.assertEqual(output['inputBytes'],len(raw))
        self.assertEqual(output['inputDigestScope'],'exact_input_bytes_not_provenance_or_coverage')
        changed=self.cli(raw+b' ')
        self.assertEqual(changed.returncode,0,changed.stderr)
        self.assertNotEqual(json.loads(changed.stdout)['inputSha256'],output['inputSha256'])

    def test_cli_rejects_duplicate_keys_and_nonfinite_values_without_output(self):
        valid={'rows':[row(1,100)],'testStartMs':1000,'testEndMs':2000,
               'asOfMs':2500,'embargoMs':10,'truncated':False}
        nested=json.dumps(valid).replace('"eventId": "e1"','"eventId": "e1", "eventId": "e2"').encode('utf8')
        overflow=json.dumps(valid).replace('"eventId": "e1"','"unused": 1e999, "eventId": "e1"').encode('utf8')
        for raw in (b'{"rows":[],"rows":[],"testStartMs":1000,"testEndMs":2000,"asOfMs":2500,"embargoMs":10,"truncated":false}',
                    b'{"rows":[],"testStartMs":1000,"testEndMs":2000,"asOfMs":2500,"embargoMs":10,"truncated":false,"unused":NaN}',nested,overflow):
            with self.subTest(raw=raw):
                result=self.cli(raw)
                self.assertEqual(result.returncode,2)
                self.assertEqual(result.stdout,b'')

    def test_opt_in_bundle_retains_exact_input_and_verifies_recomputation(self):
        document={'rows':[row(1,100,qualified=False,extraEvidence='retained')],
                  'testStartMs':1000,'testEndMs':2000,'asOfMs':2500,'embargoMs':10,'truncated':False}
        raw=json.dumps(document,indent=2).encode('utf8')+b'\n'
        result=self.cli(raw,'--bundle')
        self.assertEqual(result.returncode,0,result.stderr)
        bundle=json.loads(result.stdout)
        self.assertEqual(bundle['artifactType'],'rating_research_input_bundle_v1')
        self.assertEqual(base64.b64decode(bundle['rawInputBase64'],validate=True),raw)
        self.assertFalse(bundle['trainingFeatureEligible'])
        self.assertEqual(bundle['split']['inputSha256'],hashlib.sha256(raw).hexdigest())
        verified=self.cli(result.stdout,'--verify-bundle')
        self.assertEqual(verified.returncode,0,verified.stderr)
        self.assertEqual(json.loads(verified.stdout)['state'],'verified_recomputation_only')
        bundle['split']['sourceRows']=99
        tampered=self.cli(json.dumps(bundle).encode('utf8'),'--verify-bundle')
        self.assertEqual(tampered.returncode,2)
        self.assertEqual(tampered.stdout,b'')

    def test_bundle_rejects_tampered_raw_input_and_unknown_arguments(self):
        document={'rows':[],'testStartMs':1000,'testEndMs':2000,
                  'asOfMs':2500,'embargoMs':10,'truncated':False}
        raw=json.dumps(document).encode('utf8')
        bundle=json.loads(self.cli(raw,'--bundle').stdout)
        bundle['rawInputBase64']=base64.b64encode(raw+b' ').decode('ascii')
        bad=self.cli(json.dumps(bundle).encode('utf8'),'--verify-bundle')
        self.assertEqual(bad.returncode,2)
        self.assertEqual(bad.stdout,b'')

    def test_bundle_separates_future_raw_evidence_from_research_view(self):
        document={'rows':[row(1,1200,labelAvailableAtMs=2600)],'testStartMs':1000,
                  'testEndMs':2000,'asOfMs':2500,'embargoMs':10,'truncated':False}
        raw=json.dumps(document).encode('utf8')
        bundle=json.loads(self.cli(raw,'--bundle').stdout)
        self.assertIsNone(bundle['split']['candidateManifest'][0]['labelAvailableAtMs'])
        self.assertEqual(json.loads(base64.b64decode(bundle['rawInputBase64']))['rows'][0]['labelAvailableAtMs'],2600)
        self.assertFalse(bundle['trainingFeatureEligible'])
        bundle['split']['sourceRows']=True
        result=self.cli(json.dumps(bundle).encode('utf8'),'--verify-bundle')
        self.assertEqual(result.returncode,2)
        self.assertEqual(result.stdout,b'')
        bad=self.cli(raw,'--unexpected')
        self.assertEqual(bad.returncode,2)
        self.assertEqual(bad.stdout,b'')

    def test_one_hundred_overlapping_decisions_are_one_cluster_primary(self):
        rows=[row(i,100+i,'same') for i in range(100)]
        result=self.split(rows)
        self.assertEqual(result['sourceRows'],100)
        self.assertEqual(result['uniqueClusters'],1)
        self.assertEqual([x['decisionId'] for x in result['train']],['d0'])
        self.assertEqual(result['trainUpgrades'],99)
        self.assertIsNone(result['independentSampleCount'])
        self.assertFalse(result['populationComplete'])

    def test_future_cluster_membership_never_crosses_train_and_test(self):
        result=self.split([row(1,100,'same'),row(2,1100,'same',qualified=False)])
        self.assertEqual(result['train'],[])
        self.assertEqual(result['excludedCrossSplitClusters'],1)
        self.assertEqual(result['test'],[])

    def test_straddling_cluster_is_excluded_from_both_samples(self):
        result=self.split([row(1,100,'same'),row(2,1100,'same')])
        self.assertEqual(result['train'],[])
        self.assertEqual(result['test'],[])
        self.assertEqual(result['excludedCrossSplitClusters'],1)

    def test_mixed_horizons_cannot_be_counted_as_one_sample(self):
        with self.assertRaises(ValueError):
            self.split([row(1,100),row(2,200,horizonMs=200,labelEndMs=400,labelAvailableAtMs=400)])

    def test_embargo_purges_closed_interval_and_unavailable_labels(self):
        rows=[row(1,890,labelEndMs=990,labelAvailableAtMs=990),
              row(2,100,labelEndMs=200,labelAvailableAtMs=991),
              row(3,100,labelEndMs=200,labelAvailableAtMs=500),row(4,1200)]
        result=self.split(rows)
        self.assertEqual([x['decisionId'] for x in result['train']],['d3'])
        self.assertEqual([x['decisionId'] for x in result['test']],['d4'])
        self.assertEqual(result['trainPurgedInterval'],1)
        self.assertEqual(result['trainLabelUnavailable'],1)

    def test_first_qualified_decision_is_not_replaced_by_later_label(self):
        result=self.split([row(1,100,'a',labelAvailableAtMs=None),row(2,200,'a')])
        self.assertEqual(result['train'],[])
        self.assertEqual(result['trainLabelUnavailable'],1)
        self.assertEqual(result['trainUpgrades'],1)

    def test_missing_test_outcome_is_explicit_and_keeps_candidate(self):
        result=self.split([row(1,1200,labelAvailableAtMs=None),row(2,1300,labelAvailableAtMs=2600)])
        self.assertEqual(len(result['test']),2)
        self.assertTrue(all(x['outcomeAvailable'] is False for x in result['test']))
        self.assertEqual(result['testLabelUnavailable'],2)

    def test_overlapping_windows_stay_separate_with_no_volume_sum(self):
        windows=[{'windowMs':300000,'startMs':600000,'endMs':900000,'availableAtMs':900000},
                 {'windowMs':900000,'startMs':0,'endMs':900000,'availableAtMs':900000}]
        result=self.split([row(1,900000,windows=windows)],test_start_ms=1000000,
                          test_end_ms=1100000,as_of_ms=1200000)
        self.assertEqual(result['train'][0]['windows'],windows)
        self.assertNotIn('volumeSum',result['train'][0])

    def test_unqualified_and_unrated_candidates_remain_in_coverage_counts(self):
        result=self.split([row(1,100,qualified=False),row(2,200)])
        self.assertEqual(result['sourceRows'],2)
        self.assertEqual(result['unqualifiedRows'],1)
        self.assertEqual(result['uniqueClusters'],2)
        self.assertEqual([x['decisionId'] for x in result['train']],['d2'])
        self.assertIsNone(result['weightedSampleCount'])

    def test_candidate_manifest_retains_every_candidate_and_selection_reason(self):
        rows=[row(1,100,'cross'),row(2,1100,'cross',qualified=False),
              row(3,200,'train'),row(4,300,'train'),row(5,890,'purged'),
              row(6,100,'missing',labelAvailableAtMs=None),row(7,1200,'test',labelAvailableAtMs=None),
              row(8,1300,'test'),row(9,400,'unqualified',qualified=False)]
        result=self.split(rows)
        manifest=result['candidateManifest']
        self.assertEqual(len(manifest),len(rows))
        by_id={item['decisionId']:item for item in manifest}
        self.assertEqual(set(by_id),{r['decisionId'] for r in rows})
        expected={'d1':'excluded_cross_split','d2':'excluded_cross_split',
                  'd3':'train_selected','d4':'train_upgrade','d5':'train_purged_interval',
                  'd6':'train_label_unavailable','d7':'test_selected_outcome_unavailable',
                  'd8':'test_upgrade','d9':'unqualified'}
        self.assertEqual({k:v['disposition'] for k,v in by_id.items()},expected)
        self.assertFalse(by_id['d2']['qualified'])
        self.assertEqual(result['candidateManifestProvenance'],'caller_asserted_not_population_proof')
        self.assertEqual(result['candidateManifestScope'],'selection_fields_only_not_a_frozen_raw_dataset')

    def test_manifest_handles_empty_input_and_selected_test_sample(self):
        self.assertEqual(self.split([])['candidateManifest'], [])
        r=self.split([row(1,1200)])
        self.assertEqual(r['candidateManifest'][0]['disposition'],'test_selected')
        self.assertTrue(r['test'][0]['outcomeAvailable'])

    def test_manifest_does_not_expose_label_availability_after_relevant_cutoff(self):
        result=self.split([row(1,100,labelAvailableAtMs=991),row(2,1200,labelAvailableAtMs=2600),
                           row(3,1300,labelAvailableAtMs=1400)])
        items={x['decisionId']:x for x in result['candidateManifest']}
        self.assertIsNone(items['d1']['labelAvailableAtMs'])
        self.assertIsNone(items['d2']['labelAvailableAtMs'])
        self.assertEqual(items['d3']['labelAvailableAtMs'],1400)
        self.assertEqual(items['d1']['disposition'],'train_label_unavailable')
        self.assertEqual(items['d2']['disposition'],'test_selected_outcome_unavailable')

    def test_future_or_duplicate_window_evidence_is_rejected(self):
        w={'windowMs':10,'startMs':90,'endMs':100,'availableAtMs':101}
        with self.assertRaises(ValueError):self.split([row(1,100,windows=[w])])
        w['availableAtMs']=100
        with self.assertRaises(ValueError):self.split([row(1,100,windows=[w,w])])

    def test_rejects_truncation_mixed_versions_and_duplicate_events(self):
        a=row(1,100)
        for rows,opts in [([a],{'truncated':True}),([a,{**row(2,200),'gradeVersion':'v2'}],{}),
                          ([a,{**row(2,200),'eventId':'e1'}],{}),
                          ([a,{**row(2,200),'decisionId':'d1'}],{})]:
            with self.subTest(rows=rows,opts=opts):
                with self.assertRaises(ValueError):self.split(rows,**opts)

    def test_future_evidence_and_invalid_ranges_are_rejected(self):
        for bad in [row(1,100,clusterKnownAtMs=101),row(1,100,qualificationKnownAtMs=101),
                    row(1,100,labelEndMs=99),row(1,100,labelAvailableAtMs=199),
                    row(1,100,qualified=1),row(1,100,decisionAtMs=True)]:
            with self.subTest(row=bad):
                with self.assertRaises(ValueError):self.split([bad])
        with self.assertRaises(ValueError):self.split([row(1,100)],as_of_ms=1500)

if __name__=='__main__':unittest.main()

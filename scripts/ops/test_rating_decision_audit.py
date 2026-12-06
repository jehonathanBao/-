import hashlib,importlib.util,json,sqlite3,subprocess,sys,tempfile,unittest
from pathlib import Path

p=Path(__file__).with_name('rating_decision_audit.py')
spec=importlib.util.spec_from_file_location('rating_decision_audit',p) if p.exists() else None
module=importlib.util.module_from_spec(spec) if spec else None
if spec:spec.loader.exec_module(module)

def digest(value):return hashlib.sha256(value.encode('utf8')).hexdigest()
def fixture(path=':memory:'):
 c=sqlite3.connect(path)
 for table in ('contract_whale_signals','contract_whale_signal_archive','contract_whale_signal_permanent'):
  c.execute(f'CREATE TABLE {table}(signal_id TEXT PRIMARY KEY,ts INTEGER,symbol TEXT,market_type TEXT)')
 c.executescript('''CREATE TABLE contract_event_impact_grades(event_id TEXT,grade_version TEXT,episode_id TEXT,symbol TEXT,grade TEXT,state TEXT,reason_codes_json TEXT,evidence_json TEXT,assessed_at_ms INTEGER,PRIMARY KEY(event_id,grade_version));
 CREATE TABLE contract_volume_decision_ledger(event_id TEXT,grade_version TEXT,episode_id TEXT,symbol TEXT,grade TEXT,assessment_state TEXT,assessed_at_ms INTEGER,source_event_ms INTEGER,source_cutoff_ms INTEGER,received_at_ms INTEGER,feature_available_at_ms INTEGER,decision_at_ms INTEGER,decision_clock_status TEXT,published_at_ms INTEGER,notification_enqueued_at_ms INTEGER,notification_sent_at_ms INTEGER,evidence_sha256 TEXT,reason_codes_sha256 TEXT,recorded_at_ms INTEGER,PRIMARY KEY(event_id,grade_version));
 CREATE TABLE contract_event_impact_aliases(alias_id TEXT,grade_version TEXT,episode_id TEXT,projection_event_id TEXT,source_event_id TEXT,updated_at_ms INTEGER,PRIMARY KEY(alias_id,grade_version));
 CREATE TABLE contract_whale_event_tape_aliases(source_signal_id TEXT PRIMARY KEY,delivery_signal_id TEXT);
 CREATE TABLE contract_whale_discord_outbox(signal_id TEXT PRIMARY KEY,status TEXT,created_at INTEGER,sent_at INTEGER);''')
 c.execute("INSERT INTO contract_whale_signals VALUES('event','1000','BTC','perp')")
 c.execute("INSERT INTO contract_event_impact_grades VALUES('event','policy','episode','BTC','A','confirmed','[]','{}',1050)")
 c.execute("INSERT INTO contract_volume_decision_ledger VALUES('event','policy','episode','BTC','A','confirmed',1050,1000,1001,NULL,NULL,1100,'unverified_wall_clock',NULL,NULL,NULL,?,?,1100)",(digest('{}'),digest('[]')))
 c.commit();return c

class DecisionAuditTests(unittest.TestCase):
 def audit(self,c,**kw):
  self.assertIsNotNone(module,'decision audit missing')
  return module.inspect_decision(c,'event','policy',now_ms=2000,**kw)
 def test_consistent_freeze_does_not_invent_strict_replay(self):
  c=fixture();v=self.audit(c)
  self.assertEqual(v['source']['state'],'present')
  self.assertEqual(v['decision']['state'],'selected_fields_match_unverified')
  self.assertIsNone(v['decision']['grade'])
  self.assertEqual(v['decision']['recordedGrade'],'A')
  self.assertEqual(v['decision']['gradeValidation'],'not_performed')
  self.assertEqual(v['decision']['checkScope'],'selected_identity_time_and_hashes_only')
  self.assertEqual(v['source']['validation'],'identity_columns_only')
  self.assertEqual(v['projection']['state'],'not_recorded')
  self.assertEqual(v['projection']['checkScope'],'grade_alias_exact_identity_only')
  self.assertEqual(v['projection']['pageState'],'not_checked')
  self.assertEqual(v['strictReplay']['state'],'unavailable')
  self.assertIn('feature_available_time_unknown',v['strictReplay']['reasons'])
  self.assertIn('clock_unverified',v['strictReplay']['reasons'])
  self.assertIn('source_payload_and_canonical_grade_unverified',v['strictReplay']['reasons'])
  self.assertNotIn('\"event\"',json.dumps(v));self.assertNotIn('\"policy\"',json.dumps(v))
  self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0)
 def test_tampering_or_source_mismatch_never_exposes_a_trusted_grade(self):
  for sql in ("UPDATE contract_event_impact_grades SET evidence_json='{\"tampered\":1}'", "UPDATE contract_whale_signals SET ts=1001"):
   with self.subTest(sql=sql):
    c=fixture();c.execute(sql);c.commit();v=self.audit(c)
    self.assertEqual(v['decision']['state'],'conflicted');self.assertIsNone(v['decision']['grade'])
 def test_unwitnessed_and_orphan_records_never_become_current_decisions(self):
  c=fixture();c.execute('DELETE FROM contract_volume_decision_ledger');c.commit()
  v=self.audit(c);self.assertEqual(v['decision']['state'],'legacy_unwitnessed');self.assertIsNone(v['decision']['grade'])
  self.assertIn('clock_unverified',v['strictReplay']['reasons'])
  self.assertIn('source_received_time_unknown',v['strictReplay']['reasons'])
  self.assertIn('feature_available_time_unknown',v['strictReplay']['reasons'])
  c=fixture();c.execute('DELETE FROM contract_event_impact_grades');c.commit()
  v=self.audit(c);self.assertEqual(v['decision']['state'],'orphan_ledger');self.assertIsNone(v['decision']['grade'])
 def test_impossible_decision_times_are_not_marked_matching(self):
  for sql in ("UPDATE contract_volume_decision_ledger SET decision_at_ms=1200", "UPDATE contract_volume_decision_ledger SET decision_clock_status='verified'"):
   with self.subTest(sql=sql):
    c=fixture();c.execute(sql);c.commit();v=self.audit(c)
    self.assertEqual(v['decision']['state'],'conflicted');self.assertIsNone(v['decision']['recordedGrade'])

 def test_conflicting_tiers_are_not_combined(self):
  c=fixture();c.execute("INSERT INTO contract_whale_signal_archive VALUES('event',999,'BTC','perp')");c.commit()
  v=self.audit(c);self.assertEqual(v['source']['state'],'conflicted');self.assertIsNone(v['decision']['grade'])
 def test_outbox_alias_only_is_not_a_verified_grade_delivery(self):
  c=fixture();c.execute("INSERT INTO contract_whale_event_tape_aliases VALUES('event','delivery')")
  c.execute("INSERT INTO contract_whale_discord_outbox VALUES('delivery','sent',1200,1300)");c.commit()
  v=self.audit(c);self.assertEqual(v['delivery']['state'],'recorded_sent')
  self.assertEqual(v['delivery']['gradeAssociation'],'unverified_source_alias_only')
  self.assertEqual(v['delivery']['sentAtMs'],1300)
  self.assertEqual(v['strictReplay']['state'],'unavailable')
 def test_delivery_time_order_is_explicit_but_does_not_verify_delivery(self):
  c=fixture();c.execute("INSERT INTO contract_whale_event_tape_aliases VALUES('event','delivery')")
  c.execute("INSERT INTO contract_whale_discord_outbox VALUES('delivery','sent',800,900)");c.commit()
  d=self.audit(c)['delivery']
  self.assertEqual(d['state'],'recorded_sent')
  self.assertEqual(d['gradeAssociation'],'unverified_source_alias_only')
  self.assertEqual(d['sourceTimeOrder'],'before_source_event')
  self.assertEqual(d['decisionTimeOrder'],'before_decision')
  self.assertEqual(d['timeComparisonBasis'],'unverified_clocks')
  c.execute("UPDATE contract_whale_discord_outbox SET created_at=1200,sent_at=1300");c.commit()
  d=self.audit(c)['delivery']
  self.assertEqual(d['sourceTimeOrder'],'at_or_after_source_event')
  self.assertEqual(d['decisionTimeOrder'],'at_or_after_decision')
  self.assertEqual(d['gradeAssociation'],'unverified_source_alias_only')
 def test_delivery_time_comparison_stays_unknown_when_evidence_is_missing(self):
  c=fixture();c.execute("INSERT INTO contract_whale_discord_outbox VALUES('event','sent',1200,1300)")
  c.execute('DELETE FROM contract_whale_signals');c.commit()
  d=self.audit(c)['delivery'];self.assertEqual(d['sourceTimeOrder'],'unknown');self.assertEqual(d['decisionTimeOrder'],'unknown')
  c=fixture();c.execute("INSERT INTO contract_whale_discord_outbox VALUES('event','pending',1200,NULL)");c.commit()
  d=self.audit(c)['delivery'];self.assertEqual(d['sourceTimeOrder'],'unknown');self.assertEqual(d['decisionTimeOrder'],'unknown')
 def test_alias_record_is_not_page_evidence(self):
  c=fixture();c.execute("INSERT INTO contract_event_impact_aliases VALUES('event','policy','episode','display','event',1150)");c.commit()
  projection=self.audit(c)['projection']
  self.assertEqual(projection['state'],'alias_recorded_ui_unverified')
  self.assertEqual(projection['checkScope'],'grade_alias_exact_identity_only')
  self.assertEqual(projection['pageState'],'not_checked')
 def test_future_receipt_is_not_reported_as_valid(self):
  c=fixture();c.execute("INSERT INTO contract_whale_discord_outbox VALUES('event','sent',1200,3000)");c.commit()
  v=self.audit(c);self.assertEqual(v['delivery']['state'],'inconsistent_time');self.assertIsNone(v['delivery']['sentAtMs'])
 def test_missing_source_and_unknown_identity_are_fail_closed(self):
  c=fixture();c.execute('DELETE FROM contract_whale_signals');c.commit()
  v=self.audit(c);self.assertEqual(v['source']['state'],'missing');self.assertIsNone(v['decision']['grade'])
  with self.assertRaises(ValueError):module.inspect_decision(c,' ','policy',now_ms=2000)
  with self.assertRaises(ValueError):module.inspect_decision(c,'event','x'*257,now_ms=2000)
 def test_brackets_and_escapes_inside_json_strings_are_not_counted_as_depth(self):
  c=fixture();payload=json.dumps({'label':'[{'*200+'\\\"'+'}]'*200})
  c.execute('UPDATE contract_event_impact_grades SET evidence_json=?',(payload,))
  c.execute('UPDATE contract_volume_decision_ledger SET evidence_sha256=?',(digest(payload),));c.commit()
  self.assertEqual(self.audit(c)['decision']['state'],'selected_fields_match_unverified')

 def test_deep_json_is_conflicted_without_crashing_or_exposing_payload(self):
  c=fixture();payload='{"v":'+'['*1500+'0'+']'*1500+'}'
  c.execute('UPDATE contract_event_impact_grades SET evidence_json=?',(payload,))
  c.execute('UPDATE contract_volume_decision_ledger SET evidence_sha256=?',(digest(payload),));c.commit()
  v=self.audit(c);self.assertEqual(v['decision']['state'],'conflicted')
  self.assertIsNone(v['decision']['recordedGrade'])
  self.assertNotIn(payload,json.dumps(v))

 def test_cli_uses_a_read_only_file_and_does_not_echo_identifiers(self):
  with tempfile.TemporaryDirectory(prefix='audit-test-',dir=Path(__file__).resolve().parent) as directory:
   db=Path(directory)/'fixture.sqlite';c=fixture(str(db));c.close()
   before=hashlib.sha256(db.read_bytes()).hexdigest()
   result=subprocess.run([sys.executable,str(p),'--db',str(db),'--event-id','event','--grade-version','policy'],capture_output=True,text=True,timeout=5)
   self.assertEqual(result.returncode,0,result.stderr)
   value=json.loads(result.stdout);self.assertEqual(value['decision']['state'],'selected_fields_match_unverified')
   self.assertNotIn('"event"',result.stdout);self.assertNotIn('"policy"',result.stdout)
   self.assertEqual(hashlib.sha256(db.read_bytes()).hexdigest(),before)
   result=subprocess.run([sys.executable,str(p),'--db','relative.sqlite','--event-id','event','--grade-version','policy'],capture_output=True,text=True,timeout=5)
   self.assertEqual(result.returncode,2);self.assertEqual(result.stdout,'')

 def test_malformed_or_large_evidence_is_unavailable_not_zero(self):
  c=fixture();c.execute("UPDATE contract_event_impact_grades SET evidence_json=?",('x'*500000,));c.commit()
  with self.assertRaises(Exception):self.audit(c)
  self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0)

if __name__=='__main__':unittest.main()

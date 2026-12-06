# R54 offline combined qualification

Production remains restored R48. No R54 activation or acceptance window.

Candidate combines R49 current-generation WAL eligibility with R53 same-thread VM deadline checks. Original capacity, clocks, retention age, grades, notification policy and read-only boundary remain unchanged.

First compile failed due to missing test brace; second due to missing ContractWhaleRepo trait import. Both frozen compiler inputs and logs retained. No production actions.

Frozen 71be94a1ccce1b07a84eb99e3bdfc0f2d21e28aab50a86e118af66073c29df79 ran 12 actual public runtime ticks and failed all at price_copy/operation_failed, with ~930ms remaining. This is NOT evidence of budget failure or successful lease reuse. Source/history failures and overBudget stayed zero. Namespace 174706688, physical WAL 35258992, 1700 synthetic sources, 155700 first observations unchanged, independent writes 1336/1336 persisted. All original evidence is in .runtime/native-linux-builder-r54-qualification/price-copy-failure.

Cause traced in inputs::raw_price_copy: initial unarchived 2h/1s price history exceeded the unchanged 4096 per-copy guard. Upgrade-shaped fixture must already have archived prices, as intended. Added archived historical prices through public observe_prices, chunks <=4096, strictly at or before now-10000, retaining incremental raw tail and original timestamps. Frozen follow-up 35e9d125f357ad2cf919102bf95a469308d5669796b7f8e5a67c06824da61ebc.

Next: inspect complete records; reject source/history/context errors, skipped, overBudget, deferred capture/archive, changed first anchor, lost independent prefix, or absent lease lifecycle. This synthetic qualification never substitutes for original 1800s/5 clients/5s/11 gates/500ms production acceptance or natural strategy validation. 28-day evidence pending/unvalidated.


Clock assertion correction approved by independent reviewer: production records read_at=now+elapsed, not entry now. Frozen c3215dc33a170ef690f160f4a9e57593c06282515114a3c67db51b64bb15c0e3 verified persisted=lastRun.cutoff=source snapshot asOf, within input/measured bounds and strictly increasing. Release qualification exit0; independent analyzer admitted all 12 records with nonempty cases, unchanged first anchors, exact independent writes, no source/history/context errors/skips/overbudget, age releases >=2 and opens >=3. Original failed clock assertion preserved under clock-assertion-failure. This remains offline synthetic evidence. Full original regression and production release build now running from the same frozen inputs.

Independent read-only reviewer recomputed clocks/nonempty cases/error counters: bad0. Approved entering guarded release preparation only after same-frozen-input full regression/release, artifact/source scope/loader/pin review. No activation admission yet. Qualification covers upgrade with existing archived prices, not empty-database bootstrap, actual 3.7GB host file/JSON distribution/5HTTP clients remain production-window requirements.

Final original regressions: 47 groups / 1187 passed (611 unit + 576 integration), zero failed/ignored/filtered; additional release qualification 1 passed separately. Release exit0, 819 compiler inputs verified, source c3215dc33a170ef690f160f4a9e57593c06282515114a3c67db51b64bb15c0e3, binary a15601841a3b77d3ab4c8c806d7dc2959369c78ba25b765f0a6e5b0fc45d5239. Peak memory 8GiB, memory.events max33764/oom0/oom_kill0: actual build pressure retained, not zero-filled. Server upload14 hash verified; isolated actual loader passed, applicationStarted=false, productionModified=false, owned container removed. Authority validation adds matching qualification source/corpus and positive/wrong-source/unqualified tests; initial test fixture hardlink crossed volumes (Win17), corrected to copy. All21 control tests pass. Not activated yet.


## Actual activation and original acceptance in progress

Guarded prepare/build/activate exit0. Backend container 0431db93ce22851d618107791cbc74ab4338b3d6eceb27007c805c24816c0352, image sha256:6633b026ede3c541581fba16aef3e834d4103c6266ae538f6a24af4ab97d9cb7, PID3193085/startTicks45199160. Actual /proc/exe SHA matches a156..., health source c3215..., readOnly true, memory4GiB/total5GiB. Research/frontend guards passed. Authority transport refusals retained: local generated Python indentation; loader pretty/compact and authority CRLF/LF raw-byte mismatch. Pre-use rejected three generated authority files retained as .rejected-crlf with JSON-equality/hash proof, no runtime preparation had consumed them. Final10 evidence pins passed before first prepare.

Original acceptance protocol88629c38969a9e61ac2b72e3e64e768fab3407225dfeab9c48f82510c4d3a687, launcher12434ccc9504771f6ad6013162eb4bb973bfc39f3ca272798b3f285edef114cb; owner3194506/start45210484, runner3194507/start45210492. Exactly one launch, no recurring automation. Warmup10.48s ready. Full1800s/5clients/5s/11gates/500ms unchanged, no additional HTTP/SQL. Status reads existing files only.

At165.1s partial evidence already has context expiredButFresh4, producerP951157ms, overBudget13, writeSkipped9, contextstale30. Behavior170/170fresh, TOF170/170fresh; sampler66/66 persisted, errors/timeouts0. This candidate is NOT runtime accepted; whole original window continues without restart/limit change. At190s existing producer responses show capacity_preflight up to699ms plus source up to824ms exhausting1000ms combined budget; no inference that one sample is full-window distribution. Retention opened32/released32/unavailable0 demonstrates eligibility repair is active, does not establish overall performance.

Read-only reviewer found freshness TOCTOU allowed by implementation: route obtains now before snapshot clone/read lock, case traversal, diagnostic collection and serialization. Snapshot expiry compares the old caller time. Original probe checks after complete JSON load using current same-host clock; keep that gate. Expiry-at-entry branch exists and degrades stale; aggregate four anomalies do not identify exactly clone/lock/serialization/transport cause. Do not renew original evidence/firstSeen/expiry. Next diagnostic task after terminal collection: deterministic expiry-crossing regression and stage timing boundary; distinguish server-dispatch validation from end-receive expiry and avoid arbitrary expiry extension or gate reinterpretation.


## Terminal: NOT_ACCEPTED / NO_PROMOTION

All original1800 seconds completed; each route1800 requests; zero skipped. Eight original files retrieved/hash verified; original evaluator re-run locally:6/11, identity verified, owner/runner/group ended, no watchdog/cancel, all inputs unchanged. No second R54 window.

Producer P951319ms/max9388; context P95567.52/P991367.78,439stale/49expiredButFresh; behavior P95366.08/P99814.27,80stale; TOF P95295.95/P99702.44/allfresh. Source360checks/359valid/1unknown/p993531ms;718captured=718persisted,0overflow/0missing but1writeError/1writeTimeout. These failures are retained; no runtime acceptance or strategy promotion.

Exact new writer attribution: one behavior callback5077ms / shared lock5090ms: candidate_audit2756,hunter_cases2136,process41,controls55,pending87. These identify current R54 stages only, not retrospective proof for R45. Another transaction commit4184ms directly overlaps a sampler mutex wait2119ms. Event ring incomplete:1501distinct sampled events, last dropped1174. Read-preflight sample8902ms; final retention opened200/released200/unavailable0, so qualification defect fixed but not all costs. Max sampled memory.current3046617088/RSS1976884KiB; sampled max/OOM/kill events0. No causal percentage against different historic windows.

Decision: retain healthy R54 with explicit NOT_ACCEPTED/NO_PROMOTION while continuing repairs; do not mechanically return to also-rejected R48 and reintroduce reproducible cancellation/retention defects. Guarded rollback remains available if evidence shows identity/safety/persistent data-loss regression. Canonical grades, notifications and read-only boundary unchanged;28day strategy unvalidated. No recurring automation restored.

After terminal only, pinned R54 identity/config guards and parent/child shared release locks, bounded readonly probe SQLite3.46/MM1 confirmed MAX_MMAP_SIZE0x7fff0000. Same snapshot NS181780480 four times:0/map/map/0 wall142.5/165.1/157.8/152.1ms; actual mapping only2147418112 bytes of3770359808 mainfile. No observed gain for default-cap mapping; cannot reject mapping higher pages. Physical read bytes0. Unit1CPU/Nice10/256MiB/PrivateNetwork, actual1.227s; no production setting changes, same DB inode/dev and process after. Evidence.runtime/btc-trader-context-20261025-r55-mmap-probe/result.json. No production mmap change.

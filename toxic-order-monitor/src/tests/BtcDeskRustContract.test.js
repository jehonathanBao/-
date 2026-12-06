import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {describe,it,expect} from "vitest";
import {normalizeBtcDesk} from "../api/btcDesk.js";

// Produced by the Rust observer's synthetic contract export test. This checks
// real serialized Rust output, rather than a second hand-authored JS mock.
const snapshots=JSON.parse(readFileSync(resolve(process.cwd(),"../docs/reports/btc-desk-synthetic-dto-2026-10-25.json"),"utf8"));
describe("Rust observer to frontend contract",()=>{
 it.each(["fullHour","warmingUp","disabled"])("accepts the actual %s serialization",key=>{
  const d=normalizeBtcDesk(snapshots[key]);expect(d.version).toBe("btc_desk_v1");
  expect(d.quantityBasis).toBe("aggregate_total_q_including_rpi");expect(d.cvd.points.length).toBeLessThanOrEqual(62);
 });
 it("retains exact full-hour q totals and large/all CVD divergence",()=>{
  const d=normalizeBtcDesk(snapshots.fullHour);
  expect(d.windows.map(w=>w.all.netBtc)).toEqual([45,225,2700]);
  expect(d.cvd.points.at(-1)).toMatchObject({allBtc:2700,largeBtc:3600});
  expect(d.cvd.points[0]).toMatchObject({allBtc:0,largeBtc:0});
 });
 it("does not turn warmup or a stopped runtime into complete flow",()=>{
  expect(normalizeBtcDesk(snapshots.warmingUp).windows[0].status).toBe("warming_up");
  const disabled=normalizeBtcDesk(snapshots.disabled);expect(disabled.enabled).toBe(false);
  expect(disabled.windows.every(w=>w.status==="unavailable")).toBe(true);
 });
});

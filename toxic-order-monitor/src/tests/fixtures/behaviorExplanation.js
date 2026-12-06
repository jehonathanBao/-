// Synthetic only: use the actual Rust serde DTO, never a product runtime source.
import full from "../../../../tests/fixtures/behavior_explanation_full_synthetic_v1.json";
import {contextFixture} from "./traderContext.js";
export const BEHAVIOR_NOW=full.cases[0].clock.evidenceCutoffMs;
export const BEHAVIOR_CASE_IDS=full.cases.map(c=>c.id);
export function behaviorFixture(id="H1_confirmed") {
 const row=full.cases.find(c=>c.id===id);
 if(!row)throw new Error("unknown synthetic fixture");
 const snapshot=contextFixture(),at=row.clock.evidenceCutoffMs;
 return {...snapshot,serverTimeMs:at,asOfMs:at,evidenceCutoffMs:at,calculatedAtMs:at,publishedAtMs:at,expiresAtMs:at+15000,cases:[structuredClone(row.context)]};
}

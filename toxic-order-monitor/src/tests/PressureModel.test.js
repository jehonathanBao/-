import { describe, expect, it } from "vitest";
import { normalizePressure, appendPressure, pressureGeometry, pressureScale } from "../components/pressure-field/model.js";

const time = 1_788_840_000_000;
const snapshot = (buy = 80, sell = 20, extra = {}) => ({ symbol: "BTC", buyVolumeBtc: buy, sellVolumeBtc: sell, updatedAtMs: time, ...extra });

describe("real flow pressure model", () => {
  it("derives the boundary from amounts, not an untrusted supplied ratio", () => {
    expect(normalizePressure(snapshot(80, 20, { buyRatio: .1, netVolumeBtc: -100 }), "BTC"))
      .toMatchObject({ buy: 80, sell: 20, total: 100, delta: 60, buyRatio: .8, time, symbol: "BTC" });
  });
  it("preserves valid zero without a pretend neutral trade", () => {
    expect(normalizePressure(snapshot(0, 0), "BTC")).toMatchObject({ total: 0, delta: 0, buyRatio: .5 });
    expect(pressureGeometry(normalizePressure(snapshot(0, 0), "BTC"), 100)).toMatchObject({ buyThickness: 0, sellThickness: 0, boundary: 500 });
  });
  it("rejects adapter fallback zero when raw flow was absent", () => {
    expect(normalizePressure(snapshot(0, 0, { flowAvailable: false }), "BTC")).toBeNull();
  });
  it.each([null, undefined, "", true, -1, Infinity, NaN])("rejects invalid buy amount %s", value => {
    expect(normalizePressure(snapshot(80, 20, { buyVolumeBtc: value }), "BTC")).toBeNull();
  });
  it("rejects missing quantities, impossible timestamps and cross-symbol data", () => {
    expect(normalizePressure({ symbol: "BTC", updatedAtMs: time }, "BTC")).toBeNull();
    expect(normalizePressure(snapshot(2, 1, { updatedAtMs: 0 }), "BTC")).toBeNull();
    expect(normalizePressure(snapshot(2, 1, { symbol: "ETH" }), "BTC")).toBeNull();
    expect(normalizePressure(snapshot(2, 1, { symbol: undefined }), "BTC")).toBeNull();
    expect(normalizePressure(snapshot(Number.MAX_VALUE, Number.MAX_VALUE), "BTC")).toBeNull();
  });
  it("accepts explicit base-unit quantities from the public API", () => {
    expect(normalizePressure({ symbol: "ETH", buyVolume: "300", sellVolume: "100", updatedAtMs: time }, "ETH"))
      .toMatchObject({ buy: 300, sell: 100, delta: 200, symbol: "ETH" });
  });
  it("does not replay duplicate or out-of-order source updates", () => {
    const first = normalizePressure(snapshot(), "BTC");
    const history = [first];
    expect(appendPressure(history, { ...first })).toBe(history);
    expect(appendPressure(history, { ...first, time: time - 1, buy: 999 })).toBe(history);
    expect(appendPressure(history, null)).toBe(history);
  });
  it("retains only bounded session snapshots, without summing overlapping windows", () => {
    const first = normalizePressure(snapshot(), "BTC");
    const history = Array.from({ length: 24 }, (_, index) => ({ ...first, time: time + index * 5000 }));
    const next = appendPressure(history, { ...first, time: time + 120000 });
    expect(next).toHaveLength(24);
    expect(next[0].time).toBe(time + 5000);
    expect(next.at(-1).total).toBe(100);
  });
  it("clears previous-asset history when switching symbols", () => {
    const eth = normalizePressure({ ...snapshot(), symbol: "ETH" }, "ETH");
    expect(appendPressure([normalizePressure(snapshot(), "BTC")], eth)).toEqual([eth]);
  });
  it("encodes volume linearly at one common scale and share on the labeled axis", () => {
    const normal = pressureGeometry(normalizePressure(snapshot(), "BTC"), 200);
    const double = pressureGeometry(normalizePressure(snapshot(160, 20), "BTC"), 200);
    expect(normal.boundary).toBe(740);
    expect(double.buyThickness).toBe(normal.buyThickness * 2);
    expect(normal.buyThickness / normal.sellThickness).toBe(4);
    expect(normal.buyPath).not.toMatch(/NaN|Infinity/);
  });
  it("uses a declared common scale large enough for both sides", () => {
    const rows = [normalizePressure(snapshot(110, 200), "BTC")];
    expect(pressureScale(rows, "BTC")).toBeGreaterThanOrEqual(200);
    expect(pressureScale([], "BTC")).toBeGreaterThan(0);
    expect(pressureScale([], "ETH")).toBeGreaterThan(0);
  });
});

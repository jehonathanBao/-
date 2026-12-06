// Presentation only: prices, flow and canonical event evidence share one time axis.
export const number = value => value === null || value === undefined || value === "" || typeof value === "boolean" || !Number.isFinite(Number(value)) ? null : Number(value);
const validTime = value => number(value) > 0 && number(value) <= 8.64e15;
const baseSymbol = value => String(value || "").toUpperCase().replace(/[-_/]?(USDT|USD|PERP)$/, "");
const positive = value => number(value) > 0 ? Number(value) : null;
export const reading = (value, digits = 1) => number(value) === null ? "—" : Number(value).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const signed = (value, digits = 1) => number(value) === null ? "—" : `${value > 0 ? "+" : ""}${reading(value, digits)}`;
export const clock = value => validTime(value) ? new Date(Number(value)).toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }) : "—";
export const stamp = value => validTime(value) ? new Date(Number(value)).toLocaleString("zh-CN", { month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false }) : "—";

function flowOf(row, available = true) {
  if (!available) return { buy: null, sell: null, delta: null };
  let buy = number(row.buyBase ?? row.buyVolumeBtc), sell = number(row.sellBase ?? row.sellVolumeBtc);
  const total = number(row.totalVolumeBtc), net = number(row.netVolumeBtc ?? row.netVolume);
  if (buy === null && sell === null && total !== null && net !== null && total >= Math.abs(net)) {
    buy = (total + net) / 2; sell = (total - net) / 2;
  }
  // The existing API normalizes absent public-fallback fields to zero.
  if (buy === null || sell === null || buy < 0 || sell < 0 || !Number.isFinite(buy + sell) || buy + sell <= 0) return { buy: null, sell: null, delta: net };
  return { buy, sell, delta: buy - sell };
}

export function normalizeCandles(rows, symbol, flowAvailable = true) {
  const unique = new Map();
  for (const row of Array.isArray(rows) ? rows : []) {
    if (!row || !validTime(row.time) || (row.symbol && baseSymbol(row.symbol) !== symbol)) continue;
    const close = positive(row.close);
    if (close === null) continue;
    const open = positive(row.open), high = positive(row.high), low = positive(row.low);
    const ohlc = open !== null && high !== null && low !== null && high >= Math.max(open, close) && low <= Math.min(open, close);
    unique.set(Number(row.time), { id: `candle-${row.time}`, time: Number(row.time), end: validTime(row.closeTime) && row.closeTime > row.time ? Number(row.closeTime) : null,
      close, open: ohlc ? open : null, high: ohlc ? high : close, low: ohlc ? low : close, ohlc, ...flowOf(row, flowAvailable) });
  }
  return [...unique.values()].sort((a, b) => a.time - b.time).slice(-120);
}

export function normalizeEvents(rows, symbol) {
  const unique = new Map();
  for (const row of Array.isArray(rows) ? rows : []) {
    if (!row || !validTime(row.ts) || baseSymbol(row.symbol) !== symbol) continue;
    const id = row.id ?? row.eventId;
    if (id === undefined || id === null || id === "") continue;
    if (unique.get(String(id))?.time > Number(row.ts)) continue;
    const grade = row.impactLevel ?? row.impactGrade;
    const flow = flowOf(row);
    const eventQuality = number(row.eventQuality?.qualityScore);
    const hasEventQuality = eventQuality !== null && eventQuality >= 0 && eventQuality <= 1;
    unique.set(String(id), { id: String(id), rawId: id, time: Number(row.ts), symbol, ...flow,
      price: positive(row.triggerPriceUsd ?? row.triggerPrice ?? row.price ?? row.sourceSignal?.triggerPriceUsd),
      direction: flow.delta > 0 ? "buy" : flow.delta < 0 ? "sell" : ["buy", "sell"].includes(row.direction) ? row.direction : "neutral",
      label: row.displaySignalType || ({ active_buy_pressure: "主动买压", active_sell_pressure: "主动卖压", downside_absorption: "下行承接", upside_suppression: "上行压制" }[row.signalType]) || "合约资金异动",
      grade: ["S", "A", "B", "C"].includes(grade) ? grade : "—",
      quality: hasEventQuality ? eventQuality * 100 : number(row.dataQuality),
      qualityLabel: hasEventQuality ? "事件质量" : "数据质量",
      flowLabel: row.displayVolumeLabel || "事件窗口成交",
      priceMove: number(row.priceMovePct),
      oi: row.oiAvailable === false ? null : number(row.oiDeltaPct ?? row.oiChangePct),
      oiLabel: row.oiContextLabel || "", window: number(row.windowSec),
      venue: row.mainExchange || "来源待确认", sent: row.discordSent === true,
      reason: row.behaviorAssessment?.reason || row.reason || "",
    });
  }
  return [...unique.values()].sort((a, b) => a.time - b.time).slice(-120);
}

export function candleForEvent(candles, event, intervalMs) {
  if (!event) return null;
  return candles.find(candle => event.time >= candle.time && event.time < Math.min(candle.end !== null ? candle.end + 1 : Infinity, candle.time + intervalMs)) || null;
}

export function candleDomain(candles, intervalMs) {
  if (!candles.length) return null;
  return [candles[0].time, candles.at(-1).end ?? candles.at(-1).time + intervalMs];
}

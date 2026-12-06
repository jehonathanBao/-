// Display geometry only. These calculations never classify events or control alerts.
const finite = value => value === null || value === undefined || value === "" || typeof value === "boolean" || !Number.isFinite(Number(value)) ? null : Number(value);

export function normalizePressure(trend, symbol) {
  if (!trend || trend.symbol !== symbol || trend.flowAvailable === false) return null;
  const buy = finite(trend.buyVolume ?? trend.buyVolumeBtc);
  const sell = finite(trend.sellVolume ?? trend.sellVolumeBtc);
  const time = finite(trend.updatedAtMs);
  if (buy === null || sell === null || buy < 0 || sell < 0 || !Number.isFinite(buy + sell) || time === null || time <= 0 || time > 8.64e15) return null;
  const total = buy + sell;
  return { symbol, time, buy, sell, total, delta: buy - sell, buyRatio: total === 0 ? .5 : buy / total };
}

export function appendPressure(history, sample, limit = 24) {
  if (!sample) return history;
  if (!history.length || history.at(-1).symbol !== sample.symbol) return [sample];
  if (sample.time <= history.at(-1).time) return history;
  return [...history, sample].slice(-Math.max(1, limit));
}

export function pressureScale(history, symbol) {
  const peak = Math.max(symbol === "ETH" ? 500 : 50, ...history.flatMap(row => [row.buy, row.sell]));
  const magnitude = 10 ** Math.floor(Math.log10(peak));
  return Math.ceil(peak / magnitude) * magnitude;
}

export function pressureGeometry(sample, scale) {
  const ratio = sample?.buyRatio ?? .5;
  const boundary = 100 + ratio * 800;
  const divisor = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const buyThickness = Math.min(144, Math.max(0, (sample?.buy ?? 0) / divisor * 144));
  const sellThickness = Math.min(144, Math.max(0, (sample?.sell ?? 0) / divisor * 144));
  const path = (start, end, height, side) => {
    const bend = start + (end - start) * .55;
    const top = 170 - height / 2, bottom = 170 + height / 2;
    const curve = height * .2;
    // A shared contour gives the two quantities comparable cross-sections.
    return `M ${start} ${top} C ${bend} ${top}, ${end - side * 75} ${top - curve}, ${end} ${top} L ${end} ${bottom} C ${end - side * 75} ${bottom + curve}, ${bend} ${bottom}, ${start} ${bottom} Z`;
  };
  return { boundary, buyThickness, sellThickness,
    buyPath: path(40, boundary - 5, buyThickness, 1),
    sellPath: path(960, boundary + 5, sellThickness, -1) };
}

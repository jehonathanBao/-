import { expect, it, vi } from "vitest";
import * as echarts from "echarts";
import { buildIndicatorOption } from "../components/BinanceOrderflowChart.jsx";
import { handleVelaRangeClick } from "../charts/velaProtocol.js";

it("keeps range shortcuts on supported monitor intervals and routes ALL to the archive", () => {
  const range = vi.fn(), overview = vi.fn();
  const button = document.createElement("button"); button.className = "vela-bb-range";
  for (const [label, preset] of [["1D", "1D"], ["7D", "1W"], ["5Y", "5Y"]]) {
    button.textContent = label;
    const event = { target: button, preventDefault: vi.fn(), stopImmediatePropagation: vi.fn() };
    handleVelaRangeClick(event, range, overview);
    expect(range).toHaveBeenLastCalledWith(preset);
    expect(event.stopImmediatePropagation).toHaveBeenCalledOnce();
  }
  button.textContent = "ALL";
  handleVelaRangeClick({ target: button, preventDefault() {}, stopImmediatePropagation() {} }, range, overview);
  expect(overview).toHaveBeenCalledOnce();
  expect(range).toHaveBeenCalledTimes(3);
  button.className = "";
  handleVelaRangeClick({ target: button }, range, overview);
  expect(overview).toHaveBeenCalledOnce();
});

it("keeps the real ECharts viewport on the entire shared timeline including future slots", () => {
  const measure = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ measureText: (text) => ({ width: String(text).length * 6 }) });
  const node = document.createElement("div");
  const chart = echarts.init(node, null, { renderer: "svg", width: 1000, height: 420 });
  try {
    const candles = Array.from({ length: 150 }, (_, i) => ({ time: 60000 * (i + 1), open: 10, high: 12, low: 9, close: 11, deltaBase: 1, buyBase: 2, sellBase: 1, vpin: 0.4 }));
    chart.setOption(buildIndicatorOption(candles, true));
    chart.dispatchAction({ type: "dataZoom", start: 0, end: 100 });
    const lastPriceTime = chart.convertToPixel({ xAxisIndex: 0 }, 149);
    expect(lastPriceTime).toBeLessThan(800);
    expect(lastPriceTime).toBeGreaterThan(600);
  } finally { chart.dispose(); measure.mockRestore(); }
});

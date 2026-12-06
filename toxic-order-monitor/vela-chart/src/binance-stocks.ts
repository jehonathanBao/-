/**
 * Binance provider 包装：把现货代币化股票（币股）的品种类型标为 'stock'，
 * 这样品种搜索对话框的「股票」标签页能直接过滤出它们。
 *
 * 关键：币安现货上币股 ticker 统一带 B 后缀（如 AAPLBUSDT / TSLABUSDT），
 * 不带后缀的 AAPLUSDT 这类品种在币安现货根本不存在（2026-10-18 逐个核验过）。
 * 行情走标准现货接口 api.binance.com。
 */
import { BinanceProvider } from '@luxalgo/vela/providers/binance';
import type { SymbolDescriptor } from '@luxalgo/vela/plugin';

/**
 * Binance 现货已上架的代币化股票 base 资产（ticker 形如 AAPLBUSDT）。
 * 2026-10-18 逐个对 exchangeInfo 验过 status=TRADING；结尾撞 B 的纯加密
 * 币（BNBUSDT/ARBUSDT/SHIBUSDT/STXBUSDT/TRBUSDT/DGBUSDT/QNTUSDT/CKBUSDT/
 * BNCBUSDT）已排除。USDEB=StablecoinX Inc（币安 10-07 公告），注意别和
 * Ethena 稳定币 USDE 搞混。
 */
const STOCK_BASES = new Set([
    // 美股科技 / 大盘（首批及 8 月批次）
    'AAPLB', 'MSFTB', 'GOOGLB', 'AMZNB', 'METAB', 'NVDAB', 'TSLAB', 'NFLXB',
    'ADBEB', 'AMDB', 'AVGOB', 'CRMB', 'ORCLB', 'PLTRB',
    'COINB', 'MSTRB', 'HOODB', 'GMEB', 'AMCB', 'DJTB', 'BABAB', 'PDDB',
    'NOKB', 'IBMB', 'INTCB', 'TSMB', 'ASMLB', 'QCOMB', 'ARMB', 'HPEB',
    'GPROB', 'DELLB', 'RDDTB', 'SMCIB', 'AAOIB', 'LITEB', 'CRDOB', 'USARB',
    'AXTIB', 'COHRB', 'GLWB', 'HIMSB', 'ASTSB', 'BMNRB', 'IRENB', 'NBISB',
    'MRVLB', 'MRNAB', 'PYPLB', 'WDCB', 'WENB', 'ZMB', 'RKLBB',
    // 银行 / 药企 / 近期批次
    'JPMB', 'GSB', 'LLYB', 'SECZB', 'USDEB', 'BBB', 'MDBB', 'PENGB',
    'CRCLB', 'MUB', 'SNDKB', 'FLNCB', 'BEB', 'AMATB', 'CYPHB',
    'CRWVB', 'CRWDB',
    // ETF（含杠杆）
    'QQQB', 'SPYB', 'TQQQB', 'SQQQB', 'SMHB', 'SOXLB', 'SOXSB',
    'EWYB', 'KORUB', 'UVXYB', 'DRAMB',
]);

export class BinanceWithStocksProvider extends BinanceProvider {
    override async listSymbols(): Promise<SymbolDescriptor[]> {
        const list = await super.listSymbols();
        return list.map((d) => {
            if (d.type !== 'crypto') return d;
            const m = /^([A-Z]+)(USDT|USDC|USD)$/.exec(d.ticker);
            if (m && STOCK_BASES.has(m[1])) return { ...d, type: 'stock' };
            return d;
        });
    }
}

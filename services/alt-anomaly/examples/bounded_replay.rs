//! Offline cache replacement replay, no network and no persistent market data.
//!
//! `cargo run --example bounded_replay -- 200 6`
//! `cargo run --release --example bounded_replay -- 1200 50 --detect`
//!
//! Arguments are symbol count (1..1200, default 200), replacement cycles
//! (1..50, default 6), and optional `--detect` to populate ticker context and
//! exercise quiet-market detection as well as collection/cache replacement.
//! The default isolates cache retention; it is not a production latency test.
use bacm_anomaly::{
    collector::{MarketMessage, SymbolMeta, Trade},
    core::{Core, Effects},
    types::Bar,
};
use serde_json::json;
use std::{
    error::Error,
    time::{Duration, Instant},
};

const START: i64 = 1_700_000_100_000;
const HISTORY_MINUTES: i64 = 1_440;
const WARM_TRADE_STEPS: i64 = 484;
const REPLACEMENT_STEPS: i64 = 80; // 20 complete minutes per cycle.

#[derive(Default)]
struct Totals {
    input_bars: u64,
    input_trades: u64,
    output_bars: u64,
    events: u64,
}
impl Totals {
    fn record(&mut self, effects: Effects) {
        self.output_bars += effects.bars.len() as u64;
        self.events += effects.events.len() as u64;
    }
}

fn minute(symbol: &str, open: i64, historical: bool) -> Bar {
    Bar {
        symbol: symbol.into(),
        open_time_ms: open,
        period_sec: 60,
        open: 100.0,
        high: 100.1,
        low: 99.9,
        close: 100.05,
        quote_volume: 10_000.0,
        taker_buy_quote: 5_000.0,
        trades: 100,
        complete: true,
        historical,
        gap: false,
    }
}

fn report(phase: &str, cycle: usize, core: &Core, totals: &Totals, timer: Instant) -> Option<u64> {
    let (rss, private) = process_memory();
    println!(
        "{}",
        json!({"phase":phase,"cycle":cycle,"symbols":core.universe_count(),
        "baselineReady":core.baseline_ready_symbols(),"inputBars":totals.input_bars,
        "inputTrades":totals.input_trades,"outputBars":totals.output_bars,"events":totals.events,
        "elapsedMs":timer.elapsed().as_millis(),"rssBytes":rss,"privateBytes":private})
    );
    rss
}

fn add_steps(
    core: &mut Core,
    symbols: &[String],
    first: i64,
    count: i64,
    totals: &mut Totals,
    detect: bool,
) {
    for step in first..first + count {
        let ts = START + step * 15_000;
        for symbol in symbols {
            if detect && step % 20 == 0 {
                core.ingest(MarketMessage::Ticker {
                    symbol: symbol.clone(),
                    volume: 10_000_000.0,
                });
            }
            totals.input_trades += 1;
            totals.record(core.ingest(MarketMessage::Trade(Trade {
                symbol: symbol.clone(),
                ts,
                price: 100.0,
                quote: 100.0,
                buy: step % 2 == 0,
                id: step as u64 + 1,
            })));
            if step > 0 && step % 4 == 0 {
                totals.input_bars += 1;
                totals.record(core.ingest(MarketMessage::Bar(minute(symbol, ts - 60_000, false))));
                // Replace old OI points too; do not accumulate a raw history.
                core.ingest(MarketMessage::Oi {
                    symbol: symbol.clone(),
                    amount: 1_000.0,
                    ts,
                });
            }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let detect = arguments.iter().any(|arg| arg == "--detect");
    let positional = arguments
        .iter()
        .filter(|arg| arg.as_str() != "--detect")
        .collect::<Vec<_>>();
    if positional.len() > 2 {
        return Err("usage: bounded_replay [symbols=200] [cycles=6] [--detect]".into());
    }
    let count = positional
        .first()
        .map(|value| value.parse::<usize>())
        .transpose()?
        .unwrap_or(200);
    let cycles = positional
        .get(1)
        .map(|value| value.parse::<usize>())
        .transpose()?
        .unwrap_or(6);
    if !(1..=1_200).contains(&count) || !(1..=50).contains(&cycles) {
        return Err("symbols must be 1..1200 and cycles 1..50".into());
    }
    let timer = Instant::now();
    let symbols = (0..count)
        .map(|i| format!("REPLAY{i:04}USDT"))
        .collect::<Vec<_>>();
    let mut core = Core::new(START, count);
    core.ingest(MarketMessage::Universe(
        symbols
            .iter()
            .map(|symbol| SymbolMeta {
                symbol: symbol.clone(),
                onboard_ms: 0,
            })
            .collect(),
    ));
    let mut totals = Totals::default();
    report("empty", 0, &core, &totals, timer);
    for symbol in &symbols {
        for i in 0..HISTORY_MINUTES {
            totals.input_bars += 1;
            let effects = core.ingest(MarketMessage::Bar(minute(
                symbol,
                START - (HISTORY_MINUTES - i) * 60_000,
                true,
            )));
            assert!(
                effects.events.is_empty(),
                "historical data created an event"
            );
            totals.record(effects);
        }
        let values = (0..1_000)
            .map(|i| (START - (999 - i) * 300_000, 1_000.0))
            .collect();
        core.ingest(MarketMessage::OiHistory {
            symbol: symbol.clone(),
            values,
        });
        core.ingest(MarketMessage::BootstrapDone(symbol.clone()));
        if detect {
            core.ingest(MarketMessage::Ticker {
                symbol: symbol.clone(),
                volume: 10_000_000.0,
            });
        }
    }
    assert_eq!(core.baseline_ready_symbols(), count);
    assert_eq!(totals.events, 0);
    report("history_ready", 0, &core, &totals, timer);
    add_steps(
        &mut core,
        &symbols,
        0,
        WARM_TRADE_STEPS,
        &mut totals,
        detect,
    );
    let warm_rss = report("all_caches_warm", 0, &core, &totals, timer);
    let mut rss_samples = Vec::new();
    for cycle in 0..cycles {
        add_steps(
            &mut core,
            &symbols,
            WARM_TRADE_STEPS + cycle as i64 * REPLACEMENT_STEPS,
            REPLACEMENT_STEPS,
            &mut totals,
            detect,
        );
        if let Some(rss) = report("replacement", cycle + 1, &core, &totals, timer) {
            rss_samples.push(rss);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(core.universe_count(), count);
    assert_eq!(totals.events, 0, "quiet synthetic data created an event");
    assert_eq!(core.baseline_ready_symbols(), count);
    let plateau = warm_rss
        .zip(rss_samples.iter().copied().max())
        .map(|(warm, max)| {
            // Allocators may retain spare pages; bound growth after every cache has
            // reached its maximum, instead of requiring byte-for-byte RSS equality.
            let allowance = (32 * 1_024 * 1_024).max(warm * 15 / 100);
            (max <= warm + allowance, max.saturating_sub(warm), allowance)
        });
    println!(
        "{}",
        json!({"phase":"result","symbols":count,"cycles":cycles,"detectorEnabled":detect,
        "historicalEvents":0,"allEvents":totals.events,"cacheCapsPerSymbol":{"15s":481,"1m":1441,"5m":289,"oi":1000,"tradeIds":128},
        "rssPlateauPassed":plateau.map(|p|p.0),"rssGrowthBytes":plateau.map(|p|p.1),"rssAllowanceBytes":plateau.map(|p|p.2),
        "elapsedMs":timer.elapsed().as_millis(),"scope":"offline bounded collection/cache replacement; synthetic quiet data"})
    );
    if plateau.is_some_and(|result| !result.0) {
        return Err("RSS grew beyond the post-warmup tolerance".into());
    }
    Ok(())
}

#[cfg(windows)]
fn process_memory() -> (Option<u64>, Option<u64>) {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        peak_paged: usize,
        paged: usize,
        peak_nonpaged: usize,
        nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
        private: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(process: *mut c_void, counters: *mut Counters, size: u32) -> i32;
    }
    let mut counters = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        ..Counters::default()
    };
    // A current-process pseudo-handle and an initialized correctly-sized Win32
    // PROCESS_MEMORY_COUNTERS_EX are valid for this read-only query.
    let valid = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<Counters>() as u32,
        )
    };
    if valid == 0 {
        (None, None)
    } else {
        (
            Some(counters.working_set as u64),
            Some(counters.private as u64),
        )
    }
}

#[cfg(target_os = "linux")]
fn process_memory() -> (Option<u64>, Option<u64>) {
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("VmRSS:")
                    .and_then(|value| value.split_whitespace().next())
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(|kb| kb * 1_024)
            })
        });
    (rss, None)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_memory() -> (Option<u64>, Option<u64>) {
    (None, None)
}

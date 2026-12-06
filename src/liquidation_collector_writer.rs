//! The single force-order consumer shared by production and scheduling tests.
use super::{CWM_LOG_PREFIX, CWM_LOG_TARGET};
use crate::{
    contract_whale_monitor::{
        aggregator::aggregate_liquidation_1s_buckets, types::ContractLiquidationOrder,
    },
    storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore},
};

pub(super) async fn run(
    store: SqliteStore,
    mut rx: tokio::sync::mpsc::Receiver<ContractLiquidationOrder>,
) {
    let mut pending = Vec::with_capacity(128);
    while let Some(first) = rx.recv().await {
        pending.push(first);
        while let Ok(Some(next)) =
            tokio::time::timeout(std::time::Duration::from_millis(250), rx.recv()).await
        {
            pending.push(next);
            if pending.len() >= 512 {
                break;
            }
        }
        let buckets = aggregate_liquidation_1s_buckets(&pending);
        let writer = store.clone();
        // One batch stays in flight. Waiting for the SQLite writer belongs to
        // the blocking pool, so runtime I/O and deadline tasks can keep moving.
        // Once submitted, this write may still finish if the consumer is aborted.
        let result = tokio::task::spawn_blocking(move || {
            writer.upsert_contract_liquidation_buckets(&buckets)
        })
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("liquidation_writer_task_failed")));
        if let Err(error) = result {
            tracing::warn!(target: CWM_LOG_TARGET, error = %error, "{} liquidation bucket persistence failed", CWM_LOG_PREFIX);
        }
        pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract_whale_monitor::types::{
        ContractExchange, ContractLiquidationBucket, ContractLiquidationSide,
    };
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };

    struct Fixture {
        store: SqliteStore,
        directory: std::path::PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let directory = std::env::temp_dir()
                .join(format!("r23-liquidation-writer-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&directory).unwrap();
            let store = SqliteStore::open(directory.join("case.sqlite").to_str().unwrap()).unwrap();
            store.migrate().unwrap();
            Self { store, directory }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.directory).unwrap();
        }
    }
    fn order(symbol: &str, quantity: f64) -> ContractLiquidationOrder {
        let price = if symbol == "BTC" { 80_000.0 } else { 3_000.0 };
        ContractLiquidationOrder {
            ts: 1_792_600_000_123,
            exchange: ContractExchange::Binance,
            symbol: symbol.into(),
            price,
            qty_btc: quantity,
            notional_usd: price * quantity,
            side: ContractLiquidationSide::Long,
        }
    }
    fn rows(store: &SqliteStore) -> Vec<ContractLiquidationBucket> {
        store.with_connection(|c| {
            let mut statement=c.prepare("SELECT ts_bucket,exchange,symbol,long_liq_btc,short_liq_btc,liq_notional_usd,order_count,max_single_liq_btc,vwap FROM contract_liquidation_1s ORDER BY ts_bucket,exchange,symbol")?;
            let result=statement.query_map([],|r|Ok(ContractLiquidationBucket{
                ts_bucket:r.get(0)?,exchange:r.get(1)?,symbol:r.get(2)?,long_liq_btc:r.get(3)?,short_liq_btc:r.get(4)?,
                liq_notional_usd:r.get(5)?,order_count:r.get(6)?,max_single_liq_btc:r.get(7)?,vwap:r.get(8)?,
            }))?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(result)
        }).unwrap()
    }
    async fn completed(store: &SqliteStore, count: u64) {
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let state = store.writer_diagnostics();
                if state.completed >= count
                    && state.opening == 0
                    && state.waiting == 0
                    && state.active.is_none()
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r23_actual_collector_waiting_for_writer_does_not_block_runtime_timers() {
        let f = Fixture::new();
        let held = f.store.clone();
        let diagnostics = f.store.clone();
        let released = Arc::new(AtomicBool::new(false));
        let released_by_holder = released.clone();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (waiting_tx, waiting_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        // This OS thread releases independently even if the Tokio thread is
        // blocked. The witness observes the real store's waiting-writer count.
        let holder = std::thread::spawn(move || {
            held.with_write_connection(|_| {
                entered_tx.send(()).unwrap();
                let until = Instant::now() + Duration::from_secs(2);
                while diagnostics.writer_diagnostics().waiting == 0 && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let _ = waiting_tx.send(diagnostics.writer_diagnostics().waiting > 0);
                let _ = release_rx.recv_timeout(Duration::from_millis(500));
                released_by_holder.store(true, Ordering::Release);
                Ok(())
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(2048);
        for _ in 0..513 {
            tx.send(order("BTC", 2.0)).await.unwrap();
        }
        drop(tx);
        let actor = tokio::spawn(run(f.store.clone(), rx));
        let witnessed = tokio::time::timeout(Duration::from_secs(4), waiting_rx)
            .await
            .unwrap()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        let responsive_while_writer_held = !released.load(Ordering::Acquire);
        let one_batch_in_flight = f.store.writer_diagnostics().waiting == 1;
        let _ = release_tx.send(());
        actor.await.unwrap();
        holder.join().unwrap().unwrap();
        assert!(
            witnessed,
            "test must observe the actual consumer queued at the writer"
        );
        assert!(responsive_while_writer_held,"actual collector persistence blocked the Tokio worker and delayed its timer until writer release");
        assert!(
            one_batch_in_flight,
            "one consumer must not accumulate blocking writes while the first is queued"
        );
        let volume = f
            .store
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT long_liq_btc FROM contract_liquidation_1s WHERE symbol='BTC'",
                    [],
                    |r| r.get::<_, f64>(0),
                )?)
            })
            .unwrap();
        assert_eq!(volume, 2.0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r23_actual_collector_preserves_mixed_btc_eth_bucket_fields() {
        let f = Fixture::new();
        let mut values = vec![
            order("ETH", 4.0),
            order("BTC", 2.0),
            order("BTC", 0.5),
            order("ETH", 1.0),
        ];
        values[2].side = ContractLiquidationSide::Short;
        values[3].ts += 1000;
        let expected = aggregate_liquidation_1s_buckets(&values);
        let (tx, rx) = tokio::sync::mpsc::channel(2048);
        for value in values {
            tx.send(value).await.unwrap();
        }
        drop(tx);
        run(f.store.clone(), rx).await;
        assert_eq!(
            serde_json::to_value(rows(&f.store)).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r23_actual_collector_preserves_512_batch_cap_and_upsert_order() {
        let f = Fixture::new();
        let before = f.store.writer_diagnostics().completed;
        let (tx, rx) = tokio::sync::mpsc::channel(2048);
        for _ in 0..513 {
            tx.send(order("BTC", 1.0)).await.unwrap();
        }
        drop(tx);
        run(f.store.clone(), rx).await;
        let actual = rows(&f.store);
        assert_eq!(actual.len(), 1);
        assert_eq!(
            actual[0].long_liq_btc, 1.0,
            "second batch must retain the existing overwrite semantics"
        );
        assert_eq!(actual[0].order_count, 1);
        assert_eq!(
            f.store.writer_diagnostics().completed - before,
            2,
            "exactly two sequential batch writes"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r23_actual_collector_sql_failure_clears_batch_without_retry_and_continues() {
        let f = Fixture::new();
        f.store.with_write_connection(|c|{c.execute_batch("CREATE TRIGGER r23_fail_liquidation BEFORE INSERT ON contract_liquidation_1s BEGIN SELECT RAISE(ABORT,'fixture_sql_failure'); END")?;Ok(())}).unwrap();
        let before = f.store.writer_diagnostics().completed;
        let (tx, rx) = tokio::sync::mpsc::channel(2048);
        let actor = tokio::spawn(run(f.store.clone(), rx));
        tx.send(order("BTC", 2.0)).await.unwrap();
        completed(&f.store, before + 1).await;
        assert!(rows(&f.store).is_empty());
        assert_eq!(f.store.writer_diagnostics().completed, before + 1);
        assert_eq!(
            f.store.writer_diagnostics().last.unwrap().result,
            crate::storage::sqlite::WriterResult::Error
        );
        f.store
            .with_write_connection(|c| {
                c.execute_batch("DROP TRIGGER r23_fail_liquidation")?;
                Ok(())
            })
            .unwrap();
        tx.send(order("BTC", 4.0)).await.unwrap();
        drop(tx);
        actor.await.unwrap();
        assert_eq!(rows(&f.store)[0].long_liq_btc, 4.0);
        assert_eq!(f.store.writer_diagnostics().completed, before + 3);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r23_abort_consumer_does_not_claim_to_cancel_already_submitted_sql() {
        let f = Fixture::new();
        let before = f.store.writer_diagnostics().completed;
        let held = f.store.clone();
        let diagnostics = f.store.clone();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (waiting_tx, waiting_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            held.with_write_connection(|_| {
                entered_tx.send(()).unwrap();
                let until = Instant::now() + Duration::from_secs(2);
                while diagnostics.writer_diagnostics().waiting == 0 && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let _ = waiting_tx.send(diagnostics.writer_diagnostics().waiting > 0);
                let _ = release_rx.recv_timeout(Duration::from_secs(1));
                Ok(())
            })
        });
        entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let (tx, rx) = tokio::sync::mpsc::channel(2048);
        tx.send(order("ETH", 3.0)).await.unwrap();
        drop(tx);
        let actor = tokio::spawn(run(f.store.clone(), rx));
        let witnessed = tokio::time::timeout(Duration::from_secs(4), waiting_rx)
            .await
            .unwrap()
            .unwrap();
        actor.abort();
        let cancelled = actor.await.unwrap_err().is_cancelled();
        let empty_before_release = rows(&f.store).is_empty();
        let _ = release_tx.send(());
        holder.join().unwrap().unwrap();
        completed(&f.store, before + 2).await;
        assert!(witnessed && cancelled && empty_before_release);
        assert_eq!(
            rows(&f.store)[0].long_liq_btc,
            3.0,
            "accepted blocking SQL can finish after consumer cancellation"
        );
    }
}

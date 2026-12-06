use super::model::FundingPoint;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::{path::Path, time::Duration};
pub struct FundingStore {
    connection: Mutex<Connection>,
}
impl FundingStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if path != Path::new(":memory:") {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
            CREATE TABLE IF NOT EXISTS funding_minute (
                symbol TEXT NOT NULL, time INTEGER NOT NULL, observed_at INTEGER NOT NULL,
                low REAL, high REAL, coverage_key TEXT NOT NULL, coverage_changed INTEGER NOT NULL,
                payload TEXT NOT NULL, PRIMARY KEY(symbol,time));
            CREATE INDEX IF NOT EXISTS idx_funding_symbol_observed_at
                ON funding_minute(symbol,observed_at);",
        )?;
        Ok(Self {
            connection: Mutex::new(conn),
        })
    }
    pub fn write(&self, symbol: &str, point: &FundingPoint) -> anyhow::Result<()> {
        self.connection.lock().execute("INSERT INTO funding_minute
            (symbol,time,observed_at,low,high,coverage_key,coverage_changed,payload)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(symbol,time) DO UPDATE SET
                observed_at=excluded.observed_at,
                low=CASE WHEN funding_minute.low IS NULL THEN excluded.low WHEN excluded.low IS NULL THEN funding_minute.low ELSE min(funding_minute.low,excluded.low) END,
                high=CASE WHEN funding_minute.high IS NULL THEN excluded.high WHEN excluded.high IS NULL THEN funding_minute.high ELSE max(funding_minute.high,excluded.high) END,
                coverage_changed=max(funding_minute.coverage_changed,excluded.coverage_changed,funding_minute.coverage_key!=excluded.coverage_key),
                coverage_key=excluded.coverage_key,payload=excluded.payload
            WHERE excluded.observed_at>=funding_minute.observed_at",
            params![symbol,point.time,point.observed_at_ms,point.low,point.high,point.coverage_key,point.coverage_changed,serde_json::to_string(point)?])?;
        Ok(())
    }
    pub fn points(
        &self,
        symbol: &str,
        from: i64,
        to: i64,
        interval: i64,
    ) -> anyhow::Result<Vec<FundingPoint>> {
        anyhow::ensure!(interval >= 60_000 && to >= from, "invalid range");
        let connection = self.connection.lock();
        let mut statement=connection.prepare("WITH buckets AS (
            SELECT (time/?4)*?4 AS bucket, min(low) AS lo, max(high) AS hi, max(observed_at) AS latest,
                max(coverage_changed) OR min(coverage_key)!=max(coverage_key) AS changed
            FROM funding_minute WHERE symbol=?1 AND time>=(?2/60000)*60000 AND time<=?3
                AND observed_at>=?2 AND observed_at<=?3
            GROUP BY bucket ORDER BY bucket DESC LIMIT 1000)
            SELECT b.bucket,b.lo,b.hi,b.changed,m.payload FROM buckets b JOIN funding_minute m
            ON m.symbol=?1 AND m.time=(b.latest/60000)*60000 AND m.observed_at=b.latest
            ORDER BY b.bucket")?;
        let rows = statement.query_map(params![symbol, from, to, interval], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<f64>>(1)?,
                row.get::<_, Option<f64>>(2)?,
                row.get::<_, bool>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut points = Vec::new();
        for row in rows {
            let (time, low, high, changed, json) = row?;
            let mut point: FundingPoint = serde_json::from_str(&json)?;
            point.time = time;
            point.low = low;
            point.high = high;
            point.coverage_changed = changed;
            point.closed = time.saturating_add(interval) <= to;
            points.push(point);
        }
        Ok(points)
    }
    pub fn latest(&self, symbol: &str) -> anyhow::Result<Option<FundingPoint>> {
        let json: Option<String> = self
            .connection
            .lock()
            .query_row(
                "SELECT payload FROM funding_minute WHERE symbol=?1 ORDER BY time DESC LIMIT 1",
                [symbol],
                |r| r.get(0),
            )
            .optional()?;
        json.map(|j| serde_json::from_str(&j).map_err(Into::into))
            .transpose()
    }
    pub fn oldest_time(&self, symbol: &str) -> anyhow::Result<Option<i64>> {
        Ok(self.connection.lock().query_row(
            "SELECT min(observed_at) FROM funding_minute WHERE symbol=?1",
            [symbol],
            |r| r.get(0),
        )?)
    }
    pub fn prune(&self, before: i64) -> anyhow::Result<()> {
        // This database and table belong solely to the funding feature.
        self.connection
            .lock()
            .execute("DELETE FROM funding_minute WHERE time<?1", [before])?;
        Ok(())
    }
}

#[cfg(test)]
mod oldest_index_tests {
    use super::*;

    #[test]
    fn funding_oldest_observation_uses_covering_index_without_changing_semantics() {
        let store=FundingStore::open(Path::new(":memory:")).unwrap();
        {
            let conn=store.connection.lock();
            for (symbol,time,observed) in [("BTCUSDT",100,300),("BTCUSDT",200,100),("ETHUSDT",100,1)] {
                conn.execute("INSERT INTO funding_minute(symbol,time,observed_at,coverage_key,coverage_changed,payload) VALUES(?1,?2,?3,'binance',0,'{}')",params![symbol,time,observed]).unwrap();
            }
            let plan:String=conn.query_row("EXPLAIN QUERY PLAN SELECT min(observed_at) FROM funding_minute WHERE symbol=?1",["BTCUSDT"],|r|r.get(3)).unwrap();
            assert!(plan.contains("COVERING INDEX idx_funding_symbol_observed_at"),"oldest observation should avoid a full per-symbol row scan: {plan}");
        }
        assert_eq!(store.oldest_time("BTCUSDT").unwrap(),Some(100));
        assert_eq!(store.oldest_time("ETHUSDT").unwrap(),Some(1));
        assert_eq!(store.oldest_time("UNKNOWN").unwrap(),None);
    }
}

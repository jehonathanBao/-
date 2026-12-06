use bacm_anomaly::{
    config::Config,
    db::Db,
    runtime::{self, ApiState},
    storage::StorageLimits,
    types::Event,
};
use parking_lot::RwLock;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(1);
struct TestRoot(PathBuf);
impl TestRoot {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "bacm-http-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for TestRoot {
    fn drop(&mut self) {
        if self.0.starts_with(std::env::temp_dir())
            && self
                .0
                .file_name()
                .is_some_and(|v| v.to_string_lossy().starts_with("bacm-http-test-"))
        {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
fn event(index: usize) -> Event {
    serde_json::from_value(json!({
        "id":format!("same-time-{index:04}"),"openedAtMs":1000,"updatedAtMs":2000,"timestampMs":2000,
        "symbol":"SOLUSDT","grade":"B","peakGrade":"B","closed":false,"notificationState":"suppressed",
        "notificationReason":"grade_c_b_display_only","messageId":null,"policyVersion":"v1","windowSec":60,
        "kind":"volume","direction":"up","notionalUsd":100000.0,"referenceVolume24h":10000000.0,
        "volumeMultiple":3.0,"priceChangePct":0.3,"netTakerRatio":0.3,"oiChangePct":null,"oiSpanSec":null,
        "fundingRate8h":null,"baselineSamples":60,"baselineRequired":60,"baselineState":"ready",
        "evidence":[],"missing":[],"marketWide":false,"notificationEligible":false,"qualificationReason":"grade_c_b_display_only"
    })).unwrap()
}

#[tokio::test]
async fn read_only_http_preserves_every_equal_timestamp_event_and_rejects_mutation() {
    let root = TestRoot::new();
    let db = Db::open(
        root.0.clone(),
        StorageLimits {
            external_reserve_bytes: 0,
            host_free_floor_bytes: 0,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    db.call(|store| {
        for index in 0..205 {
            store.put_event(&event(index))?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let resources = db.call(|store| store.resource_snapshot()).await.unwrap();
    let config = Config::from_lookup(|_| None).unwrap();
    let state = ApiState {
        summary: Arc::new(RwLock::new(runtime::initial_summary(
            &config, resources, "dry_run",
        ))),
        db: db.clone(),
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task =
        tokio::spawn(async move { axum::serve(listener, runtime::router(state)).await.unwrap() });
    let base = format!("http://{address}");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let summary: Value = client
        .get(format!("{base}/api/alt-anomaly/summary"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(summary["enabled"], false);
    assert_eq!(summary["readOnly"], true);
    assert_eq!(summary["executionEnabled"], false);
    assert_eq!(summary["notificationMinGrade"], "S");
    assert_eq!(summary["status"], "disabled");
    assert!(summary["resources"]["diskUsedBytes"].is_number());
    assert!(summary.get("webhookUrl").is_none());
    let mut cursor: Option<String> = None;
    let mut seen = BTreeSet::new();
    let mut counts = Vec::new();
    loop {
        let mut request = client
            .get(format!("{base}/api/alt-anomaly/events"))
            .query(&[("limit", "10000")]);
        if let Some(cursor) = &cursor {
            request = request.query(&[("before", cursor)]);
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), 200);
        let page: Value = response.json().await.unwrap();
        let items = page["items"].as_array().unwrap();
        assert!(items.len() <= 100);
        counts.push(items.len());
        for item in items {
            assert!(
                seen.insert(item["id"].as_str().unwrap().to_owned()),
                "duplicate cursor row"
            );
        }
        if !page["hasMore"].as_bool().unwrap() {
            assert!(page["nextCursor"].is_null());
            break;
        }
        let next = page["nextCursor"].as_str().unwrap().to_owned();
        assert_ne!(cursor.as_ref(), Some(&next));
        cursor = Some(next);
    }
    assert_eq!(seen.len(), 205);
    assert_eq!(counts, [100, 100, 5]);
    let invalid = client
        .get(format!("{base}/api/alt-anomaly/events"))
        .query(&[("before", "2000:../token")])
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    assert_eq!(
        invalid.json::<Value>().await.unwrap(),
        json!({"error":"invalid_cursor"})
    );
    for route in ["summary", "events"] {
        assert_eq!(
            client
                .post(format!("{base}/api/alt-anomaly/{route}"))
                .json(&json!({"enabled":true}))
                .send()
                .await
                .unwrap()
                .status(),
            405
        );
    }
    task.abort();
    drop(db);
}

#[test]
fn enabled_worker_refuses_unverified_limits_and_live_delivery_cannot_use_smoke_bypass() {
    for (require_limits, live, expected) in [
        ("true", "false", "required_hard_limits_unverified"),
        (
            "false",
            "true",
            "live_delivery_requires_verified_hard_limits",
        ),
    ] {
        let root = TestRoot::new();
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_bacm-anomaly"));
        process
            .env("BACM_ENABLED", "true")
            .env("BACM_REQUIRE_HARD_LIMITS", require_limits)
            .env("BACM_DISCORD_ENABLED", live)
            .env("BACM_DATA_DIR", &root.0)
            .env_remove("BACM_HOST_SPACE_PATH")
            .env_remove("BACM_DISCORD_WEBHOOK_URL")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("https_proxy", "http://127.0.0.1:9")
            .env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("http_proxy", "http://127.0.0.1:9")
            .env("NO_PROXY", "")
            .env("no_proxy", "")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            process.creation_flags(0x0800_0000);
        }
        let mut child = process.spawn().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("unverified startup failed to stop before the bounded deadline");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
        assert_eq!(
            std::fs::read_dir(&root.0).unwrap().count(),
            0,
            "startup must refuse before writing data"
        );
    }
}

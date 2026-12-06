//! Public, fixed-destination depth collection; snapshots are never live alerts.
use super::{engine::Engine, now_ms, store::WallStore, WallService};
use futures_util::{FutureExt, SinkExt, StreamExt};
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};

const STREAM: &str = "wss://fstream.binance.com/public/ws/btcusdt@depth@100ms";
const SNAPSHOT: &str = "https://fapi.binance.com/fapi/v1/depth?symbol=BTCUSDT&limit=1000";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_BUFFERED_FRAMES: usize = 512;

pub(super) struct Transport {
    client: reqwest::Client,
    connector: tokio_tungstenite::Connector,
    #[cfg(test)]
    identity: Arc<()>,
    #[cfg(test)]
    drop_probe: Option<Arc<std::sync::atomic::AtomicUsize>>,
}

impl Transport {
    pub(super) async fn build(_service: WallService) -> anyhow::Result<Self> {
        Self::run_builder(move || {
            #[cfg(test)]
            if let Some(hook) = _service.inner.transport_build_hook.lock().as_mut() {
                hook().map_err(|_| anyhow::anyhow!("snapshot_client_failed"))?;
            }
            // Preserve the original default native TLS trust, SNI and validation.
            let connector = native_tls::TlsConnector::new()
                .map_err(|_| anyhow::anyhow!("depth_connect_failed"))?;
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| anyhow::anyhow!("snapshot_client_failed"))?;
            Ok(Self {
                client,
                connector: tokio_tungstenite::Connector::NativeTls(connector),
                #[cfg(test)]
                identity: Arc::new(()),
                #[cfg(test)]
                drop_probe: _service.inner.transport_drop_probe.read().clone(),
            })
        })
        .await
    }

    async fn run_builder<F>(build: F) -> anyhow::Result<Self>
    where
        F: FnOnce() -> anyhow::Result<Self> + Send + 'static,
    {
        // Construction only. Network futures remain owned by run_session so
        // cancelling collection cannot start a late detached connection.
        tokio::task::spawn_blocking(build)
            .await
            .map_err(|_| anyhow::anyhow!("depth_connect_failed"))?
    }
}

#[cfg(test)]
impl Drop for Transport {
    fn drop(&mut self) {
        if let Some(probe) = &self.drop_probe {
            probe.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }
}

pub(super) async fn run_session(
    service: &WallService,
    store: &Arc<WallStore>,
    engine: &mut Engine,
    transport: &Transport,
) -> anyhow::Result<()> {
    service.begin_sync();
    #[cfg(test)]
    {
        let intercepted = service
            .inner
            .session_hook
            .lock()
            .as_mut()
            .map(|hook| hook(transport));
        if let Some(future) = intercepted {
            return future.await;
        }
    }
    let config = WebSocketConfig {
        max_message_size: Some(MAX_BYTES),
        max_frame_size: Some(MAX_BYTES),
        ..Default::default()
    };
    let (socket, _) = tokio::time::timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async_tls_with_config(
            STREAM,
            Some(config),
            false,
            Some(transport.connector.clone()),
        ),
    )
    .await
    .map_err(|_| anyhow::anyhow!("depth_connect_timeout"))?
    .map_err(|_| anyhow::anyhow!("depth_connect_failed"))?;
    let (mut writer, mut reader) = socket.split();
    let snapshot = snapshot(&transport.client);
    tokio::pin!(snapshot);
    let mut buffered = Vec::new();
    let mut buffered_bytes = 0;
    let value = loop {
        tokio::select! {
            result = &mut snapshot => break result?,
            message = reader.next() => {
                let message = message.ok_or_else(|| anyhow::anyhow!("depth_closed"))?.map_err(|_| anyhow::anyhow!("depth_transport_failed"))?;
                match message {
                    Message::Text(text) => {
                        buffered_bytes += text.len();
                        anyhow::ensure!(buffered.len() < MAX_BUFFERED_FRAMES && buffered_bytes <= 8 * MAX_BYTES, "depth_buffer_full");
                        buffered.push(parse_frame(&text)?);
                    }
                    Message::Ping(bytes) => pong(&mut writer, bytes).await?,
                    Message::Close(_) => anyhow::bail!("depth_closed"),
                    _ => {}
                }
            }
        }
    };
    engine.install_snapshot(&value, now_ms())?;
    let snapshot_id = value["lastUpdateId"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("depth_invalid_snapshot"))?;
    for frame in buffered {
        apply_baseline(service, store, engine, &frame, snapshot_id).await?;
    }
    // Frames can accumulate in the socket while replay persistence is awaited.
    // Drain those too, and require a later exchange-source frame before readiness.
    replay_ready(
        service,
        store,
        engine,
        &mut reader,
        &mut writer,
        snapshot_id,
    )
    .await?;
    let live_source_fence = now_ms();
    let mut ready = false;
    service.publish(engine, None);
    let mut watchdog = tokio::time::interval(Duration::from_secs(1));
    watchdog.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let connected_at = now_ms();
    loop {
        tokio::select! {
            _ = watchdog.tick() => {
                let status = engine.status(now_ms());
                service.publish(engine, None);
                anyhow::ensure!(status.status != "stale" && !(status.status == "syncing" && now_ms().saturating_sub(connected_at) > 10_000), "depth_stale");
            }
            message = reader.next() => {
                let message = message.ok_or_else(|| anyhow::anyhow!("depth_closed"))?.map_err(|_| anyhow::anyhow!("depth_transport_failed"))?;
                match message {
                    Message::Text(text) => {
                        let frame = parse_frame(&text)?;
                        if ready {
                            service.apply(store, engine, &frame, true).await?;
                        } else {
                            apply_baseline(service, store, engine, &frame, snapshot_id).await?;
                            replay_ready(service, store, engine, &mut reader, &mut writer, snapshot_id).await?;
                            if crossed_live_fence(engine, live_source_fence, now_ms()) {
                                service.finish_bootstrap(engine)?;
                                ready = true;
                            }
                        }
                    }
                    Message::Ping(bytes) => pong(&mut writer, bytes).await?,
                    Message::Close(_) => anyhow::bail!("depth_closed"),
                    _ => {}
                }
            }
        }
    }
}

async fn snapshot(client: &reqwest::Client) -> anyhow::Result<Value> {
    let mut response = client
        .get(SNAPSHOT)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("snapshot_request_failed"))?;
    anyhow::ensure!(response.status().is_success(), "snapshot_http_failed");
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| anyhow::anyhow!("snapshot_body_failed"))?
    {
        anyhow::ensure!(bytes.len() + chunk.len() <= MAX_BYTES, "snapshot_too_large");
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("snapshot_invalid_json"))
}

fn parse_frame(text: &str) -> anyhow::Result<Value> {
    anyhow::ensure!(text.len() <= MAX_BYTES, "depth_frame_too_large");
    let value: Value =
        serde_json::from_str(text).map_err(|_| anyhow::anyhow!("depth_invalid_json"))?;
    anyhow::ensure!(
        value["s"] == "BTCUSDT" && value["e"] == "depthUpdate",
        "depth_invalid_type"
    );
    Ok(value)
}

async fn replay_ready<R, W>(
    service: &WallService,
    store: &Arc<WallStore>,
    engine: &mut Engine,
    reader: &mut R,
    writer: &mut W,
    snapshot_id: u64,
) -> anyhow::Result<()>
where
    R: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    W: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let mut frames = 0;
    let mut bytes = 0;
    // StreamExt::next is cancellation-safe: Pending is the catch-up boundary,
    // never a timeout that discards a partially accepted frame.
    while let Some(message) = reader.next().now_or_never() {
        let message = message
            .ok_or_else(|| anyhow::anyhow!("depth_closed"))?
            .map_err(|_| anyhow::anyhow!("depth_transport_failed"))?;
        frames += 1;
        anyhow::ensure!(frames <= MAX_BUFFERED_FRAMES, "depth_buffer_full");
        match message {
            Message::Text(text) => {
                bytes += text.len();
                anyhow::ensure!(bytes <= 8 * MAX_BYTES, "depth_buffer_full");
                apply_baseline(service, store, engine, &parse_frame(&text)?, snapshot_id).await?;
            }
            Message::Ping(payload) => pong(writer, payload).await?,
            Message::Close(_) => anyhow::bail!("depth_closed"),
            _ => {}
        }
    }
    Ok(())
}

async fn apply_baseline(
    service: &WallService,
    store: &Arc<WallStore>,
    engine: &mut Engine,
    frame: &Value,
    snapshot_id: u64,
) -> anyhow::Result<()> {
    // Already-covered frames need no source-freshness check or state mutation.
    // The first non-covered frame is still validated/aligned by Engine.
    if frame["u"].as_u64().is_some_and(|last| last < snapshot_id) {
        return Ok(());
    }
    service.apply(store, engine, frame, false).await
}

fn crossed_live_fence(engine: &Engine, fence: i64, now: i64) -> bool {
    let status = engine.status(now);
    status.status == "live" && status.as_of_ms.is_some_and(|source| source > fence)
}

async fn pong<W>(writer: &mut W, bytes: Vec<u8>) -> anyhow::Result<()>
where
    W: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    tokio::time::timeout(Duration::from_secs(3), writer.send(Message::Pong(bytes)))
        .await
        .map_err(|_| anyhow::anyhow!("depth_ping_timeout"))?
        .map_err(|_| anyhow::anyhow!("depth_ping_failed"))
}

#[cfg(test)]
mod r16_transport_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn service() -> WallService {
        let mut settings = super::super::Settings::from_lookup(true, |_| None);
        settings.enabled = true;
        WallService::new(settings, std::path::PathBuf::from(":memory:"))
    }

    fn worker(service: &WallService) -> tokio::task::JoinHandle<()> {
        let copy = service.clone();
        tokio::spawn(async move { copy.collect_forever().await })
    }

    async fn wait_count(counter: &AtomicUsize, minimum: usize) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while counter.load(Ordering::Acquire) < minimum {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("actual wall worker must reach its controlled stage");
    }

    async fn stop(handle: tokio::task::JoinHandle<()>) {
        handle.abort();
        let error = handle
            .await
            .expect_err("infinite collector must be cancelled");
        assert!(error.is_cancelled(), "collector unexpectedly panicked");
    }

    fn failing_sessions(service: &WallService, calls: Arc<AtomicUsize>) {
        *service.inner.session_hook.lock() = Some(Box::new(move |transport| {
            assert!(matches!(
                &transport.connector,
                tokio_tungstenite::Connector::NativeTls(_)
            ));
            calls.fetch_add(1, Ordering::Release);
            Box::pin(async { anyhow::bail!("depth_connect_failed") })
        }));
    }

    #[tokio::test]
    async fn r16_actual_worker_reuses_transport_and_new_worker_builds_its_own() {
        let builds = Arc::new(AtomicUsize::new(0));
        let mut identities = Vec::new();
        for attempts in [3, 1] {
            let service = service();
            let count = builds.clone();
            *service.inner.transport_build_hook.lock() = Some(Box::new(move || {
                count.fetch_add(1, Ordering::Release);
                Ok(())
            }));
            let sessions = Arc::new(AtomicUsize::new(0));
            let count = sessions.clone();
            let tokens = Arc::new(parking_lot::Mutex::new(Vec::<Arc<()>>::new()));
            let copied = tokens.clone();
            *service.inner.session_hook.lock() = Some(Box::new(move |transport| {
                assert!(matches!(
                    &transport.connector,
                    tokio_tungstenite::Connector::NativeTls(_)
                ));
                copied.lock().push(transport.identity.clone());
                count.fetch_add(1, Ordering::Release);
                Box::pin(async { anyhow::bail!("depth_connect_failed") })
            }));
            let handle = worker(&service);
            wait_count(&sessions, attempts).await;
            stop(handle).await;
            let tokens = tokens.lock();
            assert!(tokens.len() >= attempts);
            assert!(
                tokens.iter().all(|token| Arc::ptr_eq(&tokens[0], token)),
                "reconnect rebuilt the private HTTP/TLS transport"
            );
            identities.push(tokens[0].clone());
            assert_eq!(
                builds.load(Ordering::Acquire),
                identities.len(),
                "one collector worker must build its transport only once"
            );
            assert_eq!(service.current_view(now_ms())["sourceStatus"], "syncing");
            assert!(service
                .inner
                .store
                .read()
                .as_ref()
                .unwrap()
                .recent(20)
                .unwrap()
                .is_empty());
        }
        assert!(
            !Arc::ptr_eq(&identities[0], &identities[1]),
            "different worker lifetimes must not share trust or connection state"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r16_actual_constructor_yields_tokio_while_paused() {
        let service = service();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let mut started_tx = Some(started_tx);
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (cancel_tx, cancel_rx) = std::sync::mpsc::channel();
        let starved = Arc::new(AtomicBool::new(false));
        let flag = starved.clone();
        let fallback_release = release_tx.clone();
        let fallback = std::thread::spawn(move || {
            if entered_rx.recv_timeout(Duration::from_secs(5)).is_err()
                || cancel_rx.recv_timeout(Duration::from_secs(1)).is_err()
            {
                flag.store(true, Ordering::Release);
                let _ = fallback_release.send(());
            }
        });
        *service.inner.transport_build_hook.lock() = Some(Box::new(move || {
            entered_tx.send(()).unwrap();
            started_tx.take().unwrap().send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(())
        }));
        let observed = starved.clone();
        let cleanup_release = release_tx.clone();
        let cleanup_cancel = cancel_tx.clone();
        let mut observer = tokio::spawn(async move {
            started_rx.await.unwrap();
            let delayed = observed.load(Ordering::Acquire);
            let _ = release_tx.send(());
            let _ = cancel_tx.send(());
            delayed
        });
        let sessions = Arc::new(AtomicUsize::new(0));
        failing_sessions(&service, sessions.clone());
        let handle = worker(&service);
        let observation = tokio::time::timeout(Duration::from_secs(5), &mut observer).await;
        let _ = cleanup_release.send(());
        let _ = cleanup_cancel.send(());
        handle.abort();
        let worker_result = handle.await;
        if observation.is_err() {
            observer.abort();
            let _ = observer.await;
        }
        let watchdog = fallback.join();
        assert!(worker_result.unwrap_err().is_cancelled());
        watchdog.unwrap();
        let delayed = observation
            .expect("actual constructor observer stage was not reached")
            .unwrap();
        assert!(
            !delayed,
            "actual TLS/client construction blocked the Tokio observer"
        );
    }

    fn bounded_command(
        mut command: std::process::Command,
        budget: Duration,
    ) -> std::process::Output {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.spawn().expect("local TLS test command must start");
        let end = std::time::Instant::now() + budget;
        loop {
            if child.try_wait().expect("local TLS child status").is_some() {
                return child.wait_with_output().expect("local TLS child output");
            }
            if std::time::Instant::now() >= end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("local TLS test command exceeded its bound");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    struct LocalTlsServer {
        child: Option<std::process::Child>,
        directory: std::path::PathBuf,
        temporary_parent: std::path::PathBuf,
        port: u16,
    }

    impl Drop for LocalTlsServer {
        fn drop(&mut self) {
            if let Some(child) = &mut self.child {
                if child.try_wait().ok().flatten().is_none() {
                    let _ = child.kill();
                }
                let _ = child.wait();
            }
            // No recursive deletion, certificate import, or persistent key store.
            if self.directory.parent() == Some(self.temporary_parent.as_path()) {
                for name in ["key.pem", "cert.pem", "openssl.cnf"] {
                    let _ = std::fs::remove_file(self.directory.join(name));
                }
                let _ = std::fs::remove_dir(&self.directory);
            }
        }
    }

    impl LocalTlsServer {
        fn command(&self) -> std::process::Command {
            let binary = if cfg!(windows) {
                std::path::Path::new(r"C:\Program Files\Git\usr\bin\openssl.exe")
            } else {
                std::path::Path::new("/usr/bin/openssl")
            };
            assert!(
                binary.is_file(),
                "OpenSSL is required for local TLS verification"
            );
            let mut command = std::process::Command::new(binary);
            command
                .current_dir(&self.directory)
                .env("OPENSSL_CONF", self.directory.join("openssl.cnf"))
                .env_remove("RANDFILE")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
            command
        }

        fn new() -> Self {
            let temporary_parent = std::env::temp_dir().canonicalize().unwrap();
            let directory =
                temporary_parent.join(format!("monitor-r16-tls-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&directory).unwrap();
            let mut fixture = Self {
                child: None,
                directory,
                temporary_parent,
                port: 0,
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(
                    &fixture.directory,
                    std::fs::Permissions::from_mode(0o700),
                )
                .unwrap();
            }
            std::fs::write(
                fixture.directory.join("openssl.cnf"),
                b"[req]\ndistinguished_name=dn\nprompt=no\n[dn]\nCN=localhost\n",
            )
            .unwrap();
            let mut generate = fixture.command();
            generate.args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-keyout",
                "key.pem",
                "-out",
                "cert.pem",
                "-days",
                "1",
                "-subj",
                "/CN=localhost",
                "-addext",
                "subjectAltName=DNS:localhost,IP:127.0.0.1",
                "-addext",
                "basicConstraints=critical,CA:FALSE",
                "-addext",
                "extendedKeyUsage=serverAuth",
            ]);
            assert!(
                bounded_command(generate, Duration::from_secs(10))
                    .status
                    .success(),
                "ephemeral certificate generation failed"
            );
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            fixture.port = listener.local_addr().unwrap().port();
            drop(listener);
            let mut server = fixture.command();
            server.args([
                "s_server",
                "-quiet",
                "-www",
                "-accept",
                &format!("127.0.0.1:{}", fixture.port),
                "-cert",
                "cert.pem",
                "-key",
                "key.pem",
            ]);
            fixture.child = Some(server.spawn().expect("local TLS server must start"));
            let end = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                assert!(
                    fixture
                        .child
                        .as_mut()
                        .unwrap()
                        .try_wait()
                        .unwrap()
                        .is_none(),
                    "local TLS server exited before readiness"
                );
                if std::net::TcpStream::connect_timeout(
                    &std::net::SocketAddr::from(([127, 0, 0, 1], fixture.port)),
                    Duration::from_millis(50),
                )
                .is_ok()
                {
                    return fixture;
                }
                assert!(
                    std::time::Instant::now() < end,
                    "local TLS readiness timed out"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn has_certificate_reason(error: &(dyn std::error::Error + 'static)) -> bool {
        let mut current = Some(error);
        for _ in 0..12 {
            let Some(error) = current else { break };
            let message = error.to_string().to_lowercase();
            if [
                "certificate",
                "unknown ca",
                "80090325",
                "-2146893019",
                "证书",
            ]
            .iter()
            .any(|needle| message.contains(needle))
            {
                return true;
            }
            current = error.source();
        }
        false
    }

    #[test]
    fn r16_default_transports_reject_untrusted_local_certificate() {
        const CHILD: &str = "BTC_MONITOR_R16_TLS_TEST_CHILD";
        const PORT: &str = "BTC_MONITOR_R16_TLS_TEST_PORT";
        if std::env::var(CHILD).as_deref() == Ok("1") {
            // Isolated test-process environment; never mutate the shared test
            // process or change the production client's proxy policy.
            assert_eq!(std::env::var("NO_PROXY").as_deref(), Ok("*"));
            assert_eq!(std::env::var("no_proxy").as_deref(), Ok("*"));
            let port: u16 = std::env::var(PORT).unwrap().parse().unwrap();
            assert_ne!(port, 0);
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let transport = Transport::build(service()).await.unwrap();
                    let ws = tokio::time::timeout(
                        Duration::from_secs(5),
                        tokio_tungstenite::connect_async_tls_with_config(
                            format!("wss://127.0.0.1:{port}/"),
                            None,
                            false,
                            Some(transport.connector.clone()),
                        ),
                    )
                    .await
                    .expect("local WS TLS verification timed out");
                    let error = match ws {
                        Err(error) => error,
                        Ok(_) => panic!("untrusted WS certificate was accepted"),
                    };
                    assert!(
                        matches!(&error, tokio_tungstenite::tungstenite::Error::Tls(_)),
                        "TCP or WebSocket protocol failure is not certificate rejection"
                    );
                    assert!(
                        has_certificate_reason(&error),
                        "WS failure must identify certificate verification"
                    );
                    let response = tokio::time::timeout(
                        Duration::from_secs(5),
                        transport
                            .client
                            .get(format!("https://127.0.0.1:{port}/"))
                            .send(),
                    )
                    .await
                    .expect("local HTTPS TLS verification timed out");
                    let error = response.expect_err("untrusted HTTPS certificate was accepted");
                    assert!(
                        error.is_connect() && has_certificate_reason(&error),
                        "HTTPS failure must identify certificate verification"
                    );
                });
            return;
        }
        // Parent owns the server and files, including if the verifier times out.
        let fixture = LocalTlsServer::new();
        let name = "btc_orderbook_wall::collector::r16_transport_tests::r16_default_transports_reject_untrusted_local_certificate";
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", name, "--test-threads=1"])
            .env(CHILD, "1")
            .env(PORT, fixture.port.to_string())
            .env("NO_PROXY", "*")
            .env("no_proxy", "*")
            .env("RUST_BACKTRACE", "0")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let output = bounded_command(command, Duration::from_secs(30));
        assert!(
            output.status.success(),
            "isolated local TLS verifier failed: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    async fn recovery(panic_first: bool) {
        let service = service();
        let builds = Arc::new(AtomicUsize::new(0));
        let count = builds.clone();
        *service.inner.transport_build_hook.lock() = Some(Box::new(move || {
            if count.fetch_add(1, Ordering::Release) == 0 {
                if panic_first {
                    panic!("synthetic-wall-constructor-panic");
                }
                anyhow::bail!("synthetic-private-constructor-error");
            }
            Ok(())
        }));
        let sessions = Arc::new(AtomicUsize::new(0));
        failing_sessions(&service, sessions.clone());
        let handle = worker(&service);
        wait_count(&sessions, 1).await;
        assert!(
            !handle.is_finished(),
            "constructor failure terminated the collector"
        );
        stop(handle).await;
        assert_eq!(
            builds.load(Ordering::Acquire),
            2,
            "failed construction must not be cached or bypass the normal retry"
        );
        assert_eq!(sessions.load(Ordering::Acquire), 1);
        let view = service.current_view(now_ms());
        assert_eq!(view["sourceStatus"], "syncing");
        assert!(!view.to_string().contains("synthetic-private"));
        assert!(service
            .inner
            .store
            .read()
            .as_ref()
            .unwrap()
            .recent(20)
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn r16_init_error_is_not_cached_and_worker_recovers() {
        recovery(false).await;
    }

    #[tokio::test]
    async fn r16_init_panic_is_isolated_and_worker_recovers() {
        recovery(true).await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn r16_cancel_during_construction_drops_result_without_starting_session() {
        let service = service();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let mut entered_tx = Some(entered_tx);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *service.inner.transport_build_hook.lock() = Some(Box::new(move || {
            entered_tx.take().unwrap().send(()).unwrap();
            let _ = release_rx.recv_timeout(Duration::from_secs(3));
            Ok(())
        }));
        let drops = Arc::new(AtomicUsize::new(0));
        *service.inner.transport_drop_probe.write() = Some(drops.clone());
        let sessions = Arc::new(AtomicUsize::new(0));
        failing_sessions(&service, sessions.clone());
        let handle = worker(&service);
        let entered = tokio::time::timeout(Duration::from_secs(5), entered_rx).await;
        handle.abort();
        let worker_result = handle.await;
        let _ = release_tx.send(());
        assert!(worker_result.unwrap_err().is_cancelled());
        entered
            .expect("actual constructor cancellation stage was not reached")
            .unwrap();
        wait_count(&drops, 1).await;
        assert_eq!(drops.load(Ordering::Acquire), 1);
        assert_eq!(
            sessions.load(Ordering::Acquire),
            0,
            "detached construction must never start a late network session"
        );
        assert_ne!(service.current_view(now_ms())["sourceStatus"], "live");
    }

    #[tokio::test]
    async fn r16_cancel_drops_pending_session_future_with_parent_worker() {
        struct Dropped(Arc<AtomicUsize>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::Release);
            }
        }
        let service = service();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let mut started_tx = Some(started_tx);
        let drops = Arc::new(AtomicUsize::new(0));
        let copied = drops.clone();
        *service.inner.session_hook.lock() = Some(Box::new(move |_| {
            let sender = started_tx.take().unwrap();
            let guard = Dropped(copied.clone());
            Box::pin(async move {
                let _guard = guard;
                let _ = sender.send(());
                futures_util::future::pending::<()>().await;
                Ok(())
            })
        }));
        let handle = worker(&service);
        tokio::time::timeout(Duration::from_secs(10), started_rx)
            .await
            .unwrap()
            .unwrap();
        stop(handle).await;
        assert_eq!(drops.load(Ordering::Acquire), 1);
        assert_ne!(service.current_view(now_ms())["sourceStatus"], "live");
        assert!(service
            .inner
            .store
            .read()
            .as_ref()
            .unwrap()
            .recent(20)
            .unwrap()
            .is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_cannot_change_symbol_or_echo_raw_payload_errors() {
        assert!(parse_frame(r#"{"s":"BTCUSDT","e":"depthUpdate"}"#).is_ok());
        assert!(parse_frame(r#"{"s":"ETHUSDT","e":"depthUpdate"}"#).is_err());
        assert_eq!(
            parse_frame("private_token_value").unwrap_err().to_string(),
            "depth_invalid_json"
        );
    }

    #[tokio::test]
    async fn catch_up_drains_all_ready_frames_without_publishing_live_or_events() {
        let mut settings = super::super::Settings::from_lookup(true, |_| None);
        settings.enabled = true;
        let service = WallService::new(settings, std::path::PathBuf::from(":memory:"));
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = Engine::default();
        engine
            .install_snapshot(
                &serde_json::json!({"lastUpdateId":100,
            "bids":[["99900","10"],["98000","10"]],"asks":[["100100","10"],["102000","10"]]}),
                at,
            )
            .unwrap();
        let make_frame = |id: u64, quantity: &str| {
            serde_json::json!({"s":"BTCUSDT","e":"depthUpdate",
            "U":id,"u":id,"pu":id-1,"E":at,"b":[["99000",quantity]],"a":[]})
        };
        engine
            .apply_update(&make_frame(100, "1200"), at, false)
            .unwrap();
        let queued = vec![
            Ok(Message::Text(make_frame(101, "3000").to_string())),
            Ok(Message::Text(make_frame(102, "0").to_string())),
        ];
        let mut reader = futures_util::stream::iter(queued).chain(futures_util::stream::pending());
        let mut writer = futures_util::sink::drain()
            .sink_map_err(|never: std::convert::Infallible| match never {});
        replay_ready(&service, &store, &mut engine, &mut reader, &mut writer, 100)
            .await
            .unwrap();
        assert_eq!(engine.views(at)[0].quantity_btc, 0.0);
        assert_eq!(engine.status(at).update_count, 3);
        assert_eq!(service.current_view(at)["sourceStatus"], "syncing");
        assert!(store.recent(30).unwrap().is_empty());
    }

    #[tokio::test]
    async fn stale_pre_snapshot_frames_are_discarded_without_making_bootstrap_live() {
        let service = WallService::new(
            super::super::Settings::from_lookup(true, |_| None),
            std::path::PathBuf::from(":memory:"),
        );
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = Engine::default();
        engine
            .install_snapshot(
                &serde_json::json!({"lastUpdateId":100,
            "bids":[["99900","10"],["98000","10"]],"asks":[["100100","10"],["102000","10"]]}),
                at,
            )
            .unwrap();
        let old = serde_json::json!({"s":"BTCUSDT","e":"depthUpdate","U":98,"u":99,"pu":97,
            "E":at-6000,"b":[["99000","1200"]],"a":[]});
        apply_baseline(&service, &store, &mut engine, &old, 100)
            .await
            .unwrap();
        assert_eq!(engine.status(at).status, "syncing");
        assert!(engine.views(at).is_empty());
        assert!(store.recent(30).unwrap().is_empty());
    }

    #[test]
    fn aligned_or_duplicate_source_at_the_fence_does_not_enable_live() {
        let at = now_ms();
        let mut engine = Engine::default();
        engine
            .install_snapshot(
                &serde_json::json!({"lastUpdateId":100,
            "bids":[["99900","10"],["98000","10"]],"asks":[["100100","10"],["102000","10"]]}),
                at,
            )
            .unwrap();
        let frame = |id: u64, source| {
            serde_json::json!({"s":"BTCUSDT","e":"depthUpdate",
            "U":id,"u":id,"pu":id-1,"E":source,"b":[],"a":[]})
        };
        engine.apply_update(&frame(100, at), at, false).unwrap();
        assert!(!crossed_live_fence(&engine, at, at));
        engine
            .apply_update(&frame(100, at + 1), at + 1, false)
            .unwrap();
        assert!(!crossed_live_fence(&engine, at, at + 1));
        engine
            .apply_update(&frame(101, at + 1), at + 1, false)
            .unwrap();
        assert!(crossed_live_fence(&engine, at, at + 1));
        assert!(!crossed_live_fence(&engine, at, at + 4001));
    }
}

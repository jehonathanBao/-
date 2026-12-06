use bacm_anomaly::config::Config;

#[test]
fn defaults_are_read_only_disabled_and_bounded() {
    let config = Config::from_lookup(|_| None).unwrap();
    assert!(!config.enabled);
    assert!(!config.discord_enabled);
    assert_eq!(config.disk_limit_bytes, 150_000_000_000);
    assert_eq!(config.memory_limit_bytes, 1536 * 1024 * 1024);
    assert!(config.max_symbols <= 1200);
    assert!(config.queue_capacity <= 8192);
}

#[test]
fn caps_cannot_be_raised_above_authorized_budget() {
    for (key, value) in [
        ("BACM_DISK_LIMIT_BYTES", "150000000001"),
        ("BACM_MEMORY_LIMIT_BYTES", "1610612737"),
        ("BACM_MAX_SYMBOLS", "1201"),
        ("BACM_QUEUE_CAPACITY", "8193"),
        ("BACM_ENABLED", "maybe"),
    ] {
        assert!(Config::from_lookup(|k| (k == key).then(|| value.to_string())).is_err());
    }
}

#[test]
fn debug_configuration_never_reads_or_displays_credentials() {
    let config = Config::from_lookup(|key| {
        assert!(!key.contains("WEBHOOK") && !key.contains("TOKEN"));
        None
    })
    .unwrap();
    assert!(!format!("{config:?}").contains("https://"));
}

use bacm_anomaly::ws_proxy::local_proxy;
#[test]
fn optional_proxy_is_explicit_loopback_only_and_has_no_credentials_or_arbitrary_target() {
    assert_eq!(
        local_proxy("http://127.0.0.1:7890").unwrap(),
        ("127.0.0.1".into(), 7890)
    );
    for input in [
        "http://example.com:7890",
        "http://user:secret@127.0.0.1:7890",
        "http://127.0.0.1:7890/path",
        "https://127.0.0.1:7890",
        "http://127.0.0.1:7890/?url=elsewhere",
    ] {
        assert!(local_proxy(input).is_err());
    }
}

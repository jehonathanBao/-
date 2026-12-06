use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::{
    types::{DataState, TraderContextSnapshot},
    TraderContextRuntime,
};

fn observed() -> TraderContextSnapshot {
    let mut snapshot = TraderContextSnapshot::empty(DataState::Fresh, "no_cases");
    snapshot.as_of_ms = Some(100_000);
    snapshot.evidence_cutoff_ms = Some(100_000);
    snapshot.calculated_at_ms = Some(100_010);
    snapshot.published_at_ms = Some(100_020);
    snapshot.expires_at_ms = Some(115_000);
    snapshot
}

#[test]
fn publication_preserves_observation_clocks_and_expires_without_get_renewal() {
    let runtime = TraderContextRuntime::default();
    assert!(runtime.publish(observed(), 100_020));
    let first = runtime.snapshot(true, 100_100);
    let second = runtime.snapshot(true, 100_200);
    assert_eq!(first.data_state, DataState::Fresh);
    assert_eq!(first.as_of_ms, second.as_of_ms);
    assert_eq!(first.published_at_ms, second.published_at_ms);
    let stale = runtime.snapshot(true, 116_000);
    assert_eq!(stale.data_state, DataState::Stale);
    assert_eq!(stale.published_at_ms, Some(100_020));
    assert_eq!(
        runtime.snapshot(false, 100_100).data_state,
        DataState::Disabled
    );
}

#[test]
fn expired_future_and_backwards_publication_cannot_replace_current_snapshot() {
    let runtime = TraderContextRuntime::default();
    assert!(!runtime.publish(observed(), 116_000));
    assert!(!runtime.publish(observed(), 99_000));
    assert!(runtime.publish(observed(), 100_020));
    let mut backwards = observed();
    backwards.as_of_ms = Some(99_000);
    assert!(!runtime.publish(backwards, 100_030));
    assert_eq!(runtime.snapshot(true, 100_040).as_of_ms, Some(100_000));
}

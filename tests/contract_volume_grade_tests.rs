#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_grade::assess_btc_behavior_grade,
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::{
        ContractFlowBucket, ContractWhaleDirection, ContractWhaleMarketType, ContractWhaleSignal,
    },
    volume_grade::{
        apply_volume_grade, assess_volume_grade, canonical_grade_version, is_volume_grade_version,
        matches_source, VOLUME_GRADE_POLICY,
    },
};

const END: i64 = 1_791_234_000_000;

fn source(symbol: &str) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":"source-event", "ts":END - 1, "symbol":symbol, "windowSec":5,
        "signalType":"aggressive_buy", "direction":"buy", "severity":"high", "score":95,
        "totalVolumeBtc":100.0, "netVolumeBtc":60.0, "totalNotionalUsd":8_000_000.0,
        "dominance":0.8, "priceMovePct":0.1, "mainExchange":"binance", "exchanges":[],
        "dataQuality":95, "discordEligible":false, "discordSent":false,
        "discordReason":"candidate", "finalResult":"candidate",
        "readOnly":true, "analysisOnly":true, "executionEnabled":false
    }))
    .unwrap()
}

// A binary-exact 0.25 base per observed second avoids decimal rounding at the
// policy floors; a single excess row supplies the remaining measured volume.
fn buckets(symbol: &str, seconds: u64, total: f64, net: f64) -> Vec<ContractFlowBucket> {
    let mut rows = (0..seconds)
        .map(|second| ContractFlowBucket {
            ts_bucket: END - (seconds - second) as i64 * 1000,
            exchange: "binance".into(),
            symbol: symbol.into(),
            buy_volume_btc: 0.125,
            sell_volume_btc: 0.125,
            trade_count: 2,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let extra = total - seconds as f64 * 0.25;
    rows[0].buy_volume_btc += (extra + net) / 2.0;
    rows[0].sell_volume_btc += (extra - net) / 2.0;
    assert!(rows[0].buy_volume_btc >= 0.0 && rows[0].sell_volume_btc >= 0.0);
    rows
}

fn diagnostic() -> ContractEventImpactAssessment {
    ContractEventImpactAssessment {
        event_id: "unrelated-peak".into(),
        episode_id: "unrelated-episode".into(),
        symbol: "BTC".into(),
        grade_version: "configured_btc_behavior_v1".into(),
        grade: Grade::S,
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: vec!["baseline_warming_up".into()],
        assessed_at_ms: END + 10_000,
        evidence: ImpactGradeEvidence::default(),
    }
}

#[test]
fn every_native_floor_requires_both_total_and_net_for_each_symbol() {
    for (symbol, floors) in [
        (
            "BTC",
            [
                (Grade::C, 200.0, 80.0),
                (Grade::B, 1000.0, 400.0),
                (Grade::A, 3000.0, 1200.0),
                (Grade::S, 6000.0, 2500.0),
            ],
        ),
        (
            "ETH",
            [
                (Grade::C, 6000.0, 2000.0),
                (Grade::B, 30000.0, 9000.0),
                (Grade::A, 80000.0, 25000.0),
                (Grade::S, 160000.0, 55000.0),
            ],
        ),
    ] {
        for (grade, total, net) in floors {
            let exact =
                assess_volume_grade(&source(symbol), &buckets(symbol, 300, total, net), END + 1);
            assert_eq!(exact.grade, Some(grade), "{symbol} {grade:?} exact floor");
            for (lower_total, lower_net) in [(total - 1.0, net), (total, net - 1.0)] {
                let below = assess_volume_grade(
                    &source(symbol),
                    &buckets(symbol, 300, lower_total, lower_net),
                    END + 1,
                );
                assert_ne!(
                    below.grade,
                    Some(grade),
                    "{symbol} {grade:?} must satisfy both floors"
                );
            }
        }
    }
}

#[test]
fn reference_timeframes_and_rough_s_candidate_are_explicit() {
    for (grade, total, net, timeframe) in [
        (Grade::C, 200.0, 80.0, "1m-5m"),
        (Grade::B, 1000.0, 400.0, "15m"),
        (Grade::A, 3000.0, 1200.0, "1h"),
        (Grade::S, 6000.0, 2500.0, "4h"),
    ] {
        let value = assess_volume_grade(&source("BTC"), &buckets("BTC", 300, total, net), END + 1);
        assert_eq!(value.reference_timeframe.as_deref(), Some(timeframe));
        assert_eq!(value.calibration_status, "rough_estimate");
        assert_eq!(value.is_candidate, grade == Grade::S);
        assert_eq!(value.policy_version, VOLUME_GRADE_POLICY);
        assert_eq!(
            value.availability_semantics,
            "read_at_assessment_not_historical_receive_time"
        );
        assert!(value
            .quantity_basis
            .contains("not_proven_full_market_capture"));
    }
}

#[test]
fn buy_and_sell_are_mirrors_and_direction_conflicts_fail_closed() {
    let rows = buckets("BTC", 300, 3000.0, 1200.0);
    let buy = assess_volume_grade(&source("BTC"), &rows, END + 1);
    let mut sell_source = source("BTC");
    sell_source.direction = ContractWhaleDirection::Sell;
    sell_source.net_volume_btc = -60.0;
    let mut sell_rows = rows.clone();
    for row in &mut sell_rows {
        std::mem::swap(&mut row.buy_volume_btc, &mut row.sell_volume_btc);
    }
    let sell = assess_volume_grade(&sell_source, &sell_rows, END + 1);
    assert_eq!(sell.grade, buy.grade);
    assert_eq!(sell.direction.as_deref(), Some("sell"));
    assert_eq!(sell.net_volume_base, Some(-1200.0));
    let conflict = assess_volume_grade(&source("BTC"), &sell_rows, END + 1);
    assert!(conflict.grade.is_none());
    assert!(conflict
        .reason_codes
        .iter()
        .any(|code| code.contains("direction_conflict")));
    let mut unknown = source("BTC");
    unknown.direction = ContractWhaleDirection::Absorption;
    let value = apply_volume_grade(&diagnostic(), &unknown, &sell_rows, END + 1);
    assert_eq!(value.evidence.volume_rating.unwrap().grade, Some(Grade::A));
    assert_eq!(unknown.direction, ContractWhaleDirection::Absorption);
}

#[test]
fn huge_two_sided_flow_with_small_net_has_no_unconditional_c_fallback() {
    let value = assess_volume_grade(
        &source("BTC"),
        &buckets("BTC", 300, 1_000_000.0, 79.0),
        END + 1,
    );
    assert!(value.grade.is_none());
    assert!(value
        .reason_codes
        .iter()
        .any(|reason| reason.contains("below_minimum")));
    let applied = apply_volume_grade(
        &diagnostic(),
        &source("BTC"),
        &buckets("BTC", 300, 1_000_000.0, 79.0),
        END + 1,
    );
    assert_eq!(applied.state, ImpactGradeState::EvidenceInsufficient);
    assert_eq!(applied.status, AssessmentStatus::EvidenceMissing);
    assert!(applied.evidence.volume_rating.unwrap().grade.is_none());
}

#[test]
fn five_seconds_cannot_impersonate_five_minutes() {
    let value = assess_volume_grade(&source("BTC"), &buckets("BTC", 5, 6000.0, 2500.0), END + 1);
    assert!(value.grade.is_none());
    assert_eq!(value.windows[0].observed_seconds, 5);
    assert!(value
        .reason_codes
        .iter()
        .any(|reason| reason.contains("coverage")));
}

#[test]
fn rolling_windows_are_independent_and_equal_grade_prefers_shorter_window() {
    let mut rows = buckets("BTC", 900, 1225.0, 400.0);
    // Relocate the excess into the five-minute subwindow: the 15m total is
    // 1150, the 5m total is 1000, and each net is 400. They must not be added.
    rows[0].buy_volume_btc = 0.125;
    rows[0].sell_volume_btc = 0.125;
    rows[600].buy_volume_btc += 662.5;
    rows[600].sell_volume_btc += 262.5;
    let value = assess_volume_grade(&source("BTC"), &rows, END + 1);
    assert_eq!(value.grade, Some(Grade::B));
    assert_eq!(value.selected_window_sec, Some(300));
    assert_eq!(value.total_volume_base, Some(1000.0));
    assert_eq!(value.windows[1].total_base, 1150.0);
    let only_long = assess_volume_grade(
        &source("BTC"),
        &buckets("BTC", 900, 3000.0, 1200.0),
        END + 1,
    );
    assert_eq!(only_long.grade, Some(Grade::A));
    assert_eq!(only_long.selected_window_sec, Some(900));
}

#[test]
fn identical_duplicates_dedupe_but_conflicting_duplicates_reject() {
    let mut rows = buckets("BTC", 300, 1000.0, 400.0);
    rows.push(rows[0].clone());
    let value = assess_volume_grade(&source("BTC"), &rows, END + 1);
    assert_eq!(value.total_volume_base, Some(1000.0));
    assert_eq!(value.windows[0].observed_seconds, 300);
    rows.last_mut().unwrap().buy_volume_btc += 1.0;
    let conflict = assess_volume_grade(&source("BTC"), &rows, END + 1);
    assert!(conflict.grade.is_none());
    assert!(conflict
        .reason_codes
        .iter()
        .any(|reason| reason.contains("conflicting_duplicate")));
}

#[test]
fn invalid_values_and_mixed_venue_symbol_market_never_create_a_grade() {
    for change in 0..8 {
        let mut rows = buckets("BTC", 300, 6000.0, 2500.0);
        match change {
            0 => rows[100].buy_volume_btc = f64::NAN,
            1 => rows[100].sell_volume_btc = -1.0,
            2 => rows[100].buy_notional_usd = f64::INFINITY,
            3 => rows[100].exchange = "okx".into(),
            4 => rows[100].symbol = "ETH".into(),
            5 => rows[100].market_type = ContractWhaleMarketType::Spot,
            6 => rows[100].vwap = Some(f64::NAN),
            _ => rows[100].ts_bucket += 1,
        }
        let value = assess_volume_grade(&source("BTC"), &rows, END + 1);
        assert!(value.grade.is_none(), "invalid input case {change}");
        assert!(serde_json::to_string(&value).is_ok());
    }
}

#[test]
fn future_and_open_buckets_are_ignored_at_native_complete_second_cutoff() {
    let mut native_source = source("BTC");
    native_source.ts = END + 400;
    let rows = buckets("BTC", 300, 1000.0, 400.0);
    let expected = assess_volume_grade(&native_source, &rows, END + 500);
    let mut future = rows.clone();
    let mut open = rows[0].clone();
    open.ts_bucket = END;
    open.buy_volume_btc = 1_000_000.0;
    future.push(open.clone());
    open.ts_bucket = END + 50_000;
    future.push(open);
    let actual = assess_volume_grade(&native_source, &future, END + 60_000);
    assert_eq!(actual.source_cutoff_ms, END + 401);
    assert_eq!(actual.grade, expected.grade);
    assert_eq!(actual.total_volume_base, expected.total_volume_base);
    assert!(actual
        .reason_codes
        .iter()
        .any(|reason| reason.contains("after_cutoff_ignored")));
}

#[test]
fn eighty_percent_coverage_is_inclusive_and_long_internal_or_boundary_gaps_reject() {
    let full = buckets("BTC", 300, 3000.0, 1200.0);
    let exactly_eighty = full
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 5 != 1)
        .map(|(_, row)| row.clone())
        .collect::<Vec<_>>();
    let value = assess_volume_grade(&source("BTC"), &exactly_eighty, END + 1);
    assert_eq!(value.grade, Some(Grade::B)); // missing observed quantity is not filled as zero
    assert_eq!(value.windows[0].observed_seconds, 240);
    let mut below = exactly_eighty.clone();
    below.pop();
    assert!(assess_volume_grade(&source("BTC"), &below, END + 1)
        .grade
        .is_none());
    for bad in [
        full.iter()
            .enumerate()
            .filter(|(i, _)| !(80..96).contains(i))
            .map(|(_, row)| row.clone())
            .collect::<Vec<_>>(),
        full[16..].to_vec(),
        full[..284].to_vec(),
    ] {
        let value = assess_volume_grade(&source("BTC"), &bad, END + 1);
        assert!(value.grade.is_none());
        assert!(value
            .reason_codes
            .iter()
            .any(|reason| reason.contains("gap")));
    }
}

#[test]
fn source_safety_quality_time_and_native_units_are_validated() {
    let rows = buckets("BTC", 300, 6000.0, 2500.0);
    for change in 0..9 {
        let mut invalid = source("BTC");
        match change {
            0 => invalid.read_only = false,
            1 => invalid.execution_enabled = true,
            2 => invalid.data_quality = 79,
            3 => invalid.ts = END + 1,
            4 => invalid.market_type = ContractWhaleMarketType::Spot,
            5 => invalid.symbol = "SOL".into(),
            6 => invalid.total_volume_btc = f64::INFINITY,
            7 => invalid.net_volume_btc = -60.0,
            _ => invalid.ts = 0,
        }
        assert!(
            assess_volume_grade(&invalid, &rows, END + 1)
                .grade
                .is_none(),
            "source case {change}"
        );
    }
    let mut exact_quality = source("BTC");
    exact_quality.data_quality = 80;
    assert_eq!(
        assess_volume_grade(&exact_quality, &rows, END + 1).grade,
        Some(Grade::S)
    );
    let eth = assess_volume_grade(
        &source("ETH"),
        &buckets("ETH", 300, 6000.0, 2500.0),
        END + 1,
    );
    assert_eq!(eth.grade, Some(Grade::C));
}

#[test]
fn source_identity_and_existing_behavior_diagnostics_are_retained() {
    let src = source("BTC");
    let mut old = assess_btc_behavior_grade(&diagnostic(), &src, &[], END + 1);
    old.event_id = "peak-id".into();
    let before = serde_json::to_value(old.evidence.behavior_rating.as_ref()).unwrap();
    let value = apply_volume_grade(&old, &src, &buckets("BTC", 300, 1000.0, 400.0), END + 5_000);
    assert_eq!(value.event_id, src.id);
    assert_eq!(value.grade, Grade::B);
    assert_eq!(value.state, ImpactGradeState::Confirmed);
    assert_eq!(value.status, AssessmentStatus::Graded);
    assert_eq!(value.grade_version, "configured_volume_timeframe_v1");
    assert_eq!(value.assessed_at_ms, END + 5_000);
    assert_eq!(
        serde_json::to_value(value.evidence.behavior_rating.as_ref()).unwrap(),
        before
    );
    assert_eq!(
        value
            .evidence
            .volume_rating
            .as_ref()
            .unwrap()
            .source_event_id,
        src.id
    );
    assert!(!value.reason_codes.contains(&"baseline_warming_up".into()));
    assert!(matches_source(&value, &src, true));
    let mut wrong = value.clone();
    wrong.evidence.volume_rating.as_mut().unwrap().grade = Some(Grade::S);
    assert!(!matches_source(&wrong, &src, true));
    wrong = value.clone();
    wrong
        .evidence
        .volume_rating
        .as_mut()
        .unwrap()
        .source_cutoff_ms += 1000;
    assert!(!matches_source(&wrong, &src, false));
    wrong = value.clone();
    wrong
        .evidence
        .volume_rating
        .as_mut()
        .unwrap()
        .source_cutoff_ms -= 1000;
    assert!(!matches_source(&wrong, &src, true));
    // Moving only the header cutoff leaves future window proof behind.
    assert!(!matches_source(&wrong, &src, false));
    wrong.event_id = "different-event".into();
    assert!(!matches_source(&wrong, &src, false));
}

#[test]
fn volume_version_is_idempotent_and_does_not_rename_legacy_behavior_policy() {
    for symbol in ["BTC", "ETH"] {
        assert_eq!(
            canonical_grade_version(symbol, "v3"),
            "v3_volume_timeframe_v1"
        );
        assert_eq!(
            canonical_grade_version(symbol, "v3_btc_behavior_v1"),
            "v3_volume_timeframe_v1"
        );
        assert_eq!(
            canonical_grade_version(symbol, "v3_volume_timeframe_v1"),
            "v3_volume_timeframe_v1"
        );
        assert!(is_volume_grade_version(&canonical_grade_version(
            symbol, "v3"
        )));
    }
    assert_eq!(canonical_grade_version("SOL", "v3"), "v3");
    assert!(!is_volume_grade_version("v3_btc_behavior_v1"));
    assert_eq!(
        btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_grade::canonical_grade_version(
            "BTC", "v3"
        ),
        "v3_btc_behavior_v1"
    );
}

#[test]
fn serialization_is_camel_case_and_legacy_evidence_deserializes() {
    let value = assess_volume_grade(&source("BTC"), &buckets("BTC", 300, 1000.0, 400.0), END + 1);
    let json = serde_json::to_value(value).unwrap();
    assert_eq!(json["grade"], "B");
    assert_eq!(json["selectedWindowSec"], 300);
    assert_eq!(json["windows"][0]["expectedSeconds"], 300);
    assert!(json.get("policy_version").is_none());
    let legacy = serde_json::to_value(ImpactGradeEvidence::default()).unwrap();
    assert!(legacy.get("volumeRating").is_none());
    let loaded: ImpactGradeEvidence = serde_json::from_value(legacy).unwrap();
    assert!(loaded.volume_rating.is_none());
}

#[test]
fn exact_source_cutoff_is_distinct_from_complete_window_end() {
    let mut src = source("BTC");
    src.ts = END + 400;
    let applied = apply_volume_grade(
        &diagnostic(),
        &src,
        &buckets("BTC", 300, 1000.0, 400.0),
        END + 401,
    );
    let rating = applied.evidence.volume_rating.as_ref().unwrap();
    assert_eq!(rating.source_cutoff_ms, END + 401);
    assert!(rating.windows.iter().all(|window| window.end_ms == END));
    assert_eq!(applied.grade, Grade::B);
    assert!(matches_source(&applied, &src, true));
}

#[test]
fn extreme_invalid_timestamps_return_unavailable_without_panicking() {
    for ts in [i64::MIN, i64::MAX] {
        let mut src = source("BTC");
        src.ts = ts;
        let value = assess_volume_grade(&src, &[], END + 1);
        assert!(value.grade.is_none());
        assert!(serde_json::to_string(&value).is_ok());
    }
}

#[test]
fn zero_quantity_rows_do_not_invent_active_second_coverage() {
    let mut rows = buckets("BTC", 300, 6000.0, 2500.0);
    for row in &mut rows[1..] {
        row.buy_volume_btc = 0.0;
        row.sell_volume_btc = 0.0;
        row.trade_count = 0;
    }
    let value = assess_volume_grade(&source("BTC"), &rows, END + 1);
    assert!(value.grade.is_none());
    assert_eq!(value.windows[0].observed_seconds, 1);
}

#[test]
fn each_window_must_agree_with_the_source_direction_independently() {
    let mut rows = buckets("BTC", 900, 7225.0, -2100.0);
    // The older 10m is net sell; the latest 5m is a valid net-buy B. A larger
    // opposite-direction 15m window cannot displace the source's matching B.
    rows[0].buy_volume_btc = 0.125 + 2000.0;
    rows[0].sell_volume_btc = 0.125 + 4500.0;
    rows[600].buy_volume_btc += 662.5;
    rows[600].sell_volume_btc += 262.5;
    let value = assess_volume_grade(&source("BTC"), &rows, END + 1);
    assert_eq!(value.grade, Some(Grade::B));
    assert_eq!(value.selected_window_sec, Some(300));
    assert!(value.windows[1].grade.is_none());
    assert!(value.windows[1]
        .reason_codes
        .iter()
        .any(|reason| reason.contains("direction_conflict")));
}

#[test]
fn unavailable_snapshot_matching_requires_unavailable_state_and_status() {
    let src = source("BTC");
    let mut value = apply_volume_grade(&diagnostic(), &src, &[], END + 1);
    assert!(matches_source(&value, &src, true));
    value.status = AssessmentStatus::Graded;
    assert!(!matches_source(&value, &src, true));
    value.status = AssessmentStatus::EvidenceMissing;
    value.state = ImpactGradeState::Confirmed;
    assert!(!matches_source(&value, &src, true));
}

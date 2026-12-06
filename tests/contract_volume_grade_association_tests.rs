#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::{ContractFlowBucket, ContractWhaleDirection, ContractWhaleSignal},
    volume_grade::{apply_volume_grade, matches_source, VolumeRatingEvidence},
};

const END: i64 = 1_791_234_000_000;

fn source(symbol: &str) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":"association-source", "ts":END - 1, "symbol":symbol, "windowSec":5,
        "signalType":"aggressive_buy", "direction":"buy", "severity":"high", "score":95,
        "totalVolumeBtc":100.0, "netVolumeBtc":60.0, "totalNotionalUsd":8_000_000.0,
        "dominance":0.8, "priceMovePct":0.1, "mainExchange":"binance", "exchanges":[],
        "dataQuality":95, "discordEligible":false, "discordSent":false,
        "discordReason":"candidate", "finalResult":"candidate",
        "readOnly":true, "analysisOnly":true, "executionEnabled":false
    }))
    .unwrap()
}

fn buckets(symbol: &str, seconds: u64, total: f64, net: f64) -> Vec<ContractFlowBucket> {
    let mut rows = (0..seconds)
        .map(|i| ContractFlowBucket {
            ts_bucket: END - (seconds - i) as i64 * 1000,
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
    rows
}

fn assessment(symbol: &str, seconds: u64, total: f64, net: f64) -> ContractEventImpactAssessment {
    let src = source(symbol);
    apply_volume_grade(
        &ContractEventImpactAssessment {
            event_id: src.id.clone(),
            episode_id: "diagnostic".into(),
            symbol: symbol.into(),
            grade_version: "test_v1".into(),
            grade: Grade::C,
            state: ImpactGradeState::Confirmed,
            status: AssessmentStatus::Graded,
            reason_codes: Vec::new(),
            assessed_at_ms: END + 1,
            evidence: ImpactGradeEvidence::default(),
        },
        &src,
        &buckets(symbol, seconds, total, net),
        END + 1,
    )
}

fn rating(value: &mut ContractEventImpactAssessment) -> &mut VolumeRatingEvidence {
    value.evidence.volume_rating.as_mut().unwrap()
}

#[test]
fn graded_snapshot_requires_its_windows_and_every_selected_measurement() {
    for case in 0..8 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let proof = rating(&mut value);
        match case {
            0 => proof.windows.clear(),
            1 => proof.selected_window_sec = None,
            2 => proof.reference_timeframe = None,
            3 => proof.direction = None,
            4 => proof.total_volume_base = None,
            5 => proof.net_volume_base = None,
            6 => proof.abs_net_volume_base = None,
            _ => proof.windows.pop().map(|_| ()).unwrap(),
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "missing field {case}"
        );
    }
}

#[test]
fn graded_snapshot_requires_truthful_basis_policy_and_availability() {
    for case in 0..6 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let proof = rating(&mut value);
        match case {
            0 => proof.quantity_basis = "full_market".into(),
            1 => proof.availability_semantics = "historically_received".into(),
            2 => proof.calibration_status = "calibrated".into(),
            3 => proof.policy_version = "other_policy".into(),
            4 => proof.reference_timeframe = Some("4h".into()),
            _ => proof.is_candidate = true,
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "false identity {case}"
        );
    }
}

#[test]
fn every_window_requires_native_closed_boundaries_and_unique_known_identity() {
    for case in 0..10 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let proof = rating(&mut value);
        match case {
            0 => proof.windows[0].end_ms += 1000,
            1 => proof.windows[0].start_ms -= 1,
            2 => proof.windows[1].end_ms += 1000,
            3 => proof.windows[1].start_ms += 1000,
            4 => proof.windows[0].window_sec = 5,
            5 => proof.windows[1].window_sec = 300,
            6 => proof.windows[0].expected_seconds = 5,
            7 => proof.windows[1].expected_seconds = 300,
            8 => proof.selected_window_sec = Some(5),
            _ => proof.source_cutoff_ms -= 1000,
        }
        assert!(
            !matches_source(&value, &source("BTC"), false),
            "window shape {case}"
        );
    }
}

#[test]
fn both_windows_require_finite_consistent_nonnegative_arithmetic() {
    for index in 0..2 {
        for case in 0..9 {
            let mut value = assessment("BTC", 300, 3000.0, 1200.0);
            let window = &mut rating(&mut value).windows[index];
            match case {
                0 => window.buy_base = f64::NAN,
                1 => window.sell_base = f64::INFINITY,
                2 => window.total_base = -1.0,
                3 => window.net_base = f64::NEG_INFINITY,
                4 => window.total_base += 1.0,
                5 => window.net_base += 1.0,
                6 => window.buy_base = -1.0,
                7 => window.sell_base = -1.0,
                _ => {
                    window.buy_base = f64::MAX;
                    window.sell_base = f64::MAX;
                    window.total_base = f64::MAX;
                }
            }
            assert!(
                !matches_source(&value, &source("BTC"), true),
                "window {index} arithmetic {case}"
            );
        }
    }
}

#[test]
fn selected_totals_abs_net_and_direction_must_equal_the_selected_window() {
    for case in 0..7 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let proof = rating(&mut value);
        match case {
            0 => proof.total_volume_base = Some(3001.0),
            1 => proof.net_volume_base = Some(1201.0),
            2 => proof.abs_net_volume_base = Some(-1200.0),
            3 => proof.direction = Some("sell".into()),
            4 => proof.total_volume_base = Some(f64::INFINITY),
            5 => proof.net_volume_base = Some(f64::NAN),
            _ => proof.abs_net_volume_base = Some(1201.0),
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "selected mismatch {case}"
        );
    }
}

#[test]
fn graded_windows_require_coverage_gap_and_status_proof() {
    for case in 0..8 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let window = &mut rating(&mut value).windows[0];
        match case {
            0 => window.observed_seconds = 239,
            1 => window.observed_seconds = 301,
            2 => window.max_gap_ms = 15_001,
            3 => window.max_gap_ms = -1,
            4 => window.max_gap_ms = 0,
            5 => window.status = "unavailable".into(),
            6 => window.grade = None,
            _ => window
                .reason_codes
                .push("volume_conflicting_duplicate_second".into()),
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "graded coverage {case}"
        );
    }
}

#[test]
fn secondary_unavailable_window_still_requires_honest_shape_and_arithmetic() {
    for case in 0..4 {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        let window = &mut rating(&mut value).windows[1];
        match case {
            0 => window.observed_seconds = 901,
            1 => window.max_gap_ms = 900_001,
            2 => window.status = "graded".into(),
            _ => window.reason_codes.clear(),
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "unavailable shape {case}"
        );
    }
}

#[test]
fn valid_primary_survives_honestly_unavailable_secondary_window() {
    let mut value = assessment("BTC", 300, 3000.0, 1200.0);
    assert!(matches_source(&value, &source("BTC"), true));
    let window = &mut rating(&mut value).windows[1];
    window.buy_base = 0.0;
    window.sell_base = 0.0;
    window.total_base = 0.0;
    window.net_base = 0.0;
    window.observed_seconds = 0;
    window.max_gap_ms = 900_000;
    assert!(matches_source(&value, &source("BTC"), true));
}

#[test]
fn grade_must_equal_native_amount_tier_for_btc_and_eth() {
    for (symbol, total, net) in [("BTC", 1000.0, 400.0), ("ETH", 30000.0, 9000.0)] {
        let mut value = assessment(symbol, 300, total, net);
        value.grade = Grade::S;
        let proof = rating(&mut value);
        proof.grade = Some(Grade::S);
        proof.reference_timeframe = Some("4h".into());
        proof.is_candidate = true;
        proof.windows[0].grade = Some(Grade::S);
        assert!(
            !matches_source(&value, &source(symbol), true),
            "{symbol} inflated tier"
        );
    }
}

#[test]
fn selected_window_must_be_highest_tier_and_shorter_on_a_tie() {
    for (long_total, long_net) in [(3000.0, 1200.0), (1225.0, 400.0)] {
        let mut value = assessment("BTC", 900, long_total, long_net);
        let proof = rating(&mut value);
        let short = &mut proof.windows[0];
        short.buy_base = 700.0;
        short.sell_base = 300.0;
        short.total_base = 1000.0;
        short.net_base = 400.0;
        short.grade = Some(Grade::B);
        short.status = "graded".into();
        short.reason_codes.clear();
        let selected = if long_total == 3000.0 { 0 } else { 1 };
        let chosen = proof.windows[selected].clone();
        proof.grade = chosen.grade;
        proof.selected_window_sec = Some(chosen.window_sec);
        proof.total_volume_base = Some(chosen.total_base);
        proof.net_volume_base = Some(chosen.net_base);
        proof.abs_net_volume_base = Some(chosen.net_base.abs());
        proof.reference_timeframe = Some("15m".into());
        value.grade = Grade::B;
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "incorrect selected window {selected}"
        );
    }
}

#[test]
fn ungraded_snapshot_cannot_keep_selected_fields_or_hide_a_graded_window() {
    for case in 0..7 {
        let mut value = assessment("BTC", 5, 1000.0, 400.0);
        let proof = rating(&mut value);
        match case {
            0 => proof.selected_window_sec = Some(300),
            1 => proof.reference_timeframe = Some("15m".into()),
            2 => proof.direction = Some("buy".into()),
            3 => proof.total_volume_base = Some(0.0),
            4 => proof.net_volume_base = Some(0.0),
            5 => proof.abs_net_volume_base = Some(0.0),
            _ => proof.windows[0].grade = Some(Grade::B),
        }
        assert!(
            !matches_source(&value, &source("BTC"), true),
            "ungraded contradiction {case}"
        );
    }
}

#[test]
fn merged_display_accepts_a_coherent_earlier_cutoff_while_delivery_requires_exact() {
    let value = assessment("BTC", 300, 3000.0, 1200.0);
    let mut merged = source("BTC");
    merged.ts += 1000;
    assert!(matches_source(&value, &merged, false));
    assert!(!matches_source(&value, &merged, true));
}

#[test]
fn source_integrity_and_assessment_time_are_rechecked_for_graded_evidence() {
    for case in 0..7 {
        let value = assessment("BTC", 300, 3000.0, 1200.0);
        let mut src = source("BTC");
        match case {
            0 => src.data_quality = 79,
            1 => src.execution_enabled = true,
            2 => src.read_only = false,
            3 => src.direction = ContractWhaleDirection::Sell,
            4 => src.symbol = "ETH".into(),
            5 => src.id = "another-source".into(),
            _ => src.ts = i64::MAX,
        }
        assert!(
            !matches_source(&value, &src, true),
            "source mismatch {case}"
        );
    }
    for time in [END - 1, END, END + 2] {
        let mut value = assessment("BTC", 300, 3000.0, 1200.0);
        value.assessed_at_ms = time;
        assert!(!matches_source(&value, &source("BTC"), true));
    }
}

#[test]
fn genuine_native_thresholds_roundtrip_and_small_float_noise_is_tolerated() {
    for (symbol, total, net) in [
        ("BTC", 200.0, 80.0),
        ("BTC", 1000.0, 400.0),
        ("BTC", 3000.0, 1200.0),
        ("BTC", 6000.0, 2500.0),
        ("ETH", 6000.0, 2000.0),
        ("ETH", 30000.0, 9000.0),
        ("ETH", 80000.0, 25000.0),
        ("ETH", 160000.0, 55000.0),
    ] {
        let original = assessment(symbol, 300, total, net);
        let encoded = serde_json::to_vec(&original).unwrap();
        let mut value = serde_json::from_slice(&encoded).unwrap();
        assert!(
            matches_source(&value, &source(symbol), true),
            "{symbol} {total}"
        );
        *rating(&mut value).total_volume_base.as_mut().unwrap() += 1e-10;
        assert!(
            matches_source(&value, &source(symbol), true),
            "small floating error"
        );
    }
}

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_grade::{assess_btc_behavior_grade, prepare_behavior_phase_for_delivery},
    behavior_process::{build_behavior_processes, BehaviorProcessTransition},
    discord_notifier::{
        build_contract_whale_discord_payload, evaluate_contract_whale_event_tape_gate,
        ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings,
    },
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::{ContractFlowBucket, ContractWhaleSignal},
    volume_grade,
};
const END: i64 = 1_800_000_000_000;
fn source(id: &str, end: i64) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,"signalType":"aggressive_buy",
        "direction":"buy","severity":"high","score":90,"totalVolumeBtc":1000.0,
        "netVolumeBtc":600.0,"totalNotionalUsd":80_000_000.0,"dominance":0.8,
        "orderPriceUsd":80000.0,"priceMovePct":0.15,"priceResponseType":"trend_follow_up",
        "priceResponseTypeV2":"trend_follow_up","flowDirection":"buy_dominant",
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate",
        "finalResult":"candidate","readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction","score":80,"latestSignalAt":end-1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,"observedBins":6,
          "expectedBins":6,"baselineBins":120,"coverage":1.0,"alignedBinFraction":1.0,
          "netParticipation":0.6,"anomalyPercentile":99.0,"status":"candidate",
          "attribution":"persistent_buy_pressure_unattributed"}
    })).unwrap()
}
fn ready(total: f64, net: f64) -> Option<ContractWhaleSignal> {
    let a = source("phase-a", END - 60000);
    let b = source("phase-b", END);
    let diagnostic = ContractEventImpactAssessment {
        event_id: b.id.clone(),
        episode_id: b.id.clone(),
        symbol: "BTC".into(),
        grade_version: "cwm_impact_v3_5".into(),
        grade: Grade::C,
        state: ImpactGradeState::EvidenceInsufficient,
        status: AssessmentStatus::EvidenceMissing,
        reason_codes: vec![],
        assessed_at_ms: END + 1,
        evidence: ImpactGradeEvidence::default(),
    };
    let behavior = assess_btc_behavior_grade(&diagnostic, &b, &[a.clone()], END + 1);
    assert_eq!(
        behavior.grade,
        Grade::A,
        "behavior qualifies independently of the volume tier"
    );
    let buckets = (0..300)
        .map(|i| ContractFlowBucket {
            ts_bucket: END - 300000 + i * 1000,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            buy_volume_btc: (total + net) / 600.0,
            sell_volume_btc: (total - net) / 600.0,
            trade_count: 2,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let volume = volume_grade::apply_volume_grade(&behavior, &b, &buckets, END + 1);
    let transition = BehaviorProcessTransition {
        process: build_behavior_processes(&[a.clone(), b.clone()], END + 1).remove(0),
        transition_key: "volume-confirmed-phase".into(),
        fresh_independent_windows: 2,
    };
    let mut projected = a;
    projected.merged_from.push(b.id.clone());
    prepare_behavior_phase_for_delivery(&projected, &transition, &b, Some(&volume), END + 1)
}
#[test]
fn volume_b_with_confirmed_behavior_keeps_the_existing_phase_gate_eligible() {
    let signal = ready(1200.0, 450.0).unwrap();
    assert_eq!(signal.impact_level.as_deref(), Some("B"));
    let settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    let gate = evaluate_contract_whale_event_tape_gate(
        &settings,
        &signal,
        &ContractWhaleDiscordCooldownStore::new(),
        END - 120000,
        END + 1,
    );
    assert!(gate.allowed, "{}", gate.reason);
    assert_eq!(gate.reason, "dry_run");
    for case in 0..4 {
        let mut changed = signal.clone();
        match case {
            0 => {
                changed
                    .impact_evidence
                    .as_mut()
                    .unwrap()
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .qualified_independent_windows = 0
            }
            1 => {
                changed
                    .impact_evidence
                    .as_mut()
                    .unwrap()
                    .volume_rating
                    .as_mut()
                    .unwrap()
                    .source_event_id = "another".into()
            }
            2 => changed.total_volume_btc = 499.0,
            _ => {
                changed.discord_sent = true;
                changed.discord_sent_at = Some(END);
            }
        }
        let result = evaluate_contract_whale_event_tape_gate(
            &settings,
            &changed,
            &ContractWhaleDiscordCooldownStore::new(),
            END - 120000,
            END + 1,
        );
        assert!(!result.allowed, "case {case}");
    }
}
#[test]
fn notification_payload_uses_frozen_volume_grade_timeframe_and_rough_candidate_label() {
    let signal = ready(12000.0, 5000.0).unwrap();
    let payload = build_contract_whale_discord_payload(&signal);
    let text = payload.to_string();
    assert!(text.contains("4h"));
    assert!(text.contains("候选"));
    assert!(text.contains("粗估"));
    assert!(text.contains("12000.00"));
    assert!(text.contains("5000.00"));
    assert_eq!(signal.impact_level.as_deref(), Some("S"));
    assert!(!signal.execution_enabled);
}
#[test]
fn volume_c_and_unrated_never_pass_delivery_gate() {
    for (total, net) in [(300.0, 100.0), (200.0, 0.0)] {
        let signal = ready(total, net);
        let allowed = signal.is_some_and(|signal| {
            evaluate_contract_whale_event_tape_gate(
                &ContractWhaleDiscordSettings::dry_run_for_tests(),
                &signal,
                &ContractWhaleDiscordCooldownStore::new(),
                END - 120000,
                END + 1,
            )
            .allowed
        });
        assert!(!allowed);
    }
}

fn assessment(signal: &ContractWhaleSignal) -> ContractEventImpactAssessment {
    let evidence = signal.impact_evidence.clone().unwrap();
    let volume = evidence.volume_rating.as_ref().unwrap();
    ContractEventImpactAssessment {
        event_id: signal.id.clone(),
        episode_id: signal.id.clone(),
        symbol: signal.symbol.clone(),
        grade_version: signal.impact_grade_version.clone().unwrap(),
        grade: volume.grade.unwrap(),
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: signal.impact_reason_codes.clone(),
        assessed_at_ms: volume.assessed_at_ms,
        evidence,
    }
}

#[test]
fn non_tape_delivery_keeps_behavior_confirmation_and_requires_valid_volume_proof() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::evaluate_contract_whale_discord_v3_gate;
    let mut signal = ready(3600.0, 1500.0).unwrap();
    signal.sustained_flow = None;
    let value = assessment(&signal);
    let settings = ContractWhaleDiscordSettings::dry_run_for_tests();
    let cooldown = ContractWhaleDiscordCooldownStore::new();
    assert!(
        evaluate_contract_whale_discord_v3_gate(&settings, &signal, &value, &cooldown, END + 1)
            .allowed
    );
    let mut b = ready(1200.0, 450.0).unwrap();
    b.sustained_flow = None;
    assert!(
        evaluate_contract_whale_discord_v3_gate(&settings, &b, &assessment(&b), &cooldown, END + 1)
            .allowed
    );
    for case in 0..4 {
        let mut changed = value.clone();
        match case {
            0 => {
                changed
                    .evidence
                    .behavior_rating
                    .as_mut()
                    .unwrap()
                    .process_state = "waiting".into()
            }
            1 => changed
                .evidence
                .volume_rating
                .as_mut()
                .unwrap()
                .windows
                .clear(),
            2 => changed.evidence.behavior_rating = None,
            _ => {
                changed
                    .evidence
                    .volume_rating
                    .as_mut()
                    .unwrap()
                    .notification_diagnostic = None
            }
        }
        assert!(
            !evaluate_contract_whale_discord_v3_gate(
                &settings,
                &signal,
                &changed,
                &cooldown,
                END + 1
            )
            .allowed,
            "case {case}"
        );
    }
}

#[test]
fn non_tape_eth_volume_upgrade_cannot_override_ineligible_original_market_assessment() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        discord_notifier::evaluate_contract_whale_discord_v3_gate,
        impact_grade::apply_impact_assessment_to_signal,
    };
    let mut signal = source("eth-non-tape", END);
    signal.symbol = "ETH".into();
    signal.sustained_flow = None;
    signal.total_volume_btc = 50000.0;
    signal.net_volume_btc = 30000.0;
    let buckets = (0..300)
        .map(|i| ContractFlowBucket {
            ts_bucket: END - 300000 + i * 1000,
            exchange: "binance".into(),
            symbol: "ETH".into(),
            buy_volume_btc: 200.0,
            sell_volume_btc: 100.0,
            trade_count: 2,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let diagnostic = ContractEventImpactAssessment {
        event_id: signal.id.clone(),
        episode_id: signal.id.clone(),
        symbol: "ETH".into(),
        grade_version: "cwm_impact_v3_5".into(),
        grade: Grade::C,
        state: ImpactGradeState::Confirmed,
        status: AssessmentStatus::Graded,
        reason_codes: vec![],
        assessed_at_ms: END + 1,
        evidence: ImpactGradeEvidence {
            data_quality: 95,
            ..Default::default()
        },
    };
    let value = volume_grade::apply_volume_grade(&diagnostic, &signal, &buckets, END + 1);
    assert_eq!(value.grade, Grade::A);
    apply_impact_assessment_to_signal(&mut signal, &value);
    assert!(
        !evaluate_contract_whale_discord_v3_gate(
            &ContractWhaleDiscordSettings::dry_run_for_tests(),
            &signal,
            &value,
            &ContractWhaleDiscordCooldownStore::new(),
            END + 1
        )
        .allowed
    );
    let mut eligible = diagnostic;
    eligible.grade = Grade::A;
    let eligible = volume_grade::apply_volume_grade(&eligible, &signal, &buckets, END + 1);
    assert!(
        evaluate_contract_whale_discord_v3_gate(
            &ContractWhaleDiscordSettings::dry_run_for_tests(),
            &signal,
            &eligible,
            &ContractWhaleDiscordCooldownStore::new(),
            END + 1
        )
        .allowed
    );
}

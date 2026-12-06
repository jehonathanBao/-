//! Apply the existing expiry rules to a private read projection, never renew evidence.
use super::types::{DataState,Direction,EvidenceStatus,Metric,OpportunityState,TraderContextSnapshot,CURRENT_PRICE_MAX_AGE_MS,SNAPSHOT_MAX_AGE_MS};

fn reason_once(reasons:&mut Vec<String>,reason:&str)->bool {
    if reasons.iter().any(|value|value==reason){false}else{reasons.push(reason.into());true}
}
fn stale_metric(metric:&mut Metric)->bool {
    let changed=metric.status!=EvidenceStatus::Stale||metric.value.is_some();
    metric.status=EvidenceStatus::Stale;metric.value=None;changed
}

pub(crate) fn apply_snapshot_read_clock(snapshot:&mut TraderContextSnapshot,now_ms:i64)->bool {
    let newly_expired=snapshot.data_state==DataState::Fresh
        &&(snapshot.expires_at_ms.is_none_or(|until|now_ms>=until)
            ||snapshot.as_of_ms.is_none_or(|at|at>now_ms||now_ms.saturating_sub(at)>SNAPSHOT_MAX_AGE_MS));
    // Reapplying to an already degraded private copy must not restore it or
    // replace the global-expiry reason with a different per-case reason.
    let expired=newly_expired||(snapshot.data_state==DataState::Stale
        &&snapshot.missing_reasons.iter().any(|reason|reason=="snapshot_expired"));
    let mut changed=false;
    if expired {
        changed|=snapshot.data_state!=DataState::Stale;snapshot.data_state=DataState::Stale;
        changed|=reason_once(&mut snapshot.missing_reasons,"snapshot_expired");
    }
    for case in &mut snapshot.cases {
        let price_bad=case.structure.as_ref().is_none_or(|structure|structure.current_price.source_at_ms
            .is_none_or(|at|at>now_ms||now_ms.saturating_sub(at)>CURRENT_PRICE_MAX_AGE_MS));
        if expired||case.expires_at_ms<=now_ms||price_bad {
            let reason=if expired{"snapshot_expired"}else{"case_or_current_price_expired"};
            if let Some(explanation)=&mut case.behavior_explanation {
                changed|=super::explanation::retract(explanation);
            }
            changed|=case.direction!=Direction::Unknown;case.direction=Direction::Unknown;
            changed|=case.current_price_validation!="stale";case.current_price_validation="stale".into();
            changed|=reason_once(&mut case.missing_reasons,reason);
            if let Some(structure)=&mut case.structure {
                changed|=stale_metric(&mut structure.current_price);
                changed|=structure.price_validation_status!="stale";structure.price_validation_status="stale".into();
            }
            if let Some(invalidation)=&mut case.invalidation {
                changed|=invalidation.status!="stale";invalidation.status="stale".into();
                changed|=stale_metric(&mut invalidation.boundary);
            }
            if let Some(opportunity)=&mut case.opportunity {
                changed|=opportunity.state!=OpportunityState::InsufficientEvidence;
                opportunity.state=OpportunityState::InsufficientEvidence;
                changed|=reason_once(&mut opportunity.reason_codes,reason);
                for metric in [&mut opportunity.current_opposing_target,&mut opportunity.moved_since_first_seen,
                    &mut opportunity.distance_to_opposing_zone,&mut opportunity.distance_to_invalidation,
                    &mut opportunity.structural_ratio,&mut opportunity.progress_to_frozen_zone,&mut opportunity.cost_adjusted_distance] {
                    changed|=stale_metric(metric);
                }
            }
        }
    }
    changed
}

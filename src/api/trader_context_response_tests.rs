use super::*;
use crate::contract_whale_monitor::trader_context::types::*;

fn fixture()->TraderContextSnapshot {
    let frozen=Metric::observed(50000.0,"USD","synthetic_public",99000,99000,99000);
    let live=Metric::observed(50100.0,"USD","synthetic_public",100000,100000,100000);
    let mut snapshot=TraderContextSnapshot::empty(DataState::Fresh,"no_cases");
    snapshot.as_of_ms=Some(100000);snapshot.evidence_cutoff_ms=Some(100000);
    snapshot.calculated_at_ms=Some(100010);snapshot.published_at_ms=Some(100020);snapshot.expires_at_ms=Some(115000);
    snapshot.cases.push(TraderCaseContext{
        behavior_explanation:None,
        case_id:"synthetic-case".into(),source_event_id:"synthetic-event".into(),execution_process_id:"synthetic-case".into(),
        grade_process_id:Some("synthetic-grade".into()),canonical_grade:Some("B".into()),event_at_ms:98000,first_seen_at_ms:99000,
        first_seen_price:frozen.clone(),source_known_at_ms:99000,behavior_confirmed_at_ms:None,confirmation_price:Metric::unavailable("USD","not_observed"),
        delivery_ack_at_ms:None,delivery_reference_price:Metric::unavailable("USD","not_delivered"),behavior:"synthetic_observation".into(),
        behavior_stage:"observed".into(),direction:Direction::Bullish,current_price_validation:"accepted".into(),expires_at_ms:120000,pressure:None,
        structure:Some(StructureContext{zones:vec![],v2_boundary_proven:false,current_price:live.clone(),price_validation_status:"accepted".into(),vwap:live.clone(),volume_profile_status:"unavailable".into(),missing_reasons:vec![]}),
        opportunity:Some(OpportunityContext{state:OpportunityState::ContextAvailable,first_frozen_target:frozen.clone(),current_opposing_target:live.clone(),moved_since_first_seen:live.clone(),distance_to_opposing_zone:live.clone(),distance_to_invalidation:live.clone(),structural_ratio:live.clone(),progress_to_frozen_zone:live.clone(),cost_adjusted_distance:live.clone(),reason_codes:vec![]}),
        confluence:None,invalidation:Some(InvalidationContext{boundary:live,semantics:"synthetic".into(),status:"available".into(),criteria:vec![]}),
        timeline:vec![],evaluation_summary:None,receipt_outcomes:vec![],message_update:Default::default(),missing_reasons:vec![],
    });snapshot
}
async fn value(response:Response)->Value {
    assert_eq!(response.headers()[header::CONTENT_TYPE],"application/json");
    serde_json::from_slice(&axum::body::to_bytes(response.into_body(),1_000_000).await.unwrap()).unwrap()
}
fn assert_stale_case(case:&Value){
    assert_eq!(case["firstSeenAtMs"],99000);assert_eq!(case["firstSeenPrice"]["value"],50000.0);assert_eq!(case["canonicalGrade"],"B");
    assert_eq!(case["direction"],"unknown");assert_eq!(case["currentPriceValidation"],"stale");
    assert!(case["structure"]["currentPrice"]["value"].is_null());assert!(case["invalidation"]["boundary"]["value"].is_null());
    assert_eq!(case["opportunity"]["state"],"insufficient_evidence");assert!(case["opportunity"]["currentOpposingTarget"]["value"].is_null());
    assert_eq!(case["opportunity"]["firstFrozenTarget"]["value"],50000.0);
}
fn assert_expired(v:&Value,case:&Value){
    assert_eq!(v["dataState"],"stale");assert_eq!(v["expiresAtMs"],115000);assert_eq!(v["asOfMs"],100000);assert_eq!(v["publishedAtMs"],100020);
    assert_stale_case(case);
}
#[tokio::test]
async fn r56_expiry_during_clone_or_diagnostics_cannot_remain_fresh(){
    let cached=fixture();let v=value(render(cached.clone(),None,||115001).unwrap()).await;assert_expired(&v,&v["cases"][0]);
    assert_eq!(cached.data_state,DataState::Fresh);assert_eq!(cached.cases[0].direction,Direction::Bullish);
}
#[tokio::test]
async fn r56_expiry_during_serialization_rechecks_real_clock(){
    let mut times=[100100,115000].into_iter();let v=value(render(fixture(),None,||times.next().unwrap()).unwrap()).await;assert_expired(&v,&v["cases"][0]);
}
#[tokio::test]
async fn r56_detail_response_has_the_same_post_serialization_expiry_rule(){
    let mut times=[100100,115000].into_iter();let v=value(render(fixture(),Some("synthetic-case"),||times.next().unwrap()).unwrap()).await;assert_expired(&v,&v["case"]);
}
#[tokio::test]
async fn r56_valid_response_preserves_original_evidence_and_expiry(){
    let mut times=[100100,100200].into_iter();let v=value(render(fixture(),None,||times.next().unwrap()).unwrap()).await;
    assert_eq!(v["dataState"],"fresh");assert_eq!(v["expiresAtMs"],115000);assert_eq!(v["cases"][0]["firstSeenAtMs"],99000);assert_eq!(v["cases"][0]["direction"],"bullish");
}
#[tokio::test]
async fn r56_no_new_headroom_policy_or_expiry_extension(){
    let mut times=[114998,114999].into_iter();let v=value(render(fixture(),None,||times.next().unwrap()).unwrap()).await;
    assert_eq!(v["dataState"],"fresh");assert_eq!(v["expiresAtMs"],115000);
}
#[tokio::test]
async fn r56_future_evidence_is_still_rejected_with_real_now(){
    let v=value(render(fixture(),None,||99999).unwrap()).await;assert_expired(&v,&v["cases"][0]);
}
#[tokio::test]
async fn r56_case_can_expire_before_the_global_snapshot_during_encoding(){
    let mut snapshot=fixture();snapshot.cases[0].expires_at_ms=100150;
    let mut times=[100100,100150].into_iter();let v=value(render(snapshot,Some("synthetic-case"),||times.next().unwrap()).unwrap()).await;
    assert_eq!(v["dataState"],"fresh");assert_eq!(v["case"]["expiresAtMs"],100150);assert_stale_case(&v["case"]);
}
#[tokio::test]
async fn r56_current_price_age_can_cross_its_original_boundary_during_encoding(){
    let mut times=[109999,110001].into_iter();let v=value(render(fixture(),None,||times.next().unwrap()).unwrap()).await;
    assert_eq!(v["dataState"],"fresh");assert_stale_case(&v["cases"][0]);
}
#[tokio::test]
async fn r56_clock_reversal_during_encoding_cannot_keep_future_evidence_fresh(){
    let mut times=[100100,99999].into_iter();let v=value(render(fixture(),None,||times.next().unwrap()).unwrap()).await;
    assert_expired(&v,&v["cases"][0]);
}
#[tokio::test]
async fn r56_expiry_cleanup_is_idempotent_and_cannot_restore_fresh(){
    let first=value(render(fixture(),None,||115001).unwrap()).await;assert_expired(&first,&first["cases"][0]);
    let snapshot:TraderContextSnapshot=serde_json::from_value(first.clone()).unwrap();
    let second=value(render(snapshot.clone(),None,||115001).unwrap()).await;assert_eq!(first,second);
    let earlier=value(render(snapshot,None,||100100).unwrap()).await;assert_expired(&earlier,&earlier["cases"][0]);
}
#[test]
fn r56_response_read_clock_is_owned_after_the_snapshot_clone(){
    use crate::contract_whale_monitor::trader_context::TraderContextRuntime;
    let runtime=TraderContextRuntime::default();assert!(runtime.publish(fixture(),100020));
    let mut next=fixture();next.as_of_ms=Some(100500);next.evidence_cutoff_ms=Some(100500);
    next.calculated_at_ms=Some(100510);next.published_at_ms=Some(100520);next.expires_at_ms=Some(115500);
    let response=runtime.snapshot_with_clock(true,||{assert!(runtime.publish(next,100520));115001});
    assert_eq!(response.as_of_ms,Some(100000),"clock callback must run after cloning the coherent original frame");
    assert_eq!(response.data_state,DataState::Stale);
    let current=runtime.snapshot(true,100520);assert_eq!(current.as_of_ms,Some(100500));assert_eq!(current.data_state,DataState::Fresh);
}

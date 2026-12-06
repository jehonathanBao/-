//! Cheap producer-loop liveness. This is not market-data or delivery health.

#[derive(Debug,Clone,Copy)]
pub struct LoopSample {
    pub enabled:bool,
    pub task_running:bool,
    pub now_ms:i64,
    pub interval_ms:u64,
    pub last_started_ms:Option<i64>,
    pub last_completed_ms:Option<i64>,
    pub last_duration_ms:Option<i64>,
    pub overlap_skipped:u64,
}

#[derive(Debug,Clone,serde::Serialize)]
#[serde(rename_all="camelCase")]
pub struct ProducerLiveness {
    pub loop_state:&'static str,
    pub task_running:bool,
    pub enabled:bool,
    pub as_of_ms:Option<i64>,
    pub last_started_at_ms:Option<i64>,
    pub last_completed_at_ms:Option<i64>,
    pub last_duration_ms:Option<i64>,
    pub configured_interval_ms:Option<u64>,
    pub overlap_skipped:u64,
    pub observation_scope:&'static str,
    pub completion_task_identity:&'static str,
    pub clock_state:&'static str,
    pub source_coverage:&'static str,
    pub candidate_count:Option<u64>,
    pub grade_state:&'static str,
    pub delivery_state:&'static str,
    pub read_only:bool,
    pub analysis_only:bool,
    pub execution_enabled:bool,
}

pub fn evaluate(s:LoopSample)->ProducerLiveness {
    let sane_clock=s.now_ms>0 && (1_000..=60_000).contains(&s.interval_ms)
        && s.last_started_ms.is_none_or(|t|t>0 && t<=s.now_ms)
        && s.last_completed_ms.is_none_or(|t|t>0 && t<=s.now_ms)
        && (s.last_completed_ms.is_none() || s.last_started_ms.is_some())
        && s.last_duration_ms.is_none_or(|d|d>=0)
        && (s.last_duration_ms.is_none() || s.last_completed_ms.is_some());
    let loop_state=if !s.enabled {"disabled"}
        else if !s.task_running {"stopped"}
        else if !sane_clock {"clock_unknown"}
        else if let Some(completed)=s.last_completed_ms {
            // The task interval is fixed when spawned; current settings can
            // change later. Three maximum intervals avoid a false stale claim.
            if s.now_ms.saturating_sub(completed)<=180_000 {"recent_completion_observed"} else {"stale"}
        } else {"awaiting_first_completion"};
    ProducerLiveness {
        loop_state,task_running:s.task_running,enabled:s.enabled,
        as_of_ms:(s.now_ms>0).then_some(s.now_ms),
        last_started_at_ms:if sane_clock {s.last_started_ms} else {None},
        last_completed_at_ms:if sane_clock {s.last_completed_ms} else {None},
        // Completion and duration are separate atomics, so they cannot be
        // reliably paired in a concurrent snapshot.
        last_duration_ms:None,
        configured_interval_ms:(1_000..=60_000).contains(&s.interval_ms).then_some(s.interval_ms),
        overlap_skipped:s.overlap_skipped,observation_scope:"producer_loop_return_only_process_wide",
        completion_task_identity:"unknown",clock_state:"unverified_wall_clock",
        source_coverage:"unknown",candidate_count:None,grade_state:"unknown",delivery_state:"unknown",
        read_only:true,analysis_only:true,execution_enabled:false,
    }
}

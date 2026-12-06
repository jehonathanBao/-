//! Ownership of the research tail of the existing five-second observation loop.
use std::future::Future;
use std::sync::Arc;
use tokio::task::JoinHandle;

#[derive(Default)]
pub(super) struct Dispatcher {
    generation: u64,
    research: Option<JoinHandle<()>>,
    // Cloned into accepted blocking writes; cancellation cannot end ownership.
    tail: Arc<()>,
    #[cfg(test)]
    accepted: usize,
    #[cfg(test)]
    last_attempt_generation: u64,
    #[cfg(test)]
    attempts: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[test]
    fn timer_attempt_witness_is_generation_bound_and_does_not_admit_research() {
        let mut dispatch = Dispatcher::default();
        let old = dispatch.start();
        assert!(dispatch.record_attempt_for_tests(old));
        let first = dispatch.attempt_for_tests();
        assert_eq!(first, (old, old, 1));
        dispatch.stop();
        let current = dispatch.start();
        assert!(!dispatch.record_attempt_for_tests(old));
        assert_eq!(dispatch.attempt_for_tests(), (current, old, 1));
        assert!(dispatch.record_attempt_for_tests(current));
        assert_eq!(dispatch.attempt_for_tests(), (current, current, 2));
        assert_eq!(dispatch.accepted_for_tests(), 0);
        assert_eq!(dispatch.tail_owners_for_tests(), 1);
    }

    #[tokio::test]
    async fn busy_cycles_do_not_construct_or_queue_research() {
        let mut dispatch = Dispatcher::default();
        let generation = dispatch.start();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel();
        assert!(dispatch.schedule(generation, |_| async move {
            entered_tx.send(()).unwrap();
            release_rx.await.unwrap();
        }));
        entered_rx.await.unwrap();
        let constructed = Arc::new(AtomicUsize::new(0));
        for _ in 0..10 {
            let count = constructed.clone();
            assert!(!dispatch.schedule(generation, move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                async {}
            }));
        }
        release_tx.send(()).unwrap();
        dispatch.research.take().unwrap().await.unwrap();
        tokio::task::yield_now().await;
        assert_eq!(constructed.load(Ordering::SeqCst), 0);
        assert!(dispatch.schedule(generation, |_| async {}));
        dispatch.research.take().unwrap().await.unwrap();
    }

    #[tokio::test]
    async fn stop_cancels_owned_tail_and_rejects_old_timer_generation() {
        let mut dispatch = Dispatcher::default();
        let old = dispatch.start();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let continued = Arc::new(AtomicUsize::new(0));
        let count = continued.clone();
        assert!(dispatch.schedule(old, |_| async move {
            entered_tx.send(()).unwrap();
            std::future::pending::<()>().await;
            count.fetch_add(1, Ordering::SeqCst);
        }));
        entered_rx.await.unwrap();
        assert!(dispatch.stop().unwrap().await.unwrap_err().is_cancelled());
        assert!(!dispatch.schedule(old, |_| async { panic!("stale timer ran") }));
        let new = dispatch.start();
        assert_ne!(old, new);
        assert!(dispatch.schedule(new, |_| async {}));
        dispatch.research.take().unwrap().await.unwrap();
        assert_eq!(continued.load(Ordering::SeqCst), 0);
    }
}

impl Dispatcher {
    #[cfg(test)]
    pub(super) fn record_attempt_for_tests(&mut self, generation: u64) -> bool {
        if !self.is_current(generation) { return false; }
        self.last_attempt_generation = generation;
        self.attempts += 1;
        true
    }

    #[cfg(test)]
    pub(super) fn attempt_for_tests(&self) -> (u64, u64, usize) {
        (self.generation, self.last_attempt_generation, self.attempts)
    }

    #[cfg(test)]
    pub(super) fn tail_owners_for_tests(&self) -> usize {
        Arc::strong_count(&self.tail)
    }

    #[cfg(test)]
    pub(super) fn accepted_for_tests(&self) -> usize {
        self.accepted
    }
    pub(super) fn start(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        if let Some(task) = self.research.take() {
            task.abort();
        }
        self.generation
    }

    pub(super) fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    pub(super) fn schedule<F, T>(&mut self, generation: u64, task: F) -> bool
    where
        F: FnOnce(Arc<()>) -> T,
        T: Future<Output = ()> + Send + 'static,
    {
        if !self.is_current(generation)
            || Arc::strong_count(&self.tail) > 1
            || self
                .research
                .as_ref()
                .is_some_and(|task| !task.is_finished())
        {
            return false;
        }
        self.research = Some(tokio::spawn(task(self.tail.clone())));
        #[cfg(test)]
        {
            self.accepted += 1;
        }
        true
    }

    pub(super) fn stop(&mut self) -> Option<JoinHandle<()>> {
        self.generation = self.generation.wrapping_add(1);
        let task = self.research.take()?;
        task.abort();
        Some(task)
    }
}

//! A bounded, single writer. SQLite never blocks the market or HTTP executors.
use crate::storage::{StorageError, StorageLimits, Store};
use std::path::PathBuf;
use tokio::sync::{mpsc, oneshot};

type Job = Box<dyn FnOnce(&mut Store) + Send>;
#[derive(Clone)]
pub struct Db {
    tx: mpsc::Sender<Job>,
}
impl Db {
    pub async fn open(root: PathBuf, limits: StorageLimits) -> Result<Self, String> {
        let (tx, mut rx) = mpsc::channel::<Job>(64);
        let (ready, wait) = oneshot::channel();
        std::thread::Builder::new()
            .name("bacm-storage".into())
            .spawn(move || {
                let mut store = match Store::open(&root, limits) {
                    Ok(store) => {
                        let _ = ready.send(Ok(()));
                        store
                    }
                    Err(e) => {
                        let _ = ready.send(Err(e.to_string()));
                        return;
                    }
                };
                while let Some(job) = rx.blocking_recv() {
                    job(&mut store)
                }
            })
            .map_err(|_| "storage_thread_failed".to_string())?;
        wait.await
            .map_err(|_| "storage_start_failed".to_string())??;
        Ok(Self { tx })
    }
    pub async fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Store) -> Result<T, StorageError> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .try_send(Box::new(move |store| {
                let _ = tx.send(f(store).map_err(|e| e.to_string()));
            }))
            .map_err(|_| "storage_queue_busy".to_string())?;
        // Do not time out mutations: their durable outcome must be known to the caller.
        rx.await.map_err(|_| "storage_worker_stopped".to_string())?
    }
}

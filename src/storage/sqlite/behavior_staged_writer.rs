//! One blocking behavior job, separate independently committed writer stages.
use super::{SqliteStore,WriterRole,WriterStage};
use rusqlite::Connection;
use std::sync::{Arc,Mutex};

pub(crate) struct BehaviorWriteBatch {
    store:SqliteStore,
    _one_blocking_job:std::marker::PhantomData<std::rc::Rc<()>>,
}

impl SqliteStore {
    pub(crate) fn behavior_write_batch(&self)->BehaviorWriteBatch {
        let mut store=self.clone();
        store.maintenance_write_connection=Some(Arc::new(Mutex::new(None)));
        BehaviorWriteBatch{store,_one_blocking_job:std::marker::PhantomData}
    }
}

impl BehaviorWriteBatch {
    /// The caller owns one batch within one blocking job. Never install hooks,
    /// attach databases, change connection settings or retain connection handles.
    /// Successful autocommit stages retain the normal-profile connection; errors,
    /// panics and unfinished transactions close/rollback before writer unlock,
    /// using the ordinary writer's existing destruction order. Normal final close
    /// happens when this private owner drops, outside every writer acquisition.
    pub(crate) fn stage<T>(&self,stage:WriterStage,
        op:impl FnOnce(&Connection)->anyhow::Result<T>
    )->anyhow::Result<T> {
        self.profiled_stage(stage,|connection,_|op(connection))
    }
    pub(crate) fn profiled_stage<T>(&self,stage:WriterStage,
        op:impl FnOnce(&Connection,&super::BehaviorWriteProfile)->anyhow::Result<T>
    )->anyhow::Result<T>{
        self.store.with_profiled_write_connection(WriterRole::BehaviorEvaluation,|connection,diagnostic|{
            self.store.validate_research_path(connection)?;
            diagnostic.run_profiled_stage(stage,|profile|{
                let value=op(connection,profile)?;
                anyhow::ensure!(connection.is_autocommit(),"behavior_stage_transaction_unfinished");
                Ok(value)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::sqlite::WriterDropOrder;
    use std::sync::atomic::Ordering;

    fn fixture()->(std::path::PathBuf,SqliteStore){
        let path=std::env::temp_dir().join(format!("r55-stage-owner-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        store.with_write_connection(|c|{c.execute_batch("CREATE TABLE stage_prefix(id INTEGER PRIMARY KEY)")?;Ok(())}).unwrap();
        (path,store)
    }
    fn prefix(store:&SqliteStore)->i64{store.with_connection(|c|Ok(c.query_row("SELECT SUM(id)FROM stage_prefix",[],|r|r.get(0))?)).unwrap()}

    #[test]
    fn r55_clean_stages_reuse_one_private_normal_profile_connection(){
        let(path,store)=fixture();let before=store.connection_opens.load(Ordering::SeqCst);
        let owner=store.behavior_write_batch();
        owner.stage(WriterStage::CandidateAudit,|c|{c.execute("INSERT INTO stage_prefix VALUES(1)",[])?;Ok(())}).unwrap();
        owner.stage(WriterStage::HunterCases,|c|{assert!(c.is_autocommit());c.execute("INSERT INTO stage_prefix VALUES(2)",[])?;Ok(())}).unwrap();
        assert_eq!(store.connection_opens.load(Ordering::SeqCst)-before,1);
        assert_eq!(store.writer_diagnostics().last.unwrap().drop_order,WriterDropOrder::RetainedBeyondUnlock);
        assert_eq!(prefix(&store),3);drop(owner);drop(store);std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn r55_error_rolls_back_before_unlock_and_keeps_committed_stage(){
        let(path,store)=fixture();let owner=store.behavior_write_batch();
        owner.stage(WriterStage::CandidateAudit,|c|{c.execute("INSERT INTO stage_prefix VALUES(1)",[])?;Ok(())}).unwrap();
        let result=owner.stage::<()>(WriterStage::HunterCases,|c|{c.execute_batch("BEGIN;INSERT INTO stage_prefix VALUES(2)")?;anyhow::bail!("synthetic_stage_error")});
        assert!(result.is_err());assert_eq!(store.writer_diagnostics().last.unwrap().drop_order,WriterDropOrder::CloseThenUnlock);
        assert_eq!(prefix(&store),1);drop(owner);drop(store);std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn r55_unfinished_transaction_rejects_stage_and_stops_pipeline(){
        let(path,store)=fixture();let owner=store.behavior_write_batch();
        owner.stage(WriterStage::CandidateAudit,|c|{c.execute("INSERT INTO stage_prefix VALUES(1)",[])?;Ok(())}).unwrap();
        let mut continued=false;
        let result=(||->anyhow::Result<()>{
            owner.stage(WriterStage::HunterCases,|c|{c.execute_batch("BEGIN;INSERT INTO stage_prefix VALUES(2)")?;Ok(())})?;
            continued=true;Ok(())
        })();
        assert_eq!(store.writer_diagnostics().last.unwrap().drop_order,WriterDropOrder::CloseThenUnlock);
        let preserved=prefix(&store);
        drop(owner);drop(store);std::fs::remove_file(path).unwrap();
        assert!(result.is_err(),"a rolled-back stage cannot be reported as committed");
        assert!(!continued,"a failed stage must stop the independent commit prefix");
        assert_eq!(preserved,1);
    }

    #[test]
    fn r55_panic_rolls_back_before_unlock_and_keeps_committed_stage(){
        let(path,store)=fixture();let owner=store.behavior_write_batch();
        owner.stage(WriterStage::CandidateAudit,|c|{c.execute("INSERT INTO stage_prefix VALUES(1)",[])?;Ok(())}).unwrap();
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
            let _:anyhow::Result<()>=owner.stage(WriterStage::HunterCases,|c|{c.execute_batch("BEGIN;INSERT INTO stage_prefix VALUES(2)")?;panic!("synthetic_stage_panic")});
        }));
        assert!(result.is_err());assert!(store.write_lock.is_poisoned());
        assert_eq!(store.writer_diagnostics().last.unwrap().drop_order,WriterDropOrder::CloseThenUnlock);
        assert_eq!(prefix(&store),1);drop(owner);drop(store);std::fs::remove_file(path).unwrap();
    }
}

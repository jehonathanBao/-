"""Bounded additive index operation for the dedicated funding SQLite store."""
import time

INDEX='idx_funding_symbol_observed_at'

def apply_funding_index(connection, *, scan_budget=1.0, ddl_budget=1.0, before_lock=None, clock=time.monotonic):
    if scan_budget<=0 or ddl_budget<=0:
        raise ValueError('invalid_budget')
    result={'created':False,'alreadyPresent':False,'committed':False}
    try:
        if connection.execute('PRAGMA journal_mode').fetchone()[0].lower()!='wal':
            raise RuntimeError('funding_journal_not_wal')
        existing=connection.execute("SELECT 1 FROM sqlite_master WHERE type='index' AND name=?",(INDEX,)).fetchone()
        if existing:
            index_rows=connection.execute('PRAGMA index_list(funding_minute)').fetchall()
            matching=[row for row in index_rows if row[1]==INDEX]
            columns=[row[2] for row in connection.execute('PRAGMA index_info(idx_funding_symbol_observed_at)')]
            if len(matching)!=1 or matching[0][2]!=0 or matching[0][4]!=0 or columns!=['symbol','observed_at']:
                raise RuntimeError('existing_index_definition_mismatch')
            result['alreadyPresent']=True
            return result
        # This scan holds no writer lock. data_version changes on another
        # connection's commit, so recheck under the subsequent writer lock.
        version_before=connection.execute('PRAGMA data_version').fetchone()[0]
        scan_started=clock()
        connection.set_progress_handler(lambda:int(clock()-scan_started>scan_budget),1000)
        prior=connection.execute("SELECT count(*),min(observed_at) FROM funding_minute WHERE symbol='BTCUSDT'").fetchone()
        if prior[0]<=0 or prior[1] is None:
            raise RuntimeError('funding_baseline_empty')
        version_after=connection.execute('PRAGMA data_version').fetchone()[0]
        connection.set_progress_handler(None,0)
        if version_after!=version_before:
            raise RuntimeError('funding_changed_during_baseline')
        result['baselineReadMs']=round((clock()-scan_started)*1000)
        if before_lock is not None:
            before_lock()
        connection.execute('BEGIN IMMEDIATE')
        if connection.execute('PRAGMA data_version').fetchone()[0]!=version_after:
            raise RuntimeError('funding_changed_before_lock')
        started=clock()
        connection.set_progress_handler(lambda:int(clock()-started>ddl_budget),1000)
        connection.execute('CREATE INDEX idx_funding_symbol_observed_at ON funding_minute(symbol,observed_at)')
        after=connection.execute("SELECT count(*),min(observed_at) FROM funding_minute WHERE symbol='BTCUSDT'").fetchone()
        if after!=prior:
            raise RuntimeError('funding_data_changed_inside_transaction')
        plan=[row[3] for row in connection.execute("EXPLAIN QUERY PLAN SELECT min(observed_at) FROM funding_minute WHERE symbol='BTCUSDT'")]
        if not any(INDEX in row for row in plan):
            raise RuntimeError('index_not_selected')
        connection.set_progress_handler(None,0)
        connection.execute('COMMIT')
        result.update({'created':True,'committed':True,'rows':prior[0],
            'transactionMs':round((clock()-started)*1000),'plan':plan,'dataUnchangedInTransaction':True})
        return result
    except Exception:
        connection.set_progress_handler(None,0)
        if connection.in_transaction:
            connection.execute('ROLLBACK')
        raise

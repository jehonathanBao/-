//! Performance-only WAL sampling; never used by the physical capacity proof.
//!
//! SQLite may retain an old generation's allocation after RESTART. Matching
//! salts cover every valid current-generation frame; matching stale/rolled-back
//! tails can only overestimate that prefix. Concurrent append may outpace this
//! sample, including within retained allocation. This is a periodic observation,
//! not a hard live-log limit or an atomic snapshot of the writer's end mark.

use std::{fs::OpenOptions, os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt}, path::Path};

pub(super) struct Extent {
    pub physical_bytes: u64,
    pub generation_bytes: u64,
}

fn upper_frames(mut high: u64, mut matches: impl FnMut(u64) -> Option<bool>) -> Option<u64> {
    high = high.checked_add(1)?;
    let mut low = 0;
    for _ in 0..64 {
        if high - low <= 1 { return Some(high - 1); }
        let mid = low + (high - low) / 2;
        if matches(mid)? { low = mid; } else { high = mid; }
    }
    None
}

pub(super) fn observe(path: &Path) -> Option<Extent> {
    observe_after_metadata(path, || {})
}

fn observe_after_metadata(path: &Path, after_metadata: impl FnOnce()) -> Option<Extent> {
    let named = std::fs::symlink_metadata(path).ok()?;
    if !named.is_file() { return None; }
    after_metadata();
    // Linux x86-64 ABI constants. This optional sampler is enabled only on that
    // target; other targets retain the original exact capacity fallback.
    const O_NOFOLLOW: i32 = 0x20000;
    const O_NONBLOCK: i32 = 0x800;
    let file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path).ok()?;
    let before = file.metadata().ok()?;
    if !before.is_file() || (named.dev(), named.ino()) != (before.dev(), before.ino()) {
        return None;
    }
    let mut header = [0; 32];
    file.read_exact_at(&mut header, 0).ok()?;
    let page = super::super::super::trader_context_capacity_native::validate_wal_header(&header).ok()?;
    let frame_bytes = u64::from(page).checked_add(24)?;
    let payload = before.len().checked_sub(32)?;
    // A partial frame/header is uncertain, not an excuse to round down.
    if payload % frame_bytes != 0 { return None; }
    let frames = upper_frames(payload / frame_bytes, |number| {
        let offset = number.checked_sub(1)?.checked_mul(frame_bytes)?.checked_add(32)?;
        let mut frame = [0; 24];
        file.read_exact_at(&mut frame, offset).ok()?;
        if frame[8..16] != header[16..24] { return Some(false); }
        if u32::from_be_bytes(frame[0..4].try_into().ok()?) == 0 { return None; }
        Some(true)
    })?;
    let mut again = [0; 32];
    file.read_exact_at(&mut again, 0).ok()?;
    let after = file.metadata().ok()?;
    let current = std::fs::symlink_metadata(path).ok()?;
    if header != again || before.len() != after.len() || !current.is_file()
        || (before.dev(), before.ino()) != (current.dev(), current.ino()) {
        return None;
    }
    Some(Extent {
        physical_bytes: after.len(),
        generation_bytes: frames.checked_mul(frame_bytes)?.checked_add(32)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r49_arbitrary_matching_stale_tails_never_undercount_the_valid_prefix() {
        for prefix in 0..=8 {
            for tail in 0..256u16 {
                let mut probes = 0;
                let bound = upper_frames(8, |n| {
                    probes += 1;
                    Some(n <= prefix || tail & (1 << (n - 1)) != 0)
                }).unwrap();
                assert!(bound >= prefix && bound <= 8);
                assert!(probes <= 4);
            }
        }
        assert_eq!(upper_frames(0, |_| panic!("empty sample must not probe")), Some(0));
        assert_eq!(upper_frames(u64::MAX, |_| Some(true)), None);
        assert_eq!(upper_frames(20, |_| None), None);
    }

    #[test]
    fn r49_extent_rejects_partial_invalid_and_nonregular_inputs() {
        let path=std::env::temp_dir().join(format!("r49-extent-{}.sqlite",uuid::Uuid::new_v4()));
        let c=rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE t(n);INSERT INTO t VALUES(1)").unwrap();
        let wal=path.with_file_name(format!("{}-wal",path.file_name().unwrap().to_str().unwrap()));
        let original=std::fs::read(&wal).unwrap();
        let sample=path.with_extension("sample");
        std::fs::write(&sample,&original).unwrap();
        let observed=observe(&sample).unwrap();
        assert!(observed.generation_bytes<=observed.physical_bytes);
        for cut in [0,12,31,original.len()-1] {
            std::fs::write(&sample,&original[..cut]).unwrap();
            assert!(observe(&sample).is_none());
        }
        let mut corrupted=original.clone();corrupted[24]^=1;
        std::fs::write(&sample,corrupted).unwrap();
        assert!(observe(&sample).is_none());
        let link=path.with_extension("link");
        std::os::unix::fs::symlink(&sample,&link).unwrap();
        assert!(observe(&link).is_none());
        assert!(observe(sample.parent().unwrap()).is_none());
        drop(c);
        for p in [&path,&wal,&sample,&link] {let _=std::fs::remove_file(p);}
    }

    #[test]
    fn r49_replacement_before_open_cannot_follow_symlinks_or_block_on_fifo() {
        for fifo in [false,true] {
            let path=std::env::temp_dir().join(format!("r49-open-race-{}",uuid::Uuid::new_v4()));
            std::fs::write(&path,[0;32]).unwrap();
            let start=std::time::Instant::now();
            assert!(observe_after_metadata(&path, || {
                std::fs::remove_file(&path).unwrap();
                if fifo {
                    assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
                } else {
                    std::os::unix::fs::symlink("/dev/zero",&path).unwrap();
                }
            }).is_none());
            assert!(start.elapsed()<std::time::Duration::from_secs(2));
            std::fs::remove_file(&path).unwrap();
        }
    }
}

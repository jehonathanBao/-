use super::{Result, StorageError};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub(super) fn validate_path(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(StorageError::UnsafePath);
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if unsafe_link(&metadata) {
                    return Err(StorageError::UnsafePath);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(StorageError::Io),
        }
    }
    Ok(())
}

fn unsafe_link(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.is_file() && metadata.nlink() > 1 {
            return true;
        }
    }
    false
}

pub(super) fn scan_allocated(root: &Path) -> Result<u64> {
    validate_path(root)?;
    let mut todo = vec![(root.to_owned(), 0usize)];
    let mut bytes = 0u64;
    let mut entries = 0usize;
    while let Some((path, depth)) = todo.pop() {
        let metadata = fs::symlink_metadata(&path)?;
        if unsafe_link(&metadata) || depth > 16 || entries > 100_000 {
            return Err(StorageError::UnsafePath);
        }
        bytes = bytes.saturating_add(allocated(&path, &metadata)?);
        if metadata.is_dir() {
            for entry in fs::read_dir(&path)? {
                entries += 1;
                if entries > 100_000 {
                    return Err(StorageError::UnsafePath);
                }
                todo.push((entry?.path(), depth + 1));
            }
        } else if !metadata.is_file() {
            return Err(StorageError::UnsafePath);
        }
    }
    Ok(bytes)
}

#[cfg(unix)]
fn allocated(_path: &Path, metadata: &fs::Metadata) -> Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(metadata.blocks() * 512)
}
#[cfg(windows)]
fn allocated(path: &Path, metadata: &fs::Metadata) -> Result<u64> {
    if metadata.is_dir() {
        return Ok(0);
    }
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCompressedFileSizeW(name: *const u16, high: *mut u32) -> u32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut high = 0u32;
    // GetCompressedFileSize reports allocated bytes, including sparse/compressed
    // files, instead of their misleading logical length.
    unsafe {
        SetLastError(0);
        let low = GetCompressedFileSizeW(wide.as_ptr(), &mut high);
        if low == u32::MAX && GetLastError() != 0 {
            return Err(StorageError::Io);
        }
        Ok((u64::from(high) << 32) | u64::from(low))
    }
}
#[cfg(not(any(unix, windows)))]
fn allocated(_path: &Path, metadata: &fs::Metadata) -> Result<u64> {
    Ok(metadata.len().div_ceil(4096) * 4096)
}

pub(super) fn partitions(root: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        if unsafe_link(&metadata) {
            return Err(StorageError::UnsafePath);
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if let Some(day) = name
            .strip_prefix("bars-")
            .and_then(|n| n.strip_suffix(".sqlite"))
        {
            if day.len() != 8 || !day.bytes().all(|b| b.is_ascii_digit()) || !metadata.is_file() {
                continue;
            }
            if let Ok(day) = day.parse::<i64>() {
                result.push((day, entry.path()));
            }
        }
    }
    result.sort_by_key(|(day, _)| *day);
    Ok(result)
}

pub(super) fn remove_partition(path: &Path) -> Result<()> {
    validate_path(path)?;
    // Called only for a checked module-owned day partition, with all handles closed.
    for suffix in ["-wal", "-shm", "-journal", ""] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let file = PathBuf::from(name);
        validate_path(&file)?;
        if file.exists() {
            if !file.is_file() {
                return Err(StorageError::UnsafePath);
            }
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

pub(super) fn memory_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        // cgroup memory.current includes SQLite cache and kernel-accounted memory.
        if let Ok(value) = fs::read_to_string("/sys/fs/cgroup/memory.current") {
            if let Ok(value) = value.trim().parse() {
                return Some(value);
            }
        }
        let status = fs::read_to_string("/proc/self/status").ok()?;
        status.lines().find_map(|line| {
            line.strip_prefix("VmRSS:")
                .and_then(|value| value.split_whitespace().next())
                .and_then(|n| n.parse::<u64>().ok())
                .map(|kb| kb * 1024)
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

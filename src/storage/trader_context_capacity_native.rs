//! Borrowed SQLite VFS observations only. Capacity authority stays operation-local in the repository.
use rusqlite::{ffi, Connection};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct NativeWalObservation {
    pub header: [u8; 32],
    pub file_size: u64,
    pub main_has_moved: Option<bool>,
}

pub(super) fn validate_wal_header(header: &[u8]) -> Result<u32, &'static str> {
    if header.len() != 32 {
        return Err("native_wal_header_incomplete");
    }
    let word = |i: usize| u32::from_be_bytes(header[i..i + 4].try_into().unwrap());
    let magic = word(0);
    if !matches!(magic, 0x377f0682 | 0x377f0683) || word(4) != 3007000 {
        return Err("native_not_wal");
    }
    let page = word(8);
    if !(512..=65536).contains(&page) || !page.is_power_of_two() {
        return Err("native_wal_page_size_invalid");
    }
    let mut first = 0u32;
    let mut second = 0u32;
    let checksum_word = |i: usize| {
        let value = header[i..i + 4].try_into().unwrap();
        if magic & 1 != 0 {
            u32::from_be_bytes(value)
        } else {
            u32::from_le_bytes(value)
        }
    };
    for i in (0..24).step_by(8) {
        first = first.wrapping_add(checksum_word(i)).wrapping_add(second);
        second = second
            .wrapping_add(checksum_word(i + 4))
            .wrapping_add(first);
    }
    if (first, second) != (word(24), word(28)) {
        return Err("native_wal_checksum_invalid");
    }
    Ok(page)
}

pub(super) fn observe_owned_wal(connection: &Connection) -> Result<NativeWalObservation, &'static str> {
    if connection.is_autocommit() {
        return Err("native_transaction_required");
    }
    // SAFETY: Connection is borrowed for this synchronous call and is not Sync.
    // No SQL, application callback, await, close or connection mutation occurs after obtaining
    // these pointers. Only the documented public sqlite3_file ABI is read. Neither
    // pointer nor methods escape; SQLite alone owns/closes both native files.
    unsafe {
        let main_has_moved = owned_main_has_moved(connection)?;
        let mut journal = std::ptr::null_mut::<ffi::sqlite3_file>();
        let rc = ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_JOURNAL_POINTER,
            (&mut journal as *mut *mut ffi::sqlite3_file).cast(),
        );
        if rc != ffi::SQLITE_OK || journal.is_null() || (*journal).pMethods.is_null() {
            return Err("native_file_unavailable");
        }
        let methods = &*(*journal).pMethods;
        let read = methods.xRead.ok_or("native_read_unavailable")?;
        let size = methods.xFileSize.ok_or("native_size_unavailable")?;
        let mut first_size = 0i64;
        let mut last_size = 0i64;
        if size(journal, &mut first_size) != ffi::SQLITE_OK || first_size < 32 {
            return Err("native_wal_size_unavailable");
        }
        let mut header = [0u8; 32];
        let mut again = [0u8; 32];
        if read(journal, header.as_mut_ptr().cast(), 32, 0) != ffi::SQLITE_OK {
            return Err("native_wal_read_failed");
        }
        if size(journal, &mut last_size) != ffi::SQLITE_OK || last_size < first_size {
            return Err("native_wal_truncated");
        }
        if read(journal, again.as_mut_ptr().cast(), 32, 0) != ffi::SQLITE_OK {
            return Err("native_wal_read_failed");
        }
        if header != again {
            return Err("native_wal_generation_changed");
        }
        validate_wal_header(&header)?;
        // Only raw copied observation; no validated capacity allowance is issued.
        Ok(NativeWalObservation {
            header,
            file_size: last_size as u64,
            main_has_moved,
        })
    }
}


pub(super) fn transaction_state(connection: &Connection) -> i32 {
    // SAFETY: query a borrowed live connection synchronously; no pointer escapes.
    unsafe { ffi::sqlite3_txn_state(connection.handle(), c"main".as_ptr()) }
}

/// Identity only: safe in autocommit too, before a cached connection is used.
pub(super) fn owned_main_has_moved(connection:&Connection)->Result<Option<bool>, &'static str> {
    // SAFETY: same synchronous borrowed-Connection/file-control ABI as observe_owned_wal;
    // no pointer escapes and no callback/await/connection mutation can interleave.
    unsafe {
        let mut vfs = std::ptr::null_mut::<ffi::sqlite3_vfs>();
        let rc = ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_VFS_POINTER,
            (&mut vfs as *mut *mut ffi::sqlite3_vfs).cast(),
        );
        if rc != ffi::SQLITE_OK || vfs.is_null() || (*vfs).zName.is_null() {
            return Err("native_vfs_unavailable");
        }
        let name = std::ffi::CStr::from_ptr((*vfs).zName).to_bytes();
        if name != b"unix" && name != b"win32" {
            return Err("native_vfs_unsupported");
        }
        let mut main = std::ptr::null_mut::<ffi::sqlite3_file>();
        let rc = ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_FILE_POINTER,
            (&mut main as *mut *mut ffi::sqlite3_file).cast(),
        );
        if rc != ffi::SQLITE_OK || main.is_null() || (*main).pMethods.is_null() {
            return Err("native_file_unavailable");
        }
        let main_methods = &*(*main).pMethods;
        let mut moved = 0i32;
        let main_has_moved = match main_methods.xFileControl {
            Some(control) => match control(
                main,
                ffi::SQLITE_FCNTL_HAS_MOVED,
                (&mut moved as *mut i32).cast(),
            ) {
                ffi::SQLITE_OK => Some(moved != 0),
                ffi::SQLITE_NOTFOUND => None,
                _ => return Err("native_main_control_failed"),
            },
            None => None,
        };
        if main_has_moved == Some(true) {
            return Err("native_main_moved");
        }
        Ok(main_has_moved)
    }
}

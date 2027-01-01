use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// Logical size of a file, or of everything inside a folder. Symlinks are not followed.
pub fn total_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|e| total_size(&e.path())).sum()
}

/// Permanently removes a file, symlink or folder. An already missing item counts as removed.
pub fn remove(path: &Path) -> io::Result<()> {
    let result = fs::symlink_metadata(path).and_then(|meta| {
        if meta.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    });
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// When the item was added to its current folder, which for the Trash is when it was trashed.
#[cfg(target_os = "macos")]
pub fn date_added(path: &Path) -> Option<SystemTime> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::time::{Duration, UNIX_EPOCH};

    #[repr(C, packed(4))]
    struct Reply {
        length: u32,
        added: libc::timespec,
    }

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut attrs: libc::attrlist = unsafe { std::mem::zeroed() };
    attrs.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    attrs.commonattr = libc::ATTR_CMN_ADDEDTIME;
    let mut reply: Reply = unsafe { std::mem::zeroed() };

    // SAFETY: both pointers are valid for the sizes passed and c_path is NUL terminated.
    let status = unsafe {
        libc::getattrlist(
            c_path.as_ptr(),
            (&mut attrs as *mut libc::attrlist).cast(),
            (&mut reply as *mut Reply).cast(),
            std::mem::size_of::<Reply>(),
            libc::FSOPT_NOFOLLOW,
        )
    };
    let added = reply.added;
    if status != 0 || added.tv_sec <= 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::new(added.tv_sec as u64, added.tv_nsec as u32))
}

#[cfg(not(target_os = "macos"))]
pub fn date_added(_path: &Path) -> Option<SystemTime> {
    None
}

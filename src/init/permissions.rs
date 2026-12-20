//! Preserve supported permission metadata; refuse files we cannot safely replace.
use std::{
    fs::{File, Metadata},
    io,
};

pub(super) fn check(file: &File, original: &Metadata) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let current = file.metadata()?;
        if current.uid() != original.uid() || current.gid() != original.gid() {
            return Err(io::Error::other(
                "pyproject.toml ownership changed; retry after other writers finish",
            ));
        }
        if has_acl(file)? {
            return Err(io::Error::other(
                "pyproject.toml has an extended ACL; use init --pyproject --stdout and an editor that preserves its permissions",
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = (file, original);
    Ok(())
}

pub(super) fn preserve(original: &File, replacement: &File, metadata: &Metadata) -> io::Result<()> {
    check(original, metadata)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let target = replacement.metadata()?;
        if target.uid() != metadata.uid() || target.gid() != metadata.gid() || has_acl(replacement)?
        {
            return Err(io::Error::other(
                "cannot preserve pyproject.toml ownership or inherited ACL; use init --pyproject --stdout",
            ));
        }
    }
    replacement.set_permissions(metadata.permissions())
}

#[cfg(target_os = "linux")]
pub(crate) fn has_acl(file: &File) -> io::Result<bool> {
    use std::{os::fd::AsRawFd, ptr};
    // SAFETY: the live fd and NUL-terminated name are valid. A zero-length query
    // only returns the attribute size and does not dereference the null buffer.
    let size = unsafe {
        libc::fgetxattr(
            file.as_raw_fd(),
            c"system.posix_acl_access".as_ptr(),
            ptr::null_mut(),
            0,
        )
    };
    if size >= 0 {
        return Ok(size > 0);
    }
    let error = io::Error::last_os_error();
    if matches!(error.raw_os_error(), Some(libc::ENODATA | libc::ENOTSUP)) {
        Ok(false)
    } else {
        Err(error)
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn has_acl(file: &File) -> io::Result<bool> {
    use std::{
        ffi::{c_int, c_void},
        os::fd::AsRawFd,
        ptr,
    };
    // Darwin sys/acl.h: opaque acl_t/acl_entry_t; ACL_TYPE_EXTENDED=0x100,
    // ACL_FIRST_ENTRY=0. libSystem is already linked by the Rust standard library.
    unsafe extern "C" {
        fn acl_get_fd_np(fd: c_int, kind: c_int) -> *mut c_void;
        fn acl_get_entry(acl: *mut c_void, index: c_int, entry: *mut *mut c_void) -> c_int;
        fn acl_free(acl: *mut c_void) -> c_int;
    }
    // SAFETY: the descriptor stays alive. We inspect one opaque entry, never
    // dereference it, and release the owned ACL exactly once on every path.
    unsafe {
        let acl = acl_get_fd_np(file.as_raw_fd(), 0x100);
        if acl.is_null() {
            let error = io::Error::last_os_error();
            // Darwin reports ENOENT when this live file descriptor has no ACL.
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(false)
            } else {
                Err(error)
            };
        }
        let mut entry = ptr::null_mut();
        let status = acl_get_entry(acl, 0, &mut entry);
        // Darwin returns 0 for an entry and -1 when there are no entries.
        let error = io::Error::last_os_error();
        acl_free(acl);
        if status == 0 {
            Ok(true)
        } else if error.kind() == io::ErrorKind::InvalidInput {
            Ok(false)
        } else {
            Err(error)
        }
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
pub(crate) fn has_acl(_file: &File) -> io::Result<bool> {
    Err(io::Error::other(
        "permission preservation for init --pyproject is supported on Linux, macOS and Windows; use --stdout on this platform",
    ))
}

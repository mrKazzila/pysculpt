use super::{NAMESPACE, OWNER, STAGING};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::{self, addr_of_mut},
};
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_RENAME_INFORMATION, FileRenameInformation, NtSetInformationFile,
};
use windows_sys::Win32::{
    Foundation::{GENERIC_WRITE, LocalFree, RtlNtStatusToDosError},
    Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
        Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetTokenInformation, INHERIT_ONLY_ACE,
        IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSID, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER,
        TokenOwner, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    },
    System::{
        IO::IO_STATUS_BLOCK,
        SystemServices::ACCESS_ALLOWED_ACE_TYPE,
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

pub(super) struct Directory {
    path: PathBuf,
    // These handles prevent replacing ancestor directories or turning them into reparse points.
    _ancestors: Vec<File>,
}

impl Directory {
    pub(super) fn open(path: &Path, create: bool) -> io::Result<Self> {
        let mut components = path.components();
        let Some(Component::Prefix(prefix)) = components.next() else {
            return Err(io::Error::other("Cache path has no Windows drive prefix"));
        };
        if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
            || components.next() != Some(Component::RootDir)
        {
            return Err(io::Error::other(
                "Cache path must have an absolute local drive prefix",
            ));
        }
        let user = User::current()?;
        let mut path = prefix.as_os_str().to_os_string();
        path.push(r"\");
        let mut path = PathBuf::from(path);
        let mut ancestors = vec![open_dir(&path)?];
        for component in components.chain(std::iter::once(Component::Normal(NAMESPACE.as_ref()))) {
            let Component::Normal(name) = component else {
                return Err(unsafe_path());
            };
            let name_text = name.to_str().ok_or_else(unsafe_path)?;
            if name_text.contains(':') || name_text.ends_with(['.', ' ']) {
                return Err(unsafe_path());
            }
            path.push(name);
            let dir = match open_dir(&path) {
                Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                    let parent = ancestors.last().ok_or_else(unsafe_path)?;
                    user.check_private(parent).map_err(|error| {
                        io::Error::other(format!(
                            "Cache creation parent {:?}: {error}",
                            path.parent()
                        ))
                    })?;
                    match fs::create_dir(&path) {
                        Ok(()) => (),
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                        Err(error) => return Err(error),
                    }
                    open_dir(&path)?
                }
                result => result?,
            };
            ancestors.push(dir);
        }
        for directory in ancestors.iter().rev().take(2) {
            user.check_private(directory).map_err(|error| {
                io::Error::other(format!("Cache base or namespace under {path:?}: {error}"))
            })?;
        }
        let directory = Self {
            path,
            _ancestors: ancestors,
        };
        match directory.read(OWNER) {
            Ok(marker) if marker.metadata()?.len() == 0 => (),
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                for entry in fs::read_dir(&directory.path)? {
                    if entry?.file_name() != OWNER {
                        return match directory.read(OWNER) {
                            Ok(marker) if marker.metadata()?.len() == 0 => Ok(directory),
                            _ => Err(unsafe_path()),
                        };
                    }
                }
                match entry_options()
                    .write(true)
                    .create_new(true)
                    .open(directory.path.join(OWNER))
                {
                    Ok(_) => (),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(error) => return Err(error),
                }
                if directory.read(OWNER)?.metadata()?.len() != 0 {
                    return Err(unsafe_path());
                }
            }
            Err(error) => return Err(error),
            Ok(_) => return Err(unsafe_path()),
        }
        Ok(directory)
    }

    pub(super) fn read(&self, name: &str) -> io::Result<File> {
        let file = entry_options().read(true).open(self.path.join(name))?;
        check_entry(&file)?;
        Ok(file)
    }

    pub(super) fn write(&self, name: &str, header: &[u8], payload: &[u8]) -> io::Result<()> {
        let lock = self
            .lock()
            .map_err(|error| publication_error("open lock file", error))?;
        lock.try_lock()
            .map_err(io::Error::from)
            .map_err(|error| publication_error("acquire writer lock", error))?;
        let merged;
        let payload = if name == super::CLEAN {
            merged = super::merge_clean(self.read(super::CLEAN).ok(), payload);
            merged.as_slice()
        } else {
            payload
        };
        self.remove(STAGING)
            .map_err(|error| publication_error("remove stale staging file", error))?;
        let staging = self.path.join(STAGING);
        let mut file = entry_options()
            .write(true)
            .access_mode(GENERIC_WRITE | DELETE)
            .create_new(true)
            .open(&staging)
            .map_err(|error| publication_error("create staging file", error))?;
        let result = (|| {
            let mut output = io::BufWriter::with_capacity(header.len() + payload.len(), &mut file);
            output
                .write_all(header)
                .map_err(|error| publication_error("buffer header", error))?;
            output
                .write_all(payload)
                .map_err(|error| publication_error("write payload", error))?;
            output
                .flush()
                .map_err(|error| publication_error("flush staging file", error))?;
            drop(output);
            rename_in_place(&file, name)
                .map_err(|error| publication_error("atomically rename staging file", error))
        })();
        drop(file);
        if result.is_err() {
            let _ = self.remove(STAGING);
        }
        result
    }

    pub(super) fn clean(&self) -> io::Result<()> {
        let lock = self.lock()?;
        lock.lock()?;
        self.remove(STAGING)?;
        self.remove(super::CLEAN)?;
        for slot in 0..super::SLOTS {
            self.remove(&format!("{slot:04x}.entry"))?;
        }
        Ok(())
    }

    fn lock(&self) -> io::Result<File> {
        let file = entry_options()
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.join("lock"))?;
        check_entry(&file)?;
        Ok(file)
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        let path = self.path.join(name);
        match fs::symlink_metadata(&path) {
            Ok(info) if info.file_attributes() & FILE_ATTRIBUTE_DIRECTORY == 0 => {
                fs::remove_file(path)
            }
            Ok(_) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

fn rename_in_place(file: &File, name: &str) -> io::Result<()> {
    // All cache names are bounded ASCII basenames. A path would ask Windows to
    // reopen the destination directory, conflicting with our pinned directory handles.
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        || matches!(name, "." | "..")
        || name.ends_with('.')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a cache basename",
        ));
    }
    let filename: Vec<u16> = name.encode_utf16().collect();
    let offset = std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
    let length = offset + filename.len() * size_of::<u16>();
    // usize alignment covers the pointer-aligned Windows header. Include the
    // complete header as well as storage for the flexible filename array.
    let capacity = length.max(size_of::<FILE_RENAME_INFORMATION>());
    let mut buffer = vec![0usize; capacity.div_ceil(size_of::<usize>())];
    let mut status = IO_STATUS_BLOCK::default();
    // SAFETY: buffer is aligned and large enough for the header and filename.
    // The file is live, synchronous, and was opened with DELETE access. A null
    // RootDirectory and a simple name request a rename within its existing parent.
    // Both buffers remain live for the synchronous call. No access checks are bypassed.
    unsafe {
        let information = buffer.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
        (*information).Anonymous.ReplaceIfExists = true;
        (*information).FileNameLength = u32::try_from(filename.len() * size_of::<u16>())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        ptr::copy_nonoverlapping(
            filename.as_ptr(),
            buffer.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>(),
            filename.len(),
        );
        let result = NtSetInformationFile(
            file.as_raw_handle(),
            &mut status,
            information.cast(),
            u32::try_from(capacity)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?,
            FileRenameInformation,
        );
        if result < 0 {
            return Err(io::Error::from_raw_os_error(
                RtlNtStatusToDosError(result) as i32
            ));
        }
    }
    Ok(())
}

fn publication_error(operation: &str, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("Cache publication could not {operation}: {error}"),
    )
}

fn unsafe_path() -> io::Error {
    io::Error::other("Unsafe cache path or Windows permissions")
}

fn open_dir(path: &Path) -> io::Result<File> {
    let dir = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if dir.metadata()?.file_attributes() & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        != FILE_ATTRIBUTE_DIRECTORY
    {
        return Err(unsafe_path());
    }
    Ok(dir)
}

fn entry_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    options
}

fn check_entry(file: &File) -> io::Result<()> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the File owns the live handle and info is writable.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || info.nNumberOfLinks != 1
    {
        return Err(unsafe_path());
    }
    Ok(())
}

struct User {
    user: Vec<usize>,
    default_owner: Vec<usize>,
}

impl User {
    fn current() -> io::Result<Self> {
        let mut token = ptr::null_mut();
        // SAFETY: token points to writable storage; the pseudo process handle is valid.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: OpenProcessToken returned an owned live handle.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut len = 0;
        // SAFETY: a null, zero-length buffer queries the required allocation size.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &mut len,
            )
        };
        if (len as usize) < std::mem::size_of::<TOKEN_USER>() {
            return Err(io::Error::last_os_error());
        }
        let mut data = vec![0usize; (len as usize).div_ceil(std::mem::size_of::<usize>())];
        // SAFETY: data is aligned and has at least len writable bytes.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                data.as_mut_ptr().cast(),
                len,
                &mut len,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0;
        // SAFETY: a null buffer queries the size of the default owner information.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenOwner,
                ptr::null_mut(),
                0,
                &mut len,
            );
        }
        if (len as usize) < std::mem::size_of::<TOKEN_OWNER>() {
            return Err(io::Error::last_os_error());
        }
        let mut default_owner = vec![0usize; (len as usize).div_ceil(std::mem::size_of::<usize>())];
        // SAFETY: the aligned allocation has at least len writable bytes and the token is live.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenOwner,
                default_owner.as_mut_ptr().cast(),
                len,
                &mut len,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            user: data,
            default_owner,
        })
    }

    fn check_private(&self, dir: &File) -> io::Result<()> {
        let mut owner = ptr::null_mut();
        let mut acl: *mut ACL = ptr::null_mut();
        let mut descriptor = SecurityDescriptor(ptr::null_mut());
        // SAFETY: the handle is live and the output pointers are writable. Windows owns
        // the structure layout and returns pointers into the allocated descriptor.
        unsafe {
            let result = GetSecurityInfo(
                dir.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                &mut acl,
                ptr::null_mut(),
                &mut descriptor.0,
            );
            if result != 0 {
                return Err(io::Error::from_raw_os_error(result as i32));
            }
            // SAFETY: GetSecurityInfo returned owner and ACL pointers into descriptor,
            // which remains alive throughout validation.
            self.check_descriptor(owner, acl)
        }
    }

    /// The pointers must refer to a valid Windows security descriptor kept alive by the caller.
    unsafe fn check_descriptor(&self, owner: PSID, acl: *mut ACL) -> io::Result<()> {
        // SAFETY: callers supply valid descriptor pointers and retain their allocation.
        unsafe {
            let user = (*self.user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            if owner.is_null() {
                return Err(io::Error::other("Cache directory has no owner SID"));
            }
            if acl.is_null() {
                return Err(io::Error::other("Cache directory has a null DACL"));
            }
            // SYSTEM and Administrators already have trusted write access in the DACL.
            // An elevated token can use Administrators as its default object owner.
            // Accept that owner only when it also matches this process's TokenOwner.
            let default_owner = (*self.default_owner.as_ptr().cast::<TOKEN_OWNER>()).Owner;
            let trusted_default_owner = EqualSid(owner, default_owner) != 0
                && (IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0
                    || IsWellKnownSid(owner, WinLocalSystemSid) != 0);
            if EqualSid(owner, user) == 0 && !trusted_default_owner {
                let default_owner = (*self.default_owner.as_ptr().cast::<TOKEN_OWNER>()).Owner;
                return Err(io::Error::other(format!(
                    "Cache owner differs from TokenUser (matches TokenOwner={}, Administrators={}, SYSTEM={})",
                    EqualSid(owner, default_owner) != 0,
                    IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0,
                    IsWellKnownSid(owner, WinLocalSystemSid) != 0,
                )));
            }
            for i in 0..u32::from((*acl).AceCount) {
                let mut ace = ptr::null_mut();
                if GetAce(acl, i, &mut ace) == 0 {
                    return Err(io::Error::last_os_error());
                }
                let header = &*ace.cast::<ACE_HEADER>();
                if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                    continue;
                }
                if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                    return Err(io::Error::other(format!(
                        "Cache DACL ACE {i} has unsupported type {} and flags {:#x}",
                        header.AceType, header.AceFlags,
                    )));
                }
                let sid: PSID = addr_of_mut!((*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast();
                if EqualSid(sid, user) == 0
                    && IsWellKnownSid(sid, WinLocalSystemSid) == 0
                    && IsWellKnownSid(sid, WinBuiltinAdministratorsSid) == 0
                {
                    let allowed = &*ace.cast::<ACCESS_ALLOWED_ACE>();
                    return Err(io::Error::other(format!(
                        "Cache DACL ACE {i} grants access to an untrusted SID (mask={:#x}, flags={:#x})",
                        allowed.Mask, header.AceFlags,
                    )));
                }
            }
        }
        Ok(())
    }
}

struct SecurityDescriptor(*mut std::ffi::c_void);

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the descriptor was allocated for GetSecurityInfo and is freed once here.
            unsafe { LocalFree(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use windows_sys::Win32::Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        },
        GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    };

    fn check_sddl(user: &User, sddl: &str) -> io::Result<()> {
        let text: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
        let mut descriptor = SecurityDescriptor(ptr::null_mut());
        // SAFETY: text is NUL terminated; the writable output receives a LocalFree allocation.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                1,
                &mut descriptor.0,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut owner = ptr::null_mut();
        let mut acl = ptr::null_mut();
        let mut present = 0;
        let mut defaulted = 0;
        // SAFETY: the parsed descriptor and all output pointers are valid.
        unsafe {
            if GetSecurityDescriptorOwner(descriptor.0, &mut owner, &mut defaulted) == 0
                || GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut acl, &mut defaulted)
                    == 0
            {
                return Err(io::Error::last_os_error());
            }
            user.check_descriptor(owner, acl)
        }
    }

    fn default_owner_sid(user: &User) -> String {
        let mut text = ptr::null_mut();
        // SAFETY: the token information retains the valid SID, and Windows allocates text.
        unsafe {
            let sid = (*user.default_owner.as_ptr().cast::<TOKEN_OWNER>()).Owner;
            assert_ne!(ConvertSidToStringSidW(sid, &mut text), 0);
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            let result = String::from_utf16(std::slice::from_raw_parts(text, len)).unwrap();
            LocalFree(text.cast());
            result
        }
    }

    #[test]
    fn token_default_owner_with_trusted_inherited_dacl_is_accepted() {
        let user = User::current().unwrap();
        let owner = default_owner_sid(&user);
        check_sddl(&user, &format!("O:{owner}D:(A;ID;FA;;;BA)(A;ID;FA;;;SY)")).unwrap();
    }

    #[test]
    fn default_owner_does_not_allow_untrusted_inherited_access() {
        let user = User::current().unwrap();
        let owner = default_owner_sid(&user);
        let error = check_sddl(&user, &format!("O:{owner}D:(A;ID;FA;;;WD)")).unwrap_err();
        assert!(error.to_string().contains("untrusted SID"), "{error}");
    }

    #[test]
    fn untrusted_owner_is_rejected_even_with_trusted_dacl() {
        let user = User::current().unwrap();
        let error = check_sddl(&user, "O:WDD:(A;;FA;;;BA)(A;;FA;;;SY)").unwrap_err();
        assert!(error.to_string().contains("owner differs"), "{error}");
    }

    #[test]
    fn fresh_custom_cache_reports_the_exact_initialization_failure() {
        let temporary = tempfile::tempdir().unwrap();
        let base = temporary.path().canonicalize().unwrap();
        // Inspect the untouched temporary directory before cache creation can fail.
        let user = User::current().unwrap();
        let parent = open_dir(&base).unwrap();
        user.check_private(&parent)
            .unwrap_or_else(|error| panic!("Fresh temporary directory {base:?} rejected: {error}"));
        let custom = base.join("custom-cache");
        let directory = Directory::open(&custom, true)
            .unwrap_or_else(|error| panic!("Fresh custom cache {custom:?} rejected: {error}"));
        directory
            .write("0000.entry", b"header", b"payload")
            .unwrap();
        assert_eq!(
            directory
                .read("0000.entry")
                .unwrap()
                .metadata()
                .unwrap()
                .len(),
            13
        );
        // A second instance retains another set of ancestor handles throughout
        // replacement. This must not prevent atomic publication.
        let other = Directory::open(&custom, false).unwrap();
        other.write("0000.entry", b"new", b"record").unwrap();
        assert_eq!(
            fs::read(custom.join(NAMESPACE).join("0000.entry")).unwrap(),
            b"newrecord"
        );
        drop(other);
        directory.clean().unwrap();
        assert!(!custom.join(NAMESPACE).join("0000.entry").exists());
    }
}

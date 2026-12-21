use super::{NAMESPACE, OWNER, STAGING};
use rustix::{
    fs::{self, AtFlags, CWD, FlockOperation, Mode, OFlags},
    io::Errno,
    process::geteuid,
};
use std::{
    fs::File,
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};

const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const PRIVATE: Mode = Mode::from_bits_truncate(0o700);

pub(super) struct Directory(File);

impl Directory {
    pub(super) fn open(path: &Path, create: bool) -> io::Result<Self> {
        let uid = geteuid().as_raw();
        if !path.is_absolute() {
            return Err(io::Error::other("Expected an absolute cache directory"));
        }
        let mut dir = File::from(fs::openat(CWD, "/", DIRECTORY, Mode::empty())?);
        for component in path.components() {
            let name = match component {
                Component::RootDir => continue,
                Component::Normal(name) => name,
                _ => return Err(io::Error::other("Unsafe cache directory component")),
            };
            let metadata = dir.metadata()?;
            // A sticky system directory permits private children in shared temporary storage.
            let sticky_system_dir = metadata.uid() == 0 && metadata.mode() & 0o1000 != 0;
            if (metadata.uid() != uid && metadata.uid() != 0)
                || (metadata.mode() & 0o022 != 0 && !sticky_system_dir)
            {
                return Err(io::Error::other("Unsafe cache directory ancestor"));
            }
            dir = child(&dir, name, create)?;
        }
        let metadata = dir.metadata()?;
        if metadata.uid() != uid || metadata.mode() & 0o022 != 0 {
            return Err(io::Error::other(
                "Cache base must be owned by the current user",
            ));
        }
        let dir = child(&dir, NAMESPACE, create)?;
        let metadata = dir.metadata()?;
        if metadata.uid() != uid || metadata.mode() & 0o777 != 0o700 || crate::init::has_acl(&dir)?
        {
            return Err(io::Error::other("Cache directory must be private"));
        }
        let directory = Self(dir);
        match directory.read(OWNER) {
            Ok(marker) if marker.metadata()?.len() == 0 => (),
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                for entry in fs::Dir::read_from(&directory.0)? {
                    let entry = entry?;
                    let name = entry.file_name().to_bytes();
                    if !matches!(name, b"." | b"..") && name != OWNER.as_bytes() {
                        return match directory.read(OWNER) {
                            Ok(marker) if marker.metadata()?.len() == 0 => Ok(directory),
                            _ => Err(io::Error::other("Unrecognized cache directory")),
                        };
                    }
                }
                match fs::openat(
                    &directory.0,
                    OWNER,
                    OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
                    Mode::from_bits_truncate(0o600),
                ) {
                    Ok(_) | Err(Errno::EXIST) => (),
                    Err(error) => return Err(error.into()),
                }
                if directory.read(OWNER)?.metadata()?.len() != 0 {
                    return Err(io::Error::other("Unrecognized cache directory"));
                }
            }
            Err(error) => return Err(error),
            Ok(_) => return Err(io::Error::other("Unrecognized cache directory")),
        }
        Ok(directory)
    }

    pub(super) fn read(&self, name: &str) -> io::Result<File> {
        let file = File::from(fs::openat(
            &self.0,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let info = file.metadata()?;
        if !info.is_file()
            || info.uid() != geteuid().as_raw()
            || info.nlink() != 1
            || info.mode() & 0o777 != 0o600
        {
            return Err(io::Error::other("Unsafe cache entry"));
        }
        Ok(file)
    }

    pub(super) fn write(&self, name: &str, header: &[u8], payload: &[u8]) -> io::Result<()> {
        self.locked(FlockOperation::NonBlockingLockExclusive, || {
            let merged;
            let payload = if name == super::CLEAN {
                merged = super::merge_clean(self.read(super::CLEAN).ok(), payload);
                merged.as_slice()
            } else {
                payload
            };
            // The lock bounds staging storage even across failed or killed writers.
            let create = || {
                fs::openat(
                    &self.0,
                    STAGING,
                    OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
                    Mode::from_bits_truncate(0o600),
                )
            };
            let descriptor = match create() {
                Err(Errno::EXIST) => {
                    self.remove(STAGING)?;
                    create()?
                }
                result => result?,
            };
            let mut file = File::from(descriptor);
            let result = (|| {
                let mut output =
                    io::BufWriter::with_capacity(header.len() + payload.len(), &mut file);
                output.write_all(header)?;
                output.write_all(payload)?;
                output.flush()?;
                fs::renameat(&self.0, STAGING, &self.0, name)?;
                Ok(())
            })();
            if result.is_err() {
                let _ = self.remove(STAGING);
            }
            result
        })
    }

    pub(super) fn clean(&self) -> io::Result<()> {
        self.locked(FlockOperation::LockExclusive, || {
            // Only reserved names in the private namespace are removed. Never recurse.
            self.remove(STAGING)?;
            self.remove(super::CLEAN)?;
            for slot in 0..super::SLOTS {
                self.remove(&format!("{slot:04x}.entry"))?;
            }
            Ok(())
        })
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        match fs::unlinkat(&self.0, name, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) | Err(Errno::ISDIR) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn locked(
        &self,
        operation: FlockOperation,
        action: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        fs::flock(&self.0, operation)?;
        let result = action();
        let unlock = fs::flock(&self.0, FlockOperation::Unlock);
        result.and(unlock.map_err(Into::into))
    }
}

fn child(dir: &File, name: impl rustix::path::Arg + Copy, create: bool) -> io::Result<File> {
    let open = || fs::openat(dir, name, DIRECTORY, Mode::empty()).map(File::from);
    match open() {
        Err(Errno::NOENT) if create => {
            match fs::mkdirat(dir, name, PRIVATE) {
                Ok(()) | Err(Errno::EXIST) => (),
                Err(error) => return Err(error.into()),
            }
            Ok(open()?)
        }
        result => Ok(result?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs as stdfs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[test]
    fn unsafe_namespace_permissions_and_nonempty_owner_are_rejected() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        drop(Directory::open(&base, true).unwrap());
        let namespace = base.join(NAMESPACE);
        for mode in [0o701, 0o750, 0o770] {
            stdfs::set_permissions(&namespace, stdfs::Permissions::from_mode(mode)).unwrap();
            let rejected = Directory::open(&base, true).is_err();
            stdfs::set_permissions(&namespace, stdfs::Permissions::from_mode(0o700)).unwrap();
            assert!(rejected, "{mode:o}");
        }
        stdfs::write(namespace.join(OWNER), b"not an owner marker").unwrap();
        assert!(Directory::open(&base, true).is_err());
    }

    #[test]
    fn entries_require_private_regular_files_with_one_link() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let directory = Directory::open(&base, true).unwrap();
        directory.write("entry", b"head", b"body").unwrap();
        let entry = base.join(NAMESPACE).join("entry");
        assert_eq!(stdfs::read(&entry).unwrap(), b"headbody");
        let opened = directory.read("entry").unwrap();
        // Reads must neither block on a substituted FIFO nor leak private entries into children.
        assert!(fs::fcntl_getfl(&opened).unwrap().contains(OFlags::NONBLOCK));
        assert!(
            rustix::io::fcntl_getfd(&opened)
                .unwrap()
                .contains(rustix::io::FdFlags::CLOEXEC)
        );
        drop(opened);
        stdfs::set_permissions(&entry, stdfs::Permissions::from_mode(0o640)).unwrap();
        assert!(directory.read("entry").is_err());
        stdfs::set_permissions(&entry, stdfs::Permissions::from_mode(0o600)).unwrap();
        let link = base.join("hardlink");
        stdfs::hard_link(&entry, &link).unwrap();
        assert!(directory.read("entry").is_err());
        stdfs::remove_file(link).unwrap();
        assert!(directory.read("entry").is_ok());
        let symbolic = base.join(NAMESPACE).join("symbolic");
        symlink(&entry, &symbolic).unwrap();
        assert!(directory.read("symbolic").is_err());
        stdfs::create_dir(base.join(NAMESPACE).join("directory")).unwrap();
        assert!(directory.read("directory").is_err());
    }

    #[test]
    fn unsafe_ancestors_and_symlinks_fall_back_without_creating_a_cache() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let parent = base.join("shared");
        let child = parent.join("child");
        stdfs::create_dir(&parent).unwrap();
        stdfs::set_permissions(&parent, stdfs::Permissions::from_mode(0o770)).unwrap();
        assert!(Directory::open(&parent, true).is_err());
        let result = Directory::open(&child, true);
        stdfs::set_permissions(&parent, stdfs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert!(!child.exists());
        // A root-owned sticky directory is allowed as an ancestor only.
        stdfs::set_permissions(&parent, stdfs::Permissions::from_mode(0o1770)).unwrap();
        assert!(Directory::open(&parent, true).is_err());
        let result = Directory::open(&child, true);
        stdfs::set_permissions(&parent, stdfs::Permissions::from_mode(0o700)).unwrap();
        if geteuid().as_raw() == 0 {
            drop(result.unwrap());
            assert!(child.join(NAMESPACE).is_dir());
        } else {
            assert!(result.is_err());
            assert!(!child.exists());
        }
        symlink(&parent, base.join("link")).unwrap();
        assert!(Directory::open(&base.join("link"), true).is_err());
        let absent = base.join("absent");
        assert!(Directory::open(&absent, false).is_err());
        assert!(!absent.exists());
    }

    #[test]
    fn stale_staging_symlink_is_replaced_without_touching_its_target() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let directory = Directory::open(&base, true).unwrap();
        let outside = base.join("unrelated-to-cache.txt");
        stdfs::write(&outside, b"preserve this file").unwrap();
        symlink(&outside, base.join(NAMESPACE).join(STAGING)).unwrap();
        directory.write("entry", b"head", b"body").unwrap();
        assert_eq!(stdfs::read(outside).unwrap(), b"preserve this file");
        assert_eq!(
            stdfs::read(base.join(NAMESPACE).join("entry")).unwrap(),
            b"headbody"
        );
        assert!(!base.join(NAMESPACE).join(STAGING).exists());
    }
}

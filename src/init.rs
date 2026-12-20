use crate::{cli::Rule, config};
mod permissions;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use permissions::has_acl;
use pysculpt::{CanonicalOrder, ClassCategory, ModuleCategory, Order};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    hash::Hash,
    io::{self, Seek, Write},
    path::Path,
};

fn groups<C: Copy + Eq + Hash>(all: &[C], order: &Order<C>, key: fn(C) -> &'static str) -> String {
    let mut groups = BTreeMap::<usize, Vec<&str>>::new();
    for &category in all {
        groups
            .entry(order.priority(category))
            .or_default()
            .push(key(category));
    }
    let mut text = String::from("order = [\n");
    for group in groups.values() {
        text.push_str(&format!("    {group:?},\n"));
    }
    text.push_str("]\n");
    text
}

pub fn defaults(pyproject: bool) -> String {
    let order = CanonicalOrder::default();
    let ids: Vec<_> = Rule::ALL.iter().map(|r| r.metadata().id).collect();
    let standalone = format!(
        "# Standalone pysculpt configuration; all built-in defaults.\n\
# Additional gitignore-style exclusions, relative to this file.\n\
# Explicit Python files bypass recursive exclusions.\n\
exclude = []\n\n\
# CLI --select and --ignore replace these lists; ignore wins.\n\
[lint]\nselect = {ids:?}\nignore = []\n\n\
# Every category appears exactly once. Members of a group have equal priority.\n\
[module]\n{}\n[class]\n{}",
        groups(ModuleCategory::ALL, &order.module, ModuleCategory::key),
        groups(ClassCategory::ALL, &order.class, ClassCategory::key)
    );
    if pyproject {
        standalone
            .replace(
                "# Standalone pysculpt configuration; all built-in defaults.",
                "# pysculpt configuration; all built-in defaults.\n[tool.pysculpt]",
            )
            .replace("[lint]", "[tool.pysculpt.lint]")
            .replace("[module]", "[tool.pysculpt.module]")
            .replace("[class]", "[tool.pysculpt.class]")
    } else {
        standalone
    }
}

pub fn run(stdout: bool, pyproject: bool) -> io::Result<()> {
    let text = defaults(pyproject);
    if stdout {
        return io::stdout().lock().write_all(text.as_bytes());
    }
    let cwd = std::env::current_dir()?;
    if pyproject {
        append_pyproject(&cwd, &text).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot initialize pyproject.toml: {error}"),
            )
        })?;
        return writeln!(
            io::stdout().lock(),
            "Added pysculpt configuration to pyproject.toml"
        );
    }
    let target = cwd.join("pysculpt.toml");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!(
                    "Cannot create {}: {error}; existing files and symlinks are never overwritten",
                    target.display()
                ),
            )
        })?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    writeln!(io::stdout().lock(), "Created pysculpt.toml")?;
    for directory in cwd.ancestors() {
        for name in ["pysculpt.toml", "pyproject.toml"] {
            let candidate = directory.join(name);
            if candidate != target && fs::symlink_metadata(&candidate).is_ok() {
                warn(&candidate)?;
                return Ok(());
            }
        }
    }
    Ok(())
}

fn warn(path: &Path) -> io::Result<()> {
    writeln!(
        io::stderr().lock(),
        "Note: {} also exists; pysculpt.toml takes precedence for checks from this directory. No existing configuration was merged or modified.",
        crate::reporter::printable(&path.to_string_lossy())
    )
}

fn no_standalone(cwd: &Path) -> io::Result<()> {
    match fs::symlink_metadata(cwd.join("pysculpt.toml")) {
        Ok(_) => Err(io::Error::other(
            "pysculpt.toml already exists in this directory; choose one configuration file before retrying",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn regular_target(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "an existing regular pyproject.toml is required in the current directory: {error}"
            ),
        )
    })?;
    if !metadata.is_file() || metadata.is_symlink() {
        return Err(io::Error::other(
            "pyproject.toml must be a regular file, not a symbolic link or directory",
        ));
    }
    if metadata.permissions().readonly() {
        return Err(io::Error::other(
            "pyproject.toml is read-only; restore write permission before retrying",
        ));
    }
    Ok(metadata)
}

fn prepare_pyproject(original: &str, block: &str, path: &Path) -> io::Result<String> {
    let table = original.parse::<toml::Table>().map_err(|error| {
        io::Error::other(format!("invalid TOML; correct it before retrying: {error}"))
    })?;
    if let Some(tool) = table.get("tool") {
        let tool = tool.as_table().ok_or_else(|| {
            io::Error::other(
                "tool must be a table; its existing value conflicts with tool.pysculpt",
            )
        })?;
        if tool.contains_key("pysculpt") {
            return Err(io::Error::other(
                "tool.pysculpt already exists; initialization does not merge or overwrite configuration",
            ));
        }
    }
    // Leave every original byte untouched, including mixed line endings.
    let newline = if original.contains("\r\n") && !original.replace("\r\n", "").contains('\n') {
        "\r\n"
    } else {
        "\n"
    };
    let mut result = original.to_owned();
    if !result.is_empty() && !result.ends_with('\n') {
        result.push_str(newline);
    }
    result.push_str(newline);
    result.push_str(&block.replace('\n', newline));
    config::validate_pyproject(&result, path).map_err(|error| {
        io::Error::other(format!(
            "generated namespace conflicts with the existing document; no changes made: {error}"
        ))
    })?;
    Ok(result)
}

fn unchanged(
    path: &Path,
    file: &mut File,
    identity: &same_file::Handle,
    metadata: &Metadata,
    original: &str,
) -> io::Result<()> {
    let current = regular_target(path)?;
    permissions::check(file, metadata)?;
    #[cfg(unix)]
    let changed = {
        use std::os::unix::fs::MetadataExt;
        let opened = identity.as_file().metadata()?;
        (current.dev(), current.ino()) != (opened.dev(), opened.ino())
    };
    #[cfg(not(unix))]
    let changed = same_file::Handle::from_path(path)? != *identity;
    if changed
        || current.permissions() != metadata.permissions()
        || current.len() != metadata.len()
        || current.modified()? != metadata.modified()?
    {
        return Err(io::Error::other(
            "pyproject.toml changed during initialization; retry after other writers finish",
        ));
    }
    // Read through the locked handle; a separate Windows handle cannot read a locked range.
    file.rewind()?;
    let content = config::read_source(file)?;
    if content != original {
        return Err(io::Error::other(
            "pyproject.toml content changed during initialization; retry after other writers finish",
        ));
    }
    Ok(())
}

fn append_pyproject(cwd: &Path, block: &str) -> io::Result<()> {
    no_standalone(cwd)?;
    let path = cwd.join("pyproject.toml");
    regular_target(&path)?;
    // Opening read/write enforces write access without truncating or writing the original.
    #[cfg(unix)]
    let directory = File::open(cwd)?;
    #[cfg(unix)]
    directory.try_lock().map_err(|error| {
        io::Error::other(format!(
            "cannot lock project directory during initialization: {error}"
        ))
    })?;
    #[cfg(unix)]
    let mut file = {
        use rustix::fs::{Mode, OFlags, openat};
        let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        File::from(openat(&directory, "pyproject.toml", flags, Mode::empty())?)
    };
    #[cfg(not(unix))]
    let mut file = {
        let mut options = OpenOptions::new();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        options.read(true).write(true).open(&path)?
    };
    let metadata = file.metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other("refusing a pyproject.toml reparse point"));
        }
    }
    if !metadata.is_file() {
        return Err(io::Error::other("pyproject.toml must be a regular file"));
    }
    file.try_lock().map_err(|error| {
        io::Error::other(format!(
            "cannot lock pyproject.toml; close other writers and retry: {error}"
        ))
    })?;
    let identity = same_file::Handle::from_file(file.try_clone()?)?;
    let original = config::read_source(&mut file)?;
    unchanged(&path, &mut file, &identity, &metadata, &original)?;
    let replacement = prepare_pyproject(&original, block, &path)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".pysculpt-init-")
        .tempfile_in(cwd)?;
    temporary.write_all(replacement.as_bytes())?;
    permissions::preserve(&file, temporary.as_file(), &metadata)?;
    temporary.as_file().sync_all()?;
    no_standalone(cwd)?;
    unchanged(&path, &mut file, &identity, &metadata, &original)?;
    replace(temporary, &path)?;
    // Keep the original file and its lock alive until replacement is complete.
    drop(identity);
    drop(file);
    Ok(())
}

#[cfg(not(windows))]
fn replace(temporary: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(windows)]
fn replace(temporary: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    // ReplaceFileW opens the replacement without sharing; close our handle first.
    // TempPath retains cleanup on failure while the original stays locked.
    let temporary = temporary.into_temp_path();
    let target: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let source: Vec<u16> = temporary.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: both paths are NUL-terminated and alive for the call. Null optional
    // pointers request no backup. Flags=0 requires preservation of the target DACL.
    let success = unsafe {
        ReplaceFileW(
            target.as_ptr(),
            source.as_ptr(),
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    // TempPath cleans up on errors; after success its old path no longer exists.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_check_rejects_changed_content_and_identity() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("pyproject.toml");
        fs::write(&path, "# original\n").unwrap();
        let mut file = File::open(&path).unwrap();
        let metadata = file.metadata().unwrap();
        let identity = same_file::Handle::from_file(file.try_clone().unwrap()).unwrap();
        unchanged(&path, &mut file, &identity, &metadata, "# original\n").unwrap();
        // Force a same-size in-place change; content comparison is still required.
        fs::write(&path, "# modified\n").unwrap();
        let changed_metadata = file.metadata().unwrap();
        assert!(
            unchanged(
                &path,
                &mut file,
                &identity,
                &changed_metadata,
                "# original\n"
            )
            .is_err()
        );
        let replacement = root.path().join("other.toml");
        fs::rename(&path, &replacement).unwrap();
        fs::write(&path, "# original\n").unwrap();
        assert!(unchanged(&path, &mut file, &identity, &metadata, "# original\n").is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "# original\n");
    }

    #[test]
    fn replacement_succeeds_while_original_is_locked() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("pyproject.toml");
        fs::write(&target, "# original\n").unwrap();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&target)
            .unwrap();
        file.try_lock().unwrap();
        let mut temporary = tempfile::NamedTempFile::new_in(root.path()).unwrap();
        temporary.write_all(b"# replacement\n").unwrap();
        let temporary_path = temporary.path().to_owned();
        replace(temporary, &target).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "# replacement\n");
        assert!(!temporary_path.exists());
        drop(file);
    }

    #[test]
    fn failed_replacement_removes_temporary_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("pyproject.toml");
        fs::create_dir(&target).unwrap();
        let temporary = tempfile::NamedTempFile::new_in(root.path()).unwrap();
        let temporary_path = temporary.path().to_owned();
        assert!(replace(temporary, &target).is_err());
        assert!(!temporary_path.exists());
        assert!(target.is_dir());
    }
}

use ignore::{
    WalkBuilder,
    gitignore::{Gitignore, GitignoreBuilder},
};
use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

#[derive(Default)]
pub struct Discovery {
    pub files: Vec<SourceFile>,
    pub errors: DiscoveryErrors,
}

#[derive(Default)]
pub struct DiscoveryErrors {
    pub entries: BTreeSet<(PathBuf, String)>,
    pub bytes: usize,
    full: bool,
}

impl DiscoveryErrors {
    fn insert(&mut self, entry: (PathBuf, String)) {
        let cost =
            std::mem::size_of::<(PathBuf, String)>() + entry.0.capacity() + entry.1.capacity();
        if cost > REPORT_BYTES - self.bytes {
            self.full = true;
        } else if self.entries.insert(entry) {
            self.bytes += cost;
        }
    }
}

pub const REPORT_BYTES: usize = 32 * 1024 * 1024;

pub struct SourceFile {
    pub path: PathBuf,
    identity: FileIdentity,
}

impl SourceFile {
    pub fn open(&self) -> io::Result<File> {
        let file = open_source(&self.path)?;
        if opened_identity(&file)? != self.identity {
            return Err(io::Error::other("Source changed after discovery"));
        }
        Ok(file)
    }
}

#[derive(Clone, Default)]
pub struct Exclusions(Option<Arc<ExclusionMatchers>>);

struct ExclusionMatchers {
    base: PathBuf,
    rooted: Gitignore,
    outside: Gitignore,
}

impl Exclusions {
    pub fn new<'a>(
        base: &Path,
        setting: &str,
        patterns: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, String> {
        let mut patterns = patterns.into_iter().peekable();
        if patterns.peek().is_none() {
            return Ok(Self::default());
        }
        let mut rooted = GitignoreBuilder::new(".");
        let mut outside = GitignoreBuilder::new(".");
        rooted.allow_unclosed_class(false);
        outside.allow_unclosed_class(false);
        for (index, pattern) in patterns.enumerate() {
            let error = |reason: &str| format!("{setting}[{index}] {pattern:?}: {reason}");
            if pattern.trim().is_empty()
                || pattern.starts_with(['!', '#'])
                || pattern.trim_end() == "/"
                || pattern.contains(['\n', '\r', '\0'])
            {
                return Err(error(
                    "expected a nonempty glob without negation or comment syntax",
                ));
            }
            rooted
                .add_line(None, pattern)
                .map_err(|err| error(&err.to_string()))?;
            if !pattern.strip_suffix('/').unwrap_or(pattern).contains('/') {
                outside
                    .add_line(None, pattern)
                    .map_err(|err| error(&err.to_string()))?;
            }
        }
        let build = |matcher: GitignoreBuilder| {
            matcher
                .build()
                .map_err(|error| format!("{setting}: {error}"))
        };
        Ok(Self(Some(Arc::new(ExclusionMatchers {
            base: base.into(),
            rooted: build(rooted)?,
            outside: build(outside)?,
        }))))
    }

    pub(crate) fn matches(&self, path: &Path, is_dir: bool) -> bool {
        let Some(matchers) = &self.0 else {
            return false;
        };
        if let Ok(relative) = path.strip_prefix(&matchers.base) {
            !relative.as_os_str().is_empty()
                && matchers.rooted.matched(relative, is_dir).is_ignore()
        } else {
            path.file_name().is_some_and(|name| {
                matchers
                    .outside
                    .matched(Path::new(name), is_dir)
                    .is_ignore()
            })
        }
    }

    fn excludes_root(&self, root: &Path) -> bool {
        let Some(matchers) = &self.0 else {
            return false;
        };
        root.ancestors()
            .take_while(|path| *path != matchers.base)
            .any(|path| self.matches(path, true))
    }
}

fn python(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "py")
}

fn excluded(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(
            ".git"
                | ".venv"
                | "venv"
                | "__pycache__"
                | ".ruff_cache"
                | ".mypy_cache"
                | ".pytest_cache"
                | "node_modules"
        )
    ) || path.join("pyvenv.cfg").is_file()
}

fn display_path(cwd: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(cwd) {
        Ok(relative) if relative.as_os_str().is_empty() => PathBuf::from("."),
        Ok(relative) => relative.into(),
        Err(_) => path.into(),
    }
}

// Bound the paths and errors retained before identity deduplication. Home
// Assistant alone has over 21,000 Python candidates in a normal checkout.
const MAX_ENTRIES: usize = 32_768;

enum DiscoveryLimit {
    Entries,
    Diagnostics,
    Deadline,
}

impl DiscoveryLimit {
    fn check(entries: usize, errors: &DiscoveryErrors, deadline: Instant) -> Result<(), Self> {
        if errors.full {
            Err(Self::Diagnostics)
        } else if entries + errors.entries.len() >= MAX_ENTRIES {
            Err(Self::Entries)
        } else if Instant::now() >= deadline {
            Err(Self::Deadline)
        } else {
            Ok(())
        }
    }

    fn message(self) -> String {
        match self {
            Self::Entries => format!(
                "Incomplete report: discovery limit of {MAX_ENTRIES} candidates and errors reached"
            ),
            Self::Diagnostics => {
                "Incomplete report: discovery diagnostic budget of 32 MiB reached".into()
            }
            Self::Deadline => {
                "Incomplete report: run time limit of 300 seconds reached during discovery".into()
            }
        }
    }
}

fn walk(
    root: &Path,
    candidates: &mut BTreeSet<PathBuf>,
    errors: &mut DiscoveryErrors,
    cwd: &Path,
    exclusions: &Exclusions,
    deadline: Instant,
) -> Result<(), DiscoveryLimit> {
    if Instant::now() >= deadline {
        return Err(DiscoveryLimit::Deadline);
    }
    if excluded(root) || exclusions.excludes_root(root) {
        return Ok(());
    }
    let exclusions = exclusions.clone();
    let walker = WalkBuilder::new(root)
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .follow_links(false)
        .filter_entry(move |entry| {
            if Instant::now() >= deadline {
                return false;
            }
            let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
            !(is_dir && excluded(entry.path()) || exclusions.matches(entry.path(), is_dir))
        })
        .build();
    for entry in walker {
        DiscoveryLimit::check(candidates.len(), errors, deadline)?;
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let mut cause = &error;
                while let ignore::Error::WithDepth { err, .. } = cause {
                    cause = err;
                }
                let (path, message) = match cause {
                    ignore::Error::WithPath { path, err } => (path.as_path(), err.to_string()),
                    _ => (root, error.to_string()),
                };
                errors.insert((display_path(cwd, path), message));
                continue;
            }
        };
        if let Some(error) = entry.error() {
            errors.insert((display_path(cwd, entry.path()), error.to_string()));
        }
        if entry.file_type().is_some_and(|t| t.is_file()) && python(entry.path()) {
            candidates.insert(display_path(cwd, entry.path()));
        }
    }
    if Instant::now() >= deadline {
        return Err(DiscoveryLimit::Deadline);
    }
    Ok(())
}

type FileIdentity = (u64, u64);

#[cfg(unix)]
fn regular_identity(metadata: fs::Metadata) -> io::Result<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular file"));
    }
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(unix)]
fn identity(path: &Path) -> io::Result<FileIdentity> {
    regular_identity(fs::symlink_metadata(path)?)
}

#[cfg(unix)]
fn opened_identity(file: &File) -> io::Result<FileIdentity> {
    regular_identity(file.metadata()?)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn open_source(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};

    // Nonblocking open prevents a replacement FIFO from stalling before the type check.
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    #[cfg(target_os = "macos")]
    let flags = flags | OFlags::NOFOLLOW_ANY;
    #[cfg(not(target_os = "macos"))]
    let flags = flags | OFlags::NOFOLLOW;
    Ok(open(path, flags, Mode::empty())?.into())
}

#[cfg(target_os = "linux")]
fn open_source(path: &Path) -> io::Result<File> {
    use rustix::{
        fd::{AsFd, OwnedFd},
        fs::{CWD, Mode, OFlags, openat},
    };

    // Keep each directory anchored by its descriptor as we open the next component.
    let mut parent: Option<OwnedFd> = None;
    let mut components = path.components().peekable();
    let flags = OFlags::CLOEXEC | OFlags::NOFOLLOW;
    while let Some(component) = components.next() {
        let directory = match &parent {
            Some(parent) => parent.as_fd(),
            None => CWD,
        };
        let name = component.as_os_str();
        if components.peek().is_none() {
            // A FIFO can replace the source, so opening must not wait for a writer.
            return Ok(openat(directory, name, flags | OFlags::NONBLOCK, Mode::empty())?.into());
        }
        parent = Some(openat(
            directory,
            name,
            flags | OFlags::DIRECTORY | OFlags::PATH,
            Mode::empty(),
        )?);
    }
    Err(io::Error::other("Expected a source path"))
}

#[cfg(windows)]
fn source_options() -> fs::OpenOptions {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

    let mut options = fs::OpenOptions::new();
    options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    options
}

#[cfg(windows)]
fn open_source(path: &Path) -> io::Result<File> {
    source_options().read(true).open(path)
}

#[cfg(windows)]
fn identity(path: &Path) -> io::Result<FileIdentity> {
    use std::os::windows::fs::OpenOptionsExt;

    let file = source_options().access_mode(0).open(path)?;
    opened_identity(&file)
}

#[cfg(windows)]
fn opened_identity(file: &File) -> io::Result<FileIdentity> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_TYPE_DISK, GetFileInformationByHandle, GetFileType,
    };

    let handle = file.as_raw_handle();
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the File owns the live handle and info is writable.
    unsafe {
        if GetFileType(handle) != FILE_TYPE_DISK {
            return Err(io::Error::other("Expected a regular file"));
        }
        if GetFileInformationByHandle(handle, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(io::Error::other("Expected a regular file"));
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Ok((u64::from(info.dwVolumeSerialNumber), index))
}

#[cfg(not(any(unix, windows)))]
fn open_source(_path: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Safe source opening is unavailable on this platform",
    ))
}

#[cfg(not(any(unix, windows)))]
fn identity(path: &Path) -> io::Result<FileIdentity> {
    opened_identity(&open_source(path)?)
}

#[cfg(not(any(unix, windows)))]
fn opened_identity(_file: &File) -> io::Result<FileIdentity> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Source identity is unavailable on this platform",
    ))
}

fn add_input(
    cwd: &Path,
    path: &Path,
    roots: &mut BTreeSet<PathBuf>,
    candidates: &mut BTreeSet<PathBuf>,
) -> io::Result<()> {
    let entry = fs::symlink_metadata(path)?;
    let target = path.canonicalize()?;
    let metadata = if entry.is_symlink() {
        let metadata = fs::metadata(&target)?;
        if metadata.is_dir() {
            return Err(io::Error::other(
                "Explicit directory symlinks are unsupported",
            ));
        }
        metadata
    } else {
        entry
    };
    if metadata.is_dir() {
        roots.insert(target);
    } else if metadata.is_file() && python(path) && python(&target) {
        candidates.insert(display_path(cwd, &target));
    } else {
        return Err(io::Error::other(
            "Expected a directory or a regular .py file",
        ));
    }
    Ok(())
}

pub fn discover(
    cwd: &Path,
    inputs: &[PathBuf],
    exclusions: &Exclusions,
    deadline: Instant,
) -> Discovery {
    let mut result = Discovery::default();
    let mut roots = BTreeSet::new();
    let mut candidates = BTreeSet::new();
    let mut incomplete = None;
    for input in inputs {
        if let Err(limit) =
            DiscoveryLimit::check(roots.len() + candidates.len(), &result.errors, deadline)
        {
            incomplete = Some(limit);
            break;
        }
        let path: PathBuf = cwd.join(input).components().collect();
        if let Err(error) = add_input(cwd, &path, &mut roots, &mut candidates) {
            result
                .errors
                .insert((display_path(cwd, &path), error.to_string()));
        }
    }
    for root in roots {
        if let Err(limit) = walk(
            &root,
            &mut candidates,
            &mut result.errors,
            cwd,
            exclusions,
            deadline,
        ) {
            incomplete.get_or_insert(limit);
            break;
        }
    }
    let mut seen = HashSet::new();
    for path in candidates {
        if Instant::now() >= deadline {
            incomplete.get_or_insert(DiscoveryLimit::Deadline);
            break;
        }
        match identity(&path) {
            Ok(id) => {
                if seen.insert(id) {
                    result.files.push(SourceFile { path, identity: id });
                }
            }
            Err(error) => {
                result.errors.insert((path, error.to_string()));
            }
        }
    }
    if result.errors.full {
        incomplete.get_or_insert(DiscoveryLimit::Diagnostics);
    }
    if let Some(limit) = incomplete {
        result.errors.entries.insert((".".into(), limit.message()));
    }
    result
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn opening_rejects_a_symlink_inserted_after_discovery() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().canonicalize().unwrap().join("source.py");
        fs::write(&path, "x = 0").unwrap();
        let source = SourceFile {
            identity: identity(&path).unwrap(),
            path,
        };
        let original = source.path.with_extension("original");
        fs::rename(&source.path, &original).unwrap();
        symlink(original, &source.path).unwrap();
        assert!(source.open().is_err());
    }

    #[test]
    fn opening_rejects_a_different_regular_file_at_the_discovered_path() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().canonicalize().unwrap().join("source.py");
        fs::write(&path, "x = 0").unwrap();
        let source = SourceFile {
            identity: identity(&path).unwrap(),
            path,
        };
        fs::rename(&source.path, source.path.with_extension("original")).unwrap();
        fs::write(&source.path, "x = 1").unwrap();
        assert_eq!(
            source.open().unwrap_err().to_string(),
            "Source changed after discovery",
        );
    }

    #[test]
    fn discovery_budget_counts_errors_and_includes_exact_limit() {
        let future = Instant::now() + std::time::Duration::from_secs(60);
        let mut errors = DiscoveryErrors::default();
        errors.insert((PathBuf::from("unreadable.py"), "not readable".into()));
        for total in [32_767, 32_768, 32_769] {
            assert_eq!(
                DiscoveryLimit::check(total - 1, &errors, future).is_ok(),
                total < 32_768
            );
        }
        assert!(matches!(
            DiscoveryLimit::check(0, &errors, Instant::now()),
            Err(DiscoveryLimit::Deadline)
        ));
    }

    #[test]
    fn discovery_error_accounting_accepts_exact_budget_and_deduplicates() {
        let entry = (PathBuf::from("unreadable.py"), "not readable".to_owned());
        let cost =
            std::mem::size_of::<(PathBuf, String)>() + entry.0.capacity() + entry.1.capacity();
        let documented_budget = 32 * 1024 * 1024;
        for remaining in [cost - 1, cost, cost + 1] {
            let mut errors = DiscoveryErrors {
                bytes: documented_budget - remaining,
                ..Default::default()
            };
            errors.insert(entry.clone());
            assert_eq!(errors.full, remaining < cost);
            assert_eq!(errors.entries.len(), usize::from(remaining >= cost));
            assert_eq!(
                errors.bytes,
                documented_budget - remaining + if remaining >= cost { cost } else { 0 }
            );
        }
        let mut errors = DiscoveryErrors::default();
        errors.insert(entry.clone());
        errors.insert(entry);
        assert_eq!(errors.entries.len(), 1);
        assert_eq!(errors.bytes, cost);
    }
}

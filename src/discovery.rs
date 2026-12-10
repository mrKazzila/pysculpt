use ignore::{
    WalkBuilder,
    gitignore::{Gitignore, GitignoreBuilder},
};
use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub struct Discovery {
    pub files: Vec<PathBuf>,
    pub errors: BTreeSet<(PathBuf, String)>,
}

#[derive(Clone, Default)]
pub struct Exclusions(Option<Arc<ExclusionMatchers>>);

struct ExclusionMatchers {
    base: PathBuf,
    rooted: Gitignore,
    outside: Gitignore,
}

impl Exclusions {
    pub fn new(base: PathBuf, patterns: &[String]) -> Result<Self, String> {
        if patterns.is_empty() {
            return Ok(Self::default());
        }
        let mut rooted = GitignoreBuilder::new(".");
        let mut outside = GitignoreBuilder::new(".");
        rooted.allow_unclosed_class(false);
        outside.allow_unclosed_class(false);
        for (index, pattern) in patterns.iter().enumerate() {
            let error = |reason: &str| format!("exclude[{index}] {pattern:?}: {reason}");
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
            matcher.build().map_err(|error| format!("exclude: {error}"))
        };
        Ok(Self(Some(Arc::new(ExclusionMatchers {
            base,
            rooted: build(rooted)?,
            outside: build(outside)?,
        }))))
    }

    fn matches(&self, path: &Path, is_dir: bool) -> bool {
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

fn walk(
    root: &Path,
    candidates: &mut BTreeSet<PathBuf>,
    errors: &mut BTreeSet<(PathBuf, String)>,
    cwd: &Path,
    exclusions: &Exclusions,
) {
    if excluded(root) || exclusions.excludes_root(root) {
        return;
    }
    let exclusions = exclusions.clone();
    let walker = WalkBuilder::new(root)
        .require_git(false)
        .git_global(false)
        .git_exclude(false)
        .follow_links(false)
        .filter_entry(move |entry| {
            let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
            !(is_dir && excluded(entry.path()) || exclusions.matches(entry.path(), is_dir))
        })
        .build();
    for entry in walker {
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
}

#[cfg(unix)]
fn identity(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular file"));
    }
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(windows)]
fn identity(path: &Path) -> io::Result<same_file::Handle> {
    same_file::Handle::from_path(path)
}

#[cfg(not(any(unix, windows)))]
fn identity(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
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

pub fn discover(cwd: &Path, inputs: &[PathBuf], exclusions: &Exclusions) -> Discovery {
    let mut result = Discovery::default();
    let mut roots = BTreeSet::new();
    let mut candidates = BTreeSet::new();
    for input in inputs {
        let path: PathBuf = cwd.join(input).components().collect();
        if let Err(error) = add_input(cwd, &path, &mut roots, &mut candidates) {
            result
                .errors
                .insert((display_path(cwd, &path), error.to_string()));
        }
    }
    for root in roots {
        walk(&root, &mut candidates, &mut result.errors, cwd, exclusions);
    }
    let mut seen = HashSet::new();
    for path in candidates {
        match identity(&path) {
            Ok(id) => {
                if seen.insert(id) {
                    result.files.push(path);
                }
            }
            Err(error) => {
                result.errors.insert((path, error.to_string()));
            }
        }
    }
    result
}

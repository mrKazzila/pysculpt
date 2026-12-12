use crate::cli::{Cli, InstallShell};
use clap::CommandFactory;
use clap_complete::aot::Shell;
#[cfg(unix)]
use rustix::fs::{AtFlags, Mode, OFlags, mkdirat, openat, renameat, unlinkat};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Seek, Write},
    path::{Path, PathBuf},
};

fn detect_shell() -> io::Result<InstallShell> {
    let shell = env::var_os("SHELL")
        .ok_or_else(|| io::Error::other("SHELL is unset; pass --shell bash, zsh, or fish"))?;
    match Path::new(&shell).file_name().and_then(|name| name.to_str()) {
        Some("bash") => Ok(InstallShell::Bash),
        Some("zsh") => Ok(InstallShell::Zsh),
        Some("fish") => Ok(InstallShell::Fish),
        _ => Err(io::Error::other(
            "unsupported SHELL; pass --shell bash, zsh, or fish",
        )),
    }
}

fn home() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("HOME is unset; cannot install completions"))
}

fn reject_symlink(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(io::Error::other(format!(
            "refusing to overwrite symlink: {}",
            path.display()
        ))),
        Ok(metadata) if !metadata.is_file() => Err(io::Error::other(format!(
            "expected a regular file: {}",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

// HOME (or the explicitly selected XDG config root) is the trust boundary.
// Verify descendants before creating the next directory. Windows directory
// handles exclude delete sharing so a checked directory cannot be replaced.
fn checked_directory(path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    let file = fs::File::from(openat(
        rustix::fs::CWD,
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(path)?
    };
    verify_directory(file)
}

fn verify_directory(file: fs::File) -> io::Result<fs::File> {
    let metadata = file.metadata()?;
    if !metadata.is_dir() {
        return Err(io::Error::other("expected a completion directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = rustix::process::geteuid().as_raw();
        if metadata.uid() != uid || metadata.mode() & 0o022 != 0 {
            return Err(io::Error::other(
                "completion directory must be owned by the user and writable only by its owner",
            ));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other(
                "refusing a completion directory reparse point",
            ));
        }
    }
    Ok(file)
}

fn prepare_directory(
    root: &Path,
    root_file: &fs::File,
    parent: &Path,
) -> io::Result<Vec<fs::File>> {
    let relative = parent.strip_prefix(root).map_err(io::Error::other)?;
    let mut handles = vec![root_file.try_clone()?];
    #[cfg(windows)]
    let mut path = root.to_owned();
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(io::Error::other("invalid completion directory"));
        };
        #[cfg(unix)]
        let child = {
            let directory = handles
                .last()
                .ok_or_else(|| io::Error::other("missing directory"))?;
            match mkdirat(directory, name, Mode::RWXU) {
                Err(rustix::io::Errno::EXIST) => (),
                result => result?,
            }
            let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC;
            verify_directory(fs::File::from(openat(
                directory,
                name,
                flags,
                Mode::empty(),
            )?))?
        };
        #[cfg(windows)]
        let child = {
            path.push(name);
            match fs::create_dir(&path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
                result => result?,
            }
            checked_directory(&path)?
        };
        handles.push(child);
    }
    Ok(handles)
}

#[cfg(unix)]
fn publish(directory: &fs::File, script: &Path, generated: &[u8]) -> io::Result<()> {
    use std::hash::{BuildHasher, RandomState};
    let name = script
        .file_name()
        .ok_or_else(|| io::Error::other("missing completion filename"))?;
    let temporary = format!(
        ".pysculpt-{:016x}.tmp",
        RandomState::new().hash_one(std::process::id())
    );
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
    let mut file = fs::File::from(openat(
        directory,
        temporary.as_str(),
        flags,
        Mode::RUSR | Mode::WUSR,
    )?);
    let result = file.write_all(generated).and_then(|()| {
        renameat(directory, temporary.as_str(), directory, name).map_err(Into::into)
    });
    if result.is_err() {
        let _ = unlinkat(directory, temporary.as_str(), AtFlags::empty());
    }
    result
}

#[cfg(windows)]
fn publish(_directory: &fs::File, script: &Path, generated: &[u8]) -> io::Result<()> {
    let parent = script
        .parent()
        .ok_or_else(|| io::Error::other("missing script directory"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(generated)?;
    temporary.persist(script).map_err(|error| error.error)?;
    Ok(())
}

fn open_rc(_directory: &fs::File, path: &Path, create: bool) -> io::Result<fs::File> {
    #[cfg(unix)]
    let file = {
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::other("missing startup filename"))?;
        let mut flags =
            OFlags::RDWR | OFlags::APPEND | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        if create {
            flags |= OFlags::CREATE | OFlags::EXCL;
        }
        fs::File::from(openat(_directory, name, flags, Mode::RUSR | Mode::WUSR)?)
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create_new(create)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?
    };
    let metadata = file.metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::other("refusing a startup file reparse point"));
        }
    }
    if !metadata.is_file() {
        return Err(io::Error::other("expected a regular startup file"));
    }
    Ok(file)
}

const MARKER: &str = "# >>> pysculpt completions >>>";

fn startup_block(file: &mut fs::File, snippet: &str) -> io::Result<Option<String>> {
    file.rewind()?;
    const LIMIT: u64 = 1024 * 1024;
    let mut reader = BufReader::new(file.take(LIMIT + 1));
    let mut line = String::new();
    let mut total = 0;
    let mut found = false;
    let mut separator = "";
    loop {
        line.clear();
        let count = reader.read_line(&mut line)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > LIMIT {
            return Err(io::Error::other(
                "startup file exceeds the 1 MiB size limit",
            ));
        }
        found |= line.lines().next() == Some(MARKER);
        separator = if line.ends_with('\n') { "" } else { "\n" };
    }
    if found {
        return Ok(None);
    }
    let block = format!("{separator}{MARKER}\n{snippet}\n# <<< pysculpt completions <<<\n");
    if total + block.len() as u64 > LIMIT {
        return Err(io::Error::other(
            "startup file update exceeds the 1 MiB size limit",
        ));
    }
    Ok(Some(block))
}

pub fn run(shell: Option<InstallShell>, yes: bool) -> io::Result<()> {
    let shell = match shell {
        Some(shell) => shell,
        None => detect_shell()?,
    };
    let home = home()?;
    let (root, script, rc, snippet) = match shell {
        InstallShell::Bash => (
            home.clone(),
            home.join(".local/share/pysculpt/completions/pysculpt.bash"),
            Some(home.join(".bashrc")),
            Some("source \"$HOME/.local/share/pysculpt/completions/pysculpt.bash\""),
        ),
        InstallShell::Zsh => (
            home.clone(),
            home.join(".local/share/pysculpt/completions/_pysculpt"),
            Some(home.join(".zshrc")),
            Some(
                "if ! typeset -f compdef >/dev/null; then\n  autoload -Uz compinit\n  compinit\nfi\nsource \"$HOME/.local/share/pysculpt/completions/_pysculpt\"",
            ),
        ),
        InstallShell::Fish => {
            let config = env::var_os("XDG_CONFIG_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            let root = if config.starts_with(&home) {
                home.clone()
            } else {
                config
                    .ancestors()
                    .find(|p| p.is_dir())
                    .ok_or_else(|| io::Error::other("XDG_CONFIG_HOME has no existing ancestor"))?
                    .to_owned()
            };
            (
                root,
                config.join("fish/completions/pysculpt.fish"),
                None,
                None,
            )
        }
    };
    reject_symlink(&script)?;
    let root_handle = checked_directory(&root)?;
    let mut startup = None;
    let mut update_rc = false;
    if let (Some(rc), Some(snippet)) = (&rc, snippet) {
        reject_symlink(rc)?;
        startup = match open_rc(&root_handle, rc, false) {
            Ok(file) => Some(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        update_rc = match startup.as_mut() {
            Some(file) => startup_block(file, snippet)?.is_some(),
            None => true,
        };
        if update_rc && !yes {
            write!(
                io::stdout().lock(),
                "Install completions in {} and update {}? [y/N] ",
                crate::reporter::printable(&script.to_string_lossy()),
                crate::reporter::printable(&rc.to_string_lossy())
            )?;
            io::stdout().flush()?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            if !matches!(answer.trim(), "y" | "Y" | "yes" | "YES") {
                writeln!(io::stdout().lock(), "Cancelled.")?;
                return Ok(());
            }
        }
    }
    let mut generated = Vec::new();
    let generator: Shell = shell.into();
    clap_complete::aot::generate(generator, &mut Cli::command(), "pysculpt", &mut generated);
    let parent = script
        .parent()
        .ok_or_else(|| io::Error::other("missing script directory"))?;
    let directories = prepare_directory(&root, &root_handle, parent)?;
    let directory = directories
        .last()
        .ok_or_else(|| io::Error::other("missing completion directory"))?;
    let pending = if let (Some(rc), Some(snippet)) = (&rc, snippet) {
        let mut file = match startup {
            Some(file) => file,
            None => match open_rc(&root_handle, rc, true) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    open_rc(&root_handle, rc, false)?
                }
                result => result?,
            },
        };
        file.try_lock()
            .map_err(|error| io::Error::other(format!("cannot lock startup file: {error}")))?;
        let block = startup_block(&mut file, snippet)?;
        if block.is_some() && !update_rc && !yes {
            return Err(io::Error::other(
                "startup file changed; retry to confirm the update",
            ));
        }
        Some((file, block))
    } else {
        None
    };
    publish(directory, &script, &generated)?;
    if let Some((mut file, Some(block))) = pending {
        file.write_all(block.as_bytes())?;
    }
    writeln!(
        io::stdout().lock(),
        "Installed completions in {}. Open a new shell to use them.",
        crate::reporter::printable(&script.to_string_lossy())
    )
}

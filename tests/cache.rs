#![cfg(any(target_os = "linux", target_os = "macos", windows))]

use std::{
    fs::{self, File, FileTimes},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime},
};

const OLD: SystemTime = SystemTime::UNIX_EPOCH;
const STALE_STAGING: &[u8] = b"stale cache staging file";
const SOURCE: &str =
    "\u{feff}class Étage:\r\n    def _β(self): pass\r\n    def α(self): pass\r\nimport os.path\r\n";

struct Project {
    _temp: tempfile::TempDir,
    root: PathBuf,
    cache: PathBuf,
}

impl Project {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let root = base.join("project");
        fs::create_dir(&root).unwrap();
        Self {
            _temp: temp,
            root,
            cache: base.join("cache"),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pysculpt"));
        command
            .current_dir(&self.root)
            .args(args)
            .arg("--cache-dir")
            .arg(&self.cache);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn entries(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.cache.join(".pysculpt-check-cache")) else {
            return Vec::new();
        };
        entries
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "entry"))
            .collect()
    }

    fn put(&self, name: &str, data: impl AsRef<[u8]>) {
        fs::write(self.root.join(name), data).unwrap();
    }
}

fn stamp(path: &Path) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(OLD))
        .unwrap();
}

fn stamped(path: &Path) -> bool {
    fs::metadata(path).unwrap().modified().unwrap() < OLD + Duration::from_secs(60)
}

fn same(a: &Output, b: &Output) {
    assert_eq!(a.status.code(), b.status.code());
    assert_eq!(a.stdout, b.stdout);
    assert_eq!(a.stderr, b.stderr);
}

fn assert_warm_hit(project: &Project, args: &[&str], cold: &Output, pending: &Path) {
    // Both cache backends remove a stale staging file when publishing a result.
    // A hit returns before parsing and publication, so it leaves the marker alone.
    fs::write(pending, STALE_STAGING).unwrap();
    same(cold, &project.run(args));
    assert_eq!(
        fs::read(pending).ok().as_deref(),
        Some(STALE_STAGING),
        "warm {args:?} must reuse the result without publishing it again"
    );
    fs::remove_file(pending).unwrap();
}

#[test]
fn warm_hits_reuse_unicode_results_across_reporters_and_keep_processing_errors() {
    let p = Project::new();
    p.put("file.py", SOURCE);
    p.put("broken.py", b"def broken(");
    p.put("encoding.py", b"\xff");
    let cold = p.run(&["check", "--color", "never"]);
    assert_eq!(cold.status.code(), Some(2));
    assert_eq!(p.entries().len(), 1);
    let entry = p.entries().pop().unwrap();
    stamp(&entry);
    for mode in [&[][..], &["-q"], &["--output-format", "json"]] {
        let mut args = vec!["check", "--color", "never"];
        args.extend_from_slice(mode);
        let cached = p.run(&args);
        args.push("--no-cache");
        same(&cached, &p.run(&args));
        assert!(stamped(&entry), "warm hits must leave the entry untouched");
    }
}

#[test]
fn cache_hits_survive_narrower_cli_targets() {
    let p = Project::new();
    fs::create_dir(p.root.join("pkg")).unwrap();
    fs::create_dir(p.root.join("other")).unwrap();
    p.put("pysculpt.toml", "[lint]\nselect = [\"PSC001\"]\n");
    p.put("pkg/a.py", SOURCE);
    p.put("other/c.py", "x = 1\n");

    let broad = ["check", ".", "-q"];
    let cold = p.run(&broad);
    assert_eq!(cold.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&cold.stdout).contains("PSC001"));
    same(&cold, &p.run(&["check", ".", "-q", "--no-cache"]));
    assert_eq!(p.entries().len(), 2);
    assert!(p.cache.join(".pysculpt-check-cache/clean.entry").is_file());
    let entry = p
        .entries()
        .into_iter()
        .find(|entry| entry.file_name().unwrap() != "clean.entry")
        .unwrap();
    stamp(&entry);
    let pending = p.cache.join(".pysculpt-check-cache/pending");

    assert_warm_hit(&p, &["check", "pkg/a.py", "-q"], &cold, &pending);
    assert_warm_hit(&p, &["check", "pkg", "-q"], &cold, &pending);
    assert_warm_hit(&p, &broad, &cold, &pending);
    assert!(
        stamped(&entry),
        "a.py must retain its cached violation entry"
    );
}

#[test]
fn bytes_and_file_paths_invalidate_independently_of_metadata() {
    let p = Project::new();
    p.put("file.py", SOURCE);
    let file = p.root.join("file.py");
    stamp(&file);
    assert_eq!(p.run(&["check"]).status.code(), Some(1));
    let entry = p.entries().pop().unwrap();
    stamp(&entry);
    p.put("file.py", SOURCE.replace("α", "δ"));
    stamp(&file);
    let modified = p.run(&["check", "-q"]);
    assert!(String::from_utf8_lossy(&modified.stdout).contains('δ'));
    assert!(p.entries().iter().any(|entry| !stamped(entry)));

    fs::create_dir(p.root.join("pkg")).unwrap();
    fs::rename(&file, p.root.join("pkg/file.py")).unwrap();
    let moved = p.run(&["check", "-q"]);
    assert!(
        String::from_utf8_lossy(&moved.stdout)
            .contains(&format!("pkg{}file.py", std::path::MAIN_SEPARATOR))
    );
    fs::rename(p.root.join("pkg/file.py"), p.root.join("renamed.py")).unwrap();
    let renamed = p.run(&["check", "-q"]);
    assert!(String::from_utf8_lossy(&renamed.stdout).contains("renamed.py"));
    p.put("new.py", "x = 0\n");
    fs::remove_file(p.root.join("renamed.py")).unwrap();
    let clean = p.run(&["check", "--output-format", "json"]);
    assert_eq!(clean.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(report["summary"]["checked_files"], 1);
}

#[test]
fn effective_rules_and_order_change_results() {
    let p = Project::new();
    p.put("file.py", SOURCE);
    let baseline = p.run(&["check", "-q"]);
    assert!(String::from_utf8_lossy(&baseline.stdout).contains("PSC001"));
    assert!(String::from_utf8_lossy(&baseline.stdout).contains("PSC002"));
    assert_eq!(baseline.status.code(), Some(1));
    let pending = p.cache.join(".pysculpt-check-cache/pending");

    let selected_args = ["check", "-q", "--select", "PSC001"];
    // With no entry for this configuration, the same writer probe must detect
    // publication. This calibrates the subsequent warm probe in this cache.
    fs::write(&pending, STALE_STAGING).unwrap();
    let selected = p.run(&selected_args);
    assert!(
        !pending.exists(),
        "cold --select PSC001 must publish a result"
    );
    assert!(!String::from_utf8_lossy(&selected.stdout).contains("PSC002"));
    same(
        &selected,
        &p.run(&["check", "-q", "--select", "PSC001", "--no-cache"]),
    );
    assert_eq!(
        selected.status.code(),
        Some(1),
        "--select PSC001: {selected:?}"
    );
    assert_eq!(
        std::str::from_utf8(&selected.stdout).unwrap(),
        "file.py\n  [Étage] PSC001\n  3:5 α (public methods) before _β (protected methods, 2)\n",
        "--select PSC001"
    );
    assert_warm_hit(&p, &selected_args, &selected, &pending);
    assert_warm_hit(&p, &["check", "-q"], &baseline, &pending);

    let defaults = Command::new(env!("CARGO_BIN_EXE_pysculpt"))
        .args(["init", "--stdout"])
        .output()
        .unwrap();
    let defaults = std::str::from_utf8(&defaults.stdout).unwrap();
    let (module, class) = defaults.split_once("[class]\norder = [\n").unwrap();
    let (groups, end) = class.split_once("]\n").unwrap();
    let groups = groups.lines().rev().collect::<Vec<_>>().join("\n");
    p.put(
        "pysculpt.toml",
        format!("{module}[class]\norder = [\n{groups}\n]\n{end}"),
    );
    let custom_args = ["check", "-q"];
    fs::write(&pending, STALE_STAGING).unwrap();
    let custom = p.run(&custom_args);
    assert!(
        !pending.exists(),
        "cold custom class order must publish a result"
    );
    assert!(!String::from_utf8_lossy(&custom.stdout).contains("PSC001"));
    same(&custom, &p.run(&["check", "-q", "--no-cache"]));
    assert_eq!(
        custom.status.code(),
        Some(1),
        "custom class order: {custom:?}"
    );
    assert_eq!(
        std::str::from_utf8(&custom.stdout).unwrap(),
        "file.py\n  [<module>] PSC002\n  4:1 os.path (imports) before Étage (classes, 1)\n",
        "custom class order"
    );
    assert_warm_hit(&p, &custom_args, &custom, &pending);
}

#[test]
fn disabled_corrupt_incompatible_unavailable_and_clean() {
    let p = Project::new();
    p.put("file.py", "x = 1\n");
    let expected = p.run(&["check", "--no-cache"]);
    assert!(!p.cache.exists());
    same(&expected, &p.run(&["check"]));
    let entry = p.entries().pop().unwrap();
    let original = fs::read(&entry).unwrap();
    for index in [7, 8, 40, original.len() - 1] {
        let mut corrupt = original.clone();
        corrupt[index] ^= 1;
        fs::write(&entry, corrupt).unwrap();
        same(&expected, &p.run(&["check"]));
        assert_eq!(fs::read(&entry).unwrap(), original);
    }
    fs::write(&entry, vec![0; 32_769]).unwrap();
    same(&expected, &p.run(&["check"]));
    assert_eq!(fs::read(&entry).unwrap(), original);
    stamp(&entry);
    same(&expected, &p.run(&["check", "--no-cache"]));
    assert!(stamped(&entry));
    fs::write(p.cache.join("keep.txt"), "unrelated").unwrap();
    fs::write(entry.with_file_name("other.txt"), "unrelated").unwrap();
    assert!(p.run(&["clean"]).status.success());
    assert!(p.entries().is_empty());
    assert!(p.cache.join("keep.txt").is_file());
    assert!(entry.with_file_name("other.txt").is_file());
    fs::remove_dir_all(&p.cache).unwrap();
    fs::write(&p.cache, "not a directory").unwrap();
    same(&expected, &p.run(&["check"]));
    assert_eq!(fs::read_to_string(&p.cache).unwrap(), "not a directory");
}

#[test]
fn concurrent_publish_preserves_reports() {
    let p = Project::new();
    p.put("file.py", SOURCE);
    let expected = p.run(&["check", "--no-cache", "-q"]);
    let children: Vec<_> = (0..4)
        .map(|_| {
            p.command(&["check", "-q"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        same(&expected, &child.wait_with_output().unwrap());
    }
    assert_eq!(p.entries().len(), 1);
    let entry = p.entries().pop().unwrap();
    stamp(&entry);
    same(&expected, &p.run(&["check", "-q"]));
    assert!(stamped(&entry));
}

#[cfg(unix)]
#[test]
fn cache_permissions_and_links_cannot_redirect_reads_or_writes() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let p = Project::new();
    p.put("file.py", SOURCE);
    let expected = p.run(&["check", "--no-cache", "-q"]);
    let unrelated = p.root.join("unrelated");
    fs::create_dir(&unrelated).unwrap();
    symlink(&unrelated, &p.cache).unwrap();
    same(&expected, &p.run(&["check", "-q"]));
    assert_eq!(fs::read_dir(&unrelated).unwrap().count(), 0);
    fs::remove_file(&p.cache).unwrap();
    same(&expected, &p.run(&["check", "-q"]));
    let entry = p.entries().pop().unwrap();
    let namespace = entry.parent().unwrap();
    fs::remove_file(&entry).unwrap();
    fs::set_permissions(namespace, fs::Permissions::from_mode(0o500)).unwrap();
    same(&expected, &p.run(&["check", "-q"]));
    assert!(p.entries().is_empty());
    fs::set_permissions(namespace, fs::Permissions::from_mode(0o700)).unwrap();
    let target = unrelated.join("data");
    fs::write(&target, b"sentinel").unwrap();
    symlink(&target, &entry).unwrap();
    same(&expected, &p.run(&["check", "-q"]));
    assert_eq!(fs::read(&target).unwrap(), b"sentinel");
    assert!(!fs::symlink_metadata(&entry).unwrap().is_symlink());
}

#[test]
fn default_cache_is_outside_the_project_and_clean_targets_its_namespace() {
    let p = Project::new();
    p.put("file.py", SOURCE);
    let home = p.cache.with_file_name("home");
    fs::create_dir(&home).unwrap();
    let default = if cfg!(target_os = "macos") {
        home.join("Library/Caches/pysculpt")
    } else if cfg!(target_os = "linux") {
        home.join("xdg/pysculpt")
    } else {
        home.join("pysculpt/cache")
    };
    let run = |arg| {
        Command::new(env!("CARGO_BIN_EXE_pysculpt"))
            .current_dir(&p.root)
            .env("HOME", &home)
            .env("XDG_CACHE_HOME", home.join("xdg"))
            .env("LOCALAPPDATA", &home)
            .arg(arg)
            .output()
            .unwrap()
    };
    let foreign = default.join(".pysculpt-check-cache");
    fs::create_dir_all(&foreign).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&foreign, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let foreign_file = foreign.join("0000.entry");
    fs::write(&foreign_file, b"user data").unwrap();
    assert_eq!(run("check").status.code(), Some(1));
    assert!(run("clean").status.success());
    assert_eq!(fs::read(&foreign_file).unwrap(), b"user data");
    fs::remove_dir_all(&foreign).unwrap();

    assert_eq!(run("check").status.code(), Some(1));
    assert_eq!(fs::read_dir(&p.root).unwrap().count(), 1);
    let count_entries = || {
        fs::read_dir(&foreign)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "entry")
            })
            .count()
    };
    assert_eq!(count_entries(), 1);
    assert!(run("clean").status.success());
    assert_eq!(count_entries(), 0);
}

#[test]
fn suppression_changes_refresh_cached_results_and_restore_visible_diagnostics() {
    let p = Project::new();
    let inline = SOURCE.replace("def α(self): pass", "def α(self): pass  # pysculpt: noqa");
    let header = SOURCE.replacen('\u{feff}', "\u{feff}# pysculpt: noqa: PSC002\r\n", 1);
    let per_file = "[lint.per-file-ignores]\n\"file.py\" = [\"PSC001\", \"PSC002\"]\n";
    let args = ["check", "file.py", "--output-format", "json"];
    for (source, config, expected) in [
        (SOURCE, "", &["PSC001", "PSC002"][..]),
        (&inline, "", &["PSC002"]),
        (&header, "", &["PSC001"]),
        (SOURCE, "", &["PSC001", "PSC002"]),
        (SOURCE, per_file, &[]),
        (SOURCE, "", &["PSC001", "PSC002"]),
    ] {
        p.put("file.py", source);
        p.put("pysculpt.toml", config);
        let cached = p.run(&args);
        let mut uncached_args = args.to_vec();
        uncached_args.push("--no-cache");
        same(&cached, &p.run(&uncached_args));
        same(&cached, &p.run(&args));
        assert_eq!(cached.status.code(), Some(i32::from(!expected.is_empty())));
        let report: serde_json::Value = serde_json::from_slice(&cached.stdout).unwrap();
        assert_eq!(report["summary"]["violation_count"], expected.len());
        assert_eq!(report["summary"]["checked_files"], 1);
        assert_eq!(
            report["violations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|record| record["rule_id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected,
        );
    }
    let selected = p.run(&["check", "file.py", "--select", "PSC002", "-q"]);
    assert_eq!(selected.status.code(), Some(1));
    let out = String::from_utf8_lossy(&selected.stdout);
    assert!(out.contains("PSC002") && !out.contains("PSC001"));
    same(
        &selected,
        &p.run(&["check", "file.py", "--select", "PSC002", "-q"]),
    );
}

use std::{
    fs,
    path::{MAIN_SEPARATOR_STR, Path},
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

struct Project(TempDir);

impl Project {
    fn new() -> Self {
        Self(tempdir().unwrap())
    }

    fn root(&self) -> &Path {
        self.0.path()
    }

    fn put(&self, path: &str, data: impl AsRef<[u8]>) {
        let path = self.root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn output(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pysculpt"))
            .current_dir(self.root())
            .args(args)
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str], code: i32) -> (String, String) {
        let output = self.output(args);
        let out = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}\n{out}\n{err}");
        (out, err)
    }
}

#[test]
fn command_surface() {
    let p = Project::new();
    assert!(p.run(&["--help"], 0).0.contains("check"));
    assert_eq!(
        p.run(&["--version"], 0).0.trim(),
        concat!("pysculpt ", env!("CARGO_PKG_VERSION"))
    );
    assert!(
        p.run(&["check", "--help"], 0)
            .0
            .contains("current directory")
    );
    for args in [
        &["unknown"][..],
        &["check", "--select"],
        &["check", "--color", "pink"],
        &["check", "--color"],
    ] {
        assert!(!p.run(args, 2).1.is_empty());
    }
}

#[test]
fn empty_discovery_and_invalid_inputs_are_distinct() {
    let p = Project::new();
    p.put("stub.pyi", "bad syntax!");
    assert_eq!(
        p.run(&["check"], 0),
        ("No Python files found.\n".into(), String::new())
    );
    let (out, err) = p.run(&["check", "stub.pyi", "missing.py"], 2);
    assert_eq!(out, "Checked 0 Python files.\n2 processing errors.\n");
    assert!(err.contains("missing.py: Discovery error:"));
    assert!(err.contains("stub.pyi: Discovery error: Expected"));
}

#[test]
fn malformed_lazy_import_reports_parse_error_without_partial_order_diagnostics() {
    let project = Project::new();
    let source = "def run(): pass\nimport math\nlazy import\n";
    project.put("broken.py", source);
    project.put("audit.toml", "");
    let Err(pysculpt::ProcessingError::Syntax { message, range }) =
        pysculpt::analyze("broken.py", source.as_bytes())
    else {
        panic!("expected a syntax error");
    };
    let newline = source.len() - 1;
    assert_eq!(range, newline..source.len());
    let (out, err) = project.run(
        &[
            "check",
            "broken.py",
            "--config",
            "audit.toml",
            "--select",
            "PSC001,PSC002",
            "--no-cache",
            "--output-format",
            "json",
        ],
        2,
    );
    assert!(err.is_empty());
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "schema_version": 1,
            "summary": {
                "discovered_files": 1,
                "checked_files": 0,
                "failed_files": 1,
                "violation_count": 0,
                "error_count": 1
            },
            "violations": [],
            "errors": [{
                "kind": "parse",
                "message": message,
                "path": "broken.py",
                "range": { "start": newline, "end": source.len() },
                "line": 3,
                "column": 12
            }]
        })
    );
}

#[test]
fn lazy_future_import_reports_processing_error_before_structural_analysis() {
    let project = Project::new();
    // Both rules would find conflicts if classification were allowed to run.
    let prefix =
        "# café\r\nclass C:\r\n    def run(self): pass\r\n    value = 1\r\nimport math\r\n";
    let statement = "lazy from __future__ import annotations";
    project.put("broken.py", format!("{prefix}{statement}\r\n"));
    project.put("audit.toml", "");
    let message = "lazy from __future__ import is not allowed";
    for ignore_rules in [false, true] {
        let mut args = vec![
            "check",
            "broken.py",
            "--config",
            "audit.toml",
            "--select",
            "PSC001,PSC002",
            "--no-cache",
            "--output-format",
            "json",
        ];
        if ignore_rules {
            args.extend(["--ignore", "PSC001,PSC002"]);
        }
        let (out, err) = project.run(&args, 2);
        assert!(err.is_empty(), "{err}");
        let json: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "schema_version": 1,
                "summary": {
                    "discovered_files": 1, "checked_files": 0, "failed_files": 1,
                    "violation_count": 0, "error_count": 1
                },
                "violations": [],
                "errors": [{
                    "kind": "parse", "message": message, "path": "broken.py",
                    "range": {"start": prefix.len(), "end": prefix.len() + statement.len()},
                    "line": 6, "column": 1
                }]
            })
        );
    }
    let (out, err) = project.run(
        &[
            "check",
            "broken.py",
            "--config",
            "audit.toml",
            "--no-cache",
            "--quiet",
        ],
        2,
    );
    assert!(out.is_empty());
    assert_eq!(
        err,
        format!("broken.py:6:1: Parse error: {message}; structural checks skipped for this file\n")
    );
}

#[test]
fn package_discovery_includes_init_and_matches_explicit_file_checks() {
    use serde_json::{Value, json};

    fn check_args(path: &str) -> [&str; 9] {
        [
            "check",
            path,
            "--config",
            "audit.toml",
            "--select",
            "PSC001,PSC002",
            "--no-cache",
            "--output-format",
            "json",
        ]
    }

    let project = Project::new();
    project.put("audit.toml", "");
    let files = [
        (
            "mod04_pkg/__init__.py",
            include_str!("fixtures/module_regression/mod04_pkg/__init__.py"),
        ),
        (
            "mod04_pkg/models.py",
            include_str!("fixtures/module_regression/mod04_pkg/models.py"),
        ),
        (
            "mod04_pkg/repository.py",
            include_str!("fixtures/module_regression/mod04_pkg/repository.py"),
        ),
    ];
    for (path, source) in files {
        project.put(path, source);
    }
    for (path, count) in std::iter::once(("mod04_pkg", 3)).chain(files.map(|(path, _)| (path, 1))) {
        let (out, err) = project.run(&check_args(path), 0);
        assert!(err.is_empty());
        let report: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            report,
            json!({
                "schema_version": 1,
                "summary": {
                    "discovered_files": count,
                    "checked_files": count,
                    "failed_files": 0,
                    "violation_count": 0,
                    "error_count": 0
                },
                "violations": [],
                "errors": []
            })
        );
    }

    for (path, source) in files {
        project.put(&format!("src/{path}"), source);
    }
    let init = "src/mod04_pkg/__init__.py";
    project.put(init, "def run(): pass\nVALUE = 1\n");
    let expected_path = init.replace('/', MAIN_SEPARATOR_STR);
    let mut recursive_violations = None;
    for (path, count, violations, code) in [
        ("src", 3, 1, 1),
        (init, 1, 1, 1),
        ("src/mod04_pkg/models.py", 1, 0, 0),
        ("src/mod04_pkg/repository.py", 1, 0, 0),
    ] {
        let output = project.output(&check_args(path));
        assert!(output.stderr.is_empty(), "{path}: {output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["schema_version"], 1, "{path}");
        assert_eq!(report["summary"]["discovered_files"], count, "{path}");
        assert_eq!(report["summary"]["checked_files"], count, "{path}");
        assert_eq!(report["summary"]["failed_files"], 0, "{path}");
        assert_eq!(report["summary"]["error_count"], 0, "{path}");
        assert_eq!(report["errors"], json!([]), "{path}");
        let actual = report["violations"].as_array().unwrap();
        assert_eq!(
            actual.len(),
            violations,
            "{path}: expected the PSC002 diagnostic in {expected_path} when checking the initializer"
        );
        assert_eq!(report["summary"]["violation_count"], violations, "{path}");
        if let [violation] = actual.as_slice() {
            assert_eq!(violation["path"], expected_path);
            assert_eq!(violation["rule_id"], "PSC002");
            assert_eq!(violation["rule_name"], "module-member-order");
            assert_eq!(violation.get("scope"), Some(&Value::Null));
            assert_eq!(
                violation["preceding"],
                json!({
                    "name": "run", "category": "public-functions",
                    "range": { "start": 0, "end": 7 }, "line": 1, "column": 1
                })
            );
            assert_eq!(
                violation["element"],
                json!({
                    "name": "VALUE", "category": "constants",
                    "range": { "start": 16, "end": 21 }, "line": 2, "column": 1
                })
            );
            if let Some(recursive) = &recursive_violations {
                assert_eq!(actual, recursive, "{path}");
            } else {
                recursive_violations = Some(actual.clone());
            }
        }
        assert_eq!(output.status.code(), Some(code), "{path}: {output:?}");
    }
}

#[test]
fn recursive_discovery_and_explicit_overrides() {
    let p = Project::new();
    p.put(".gitignore", "excluded/\n*.local.py\n");
    p.put("pkg/.gitignore", "nested.py\n!keep.local.py\n");
    p.put("pkg/.ignore", "tool.py\n");
    for name in [
        "excluded/file.py",
        "pkg/nested.py",
        "pkg/tool.py",
        "pkg/x.local.py",
        ".hidden/x.py",
        ".hidden.py",
        ".git/x.py",
        ".venv/x.py",
        "venv/x.py",
        "__pycache__/x.py",
        ".ruff_cache/x.py",
        ".mypy_cache/x.py",
        ".pytest_cache/x.py",
        "node_modules/x.py",
        "custom-env/x.py",
        "stub.pyi",
    ] {
        p.put(name, "bad syntax!");
    }
    p.put("custom-env/pyvenv.cfg", "");
    for name in [
        "pkg/deeper/valid.py",
        "pkg/keep.local.py",
        "migrations/001.py",
        "generated/model.py",
    ] {
        p.put(name, "pass\n");
    }
    assert_eq!(
        p.run(&["check"], 0).0,
        "Checked 4 Python files.\nAll checks passed!\n"
    );
    let (out, err) = p.run(&["check", "excluded/file.py", "venv/x.py", ".hidden.py"], 2);
    assert!(out.contains("Failed to process 3 files."));
    assert_eq!(err.matches("Parse error").count(), 3);
}

const CLASS: &str = "class Service:\n    def _validate(self): pass\n    def pay(self): pass\n";
const MODULE: &str = "from enum import Enum\nclass Order: pass\nclass Status(Enum): pass\n";

const QUIET_CLASS: &str = "bad.py\n  [Service] PSC001\n  3:5 pay (public methods) before _validate (protected methods, 2)\n";

#[test]
fn quiet_flags_and_explicit_text_emit_compact_diagnostics() {
    let p = Project::new();
    p.put("bad.py", CLASS);
    for args in [
        &["check", "--quiet"][..],
        &["check", "-q"],
        &["check", "--quiet", "--output-format", "text"],
    ] {
        assert_eq!(
            p.run(args, 1),
            (QUIET_CLASS.into(), String::new()),
            "{args:?}"
        );
    }
}

#[test]
fn check_help_documents_quiet_flag() {
    let p = Project::new();
    let (help, _) = p.run(&["check", "--help"], 0);
    assert!(help.contains("-q, --quiet"));
    assert!(help.contains("Print compact diagnostics grouped by file and scope."));
}

#[test]
fn completions_include_quiet_flag_for_supported_shells() {
    let p = Project::new();
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let (script, err) = p.run(&["completions", shell], 0);
        let block = |start, end| {
            script
                .split_once(start)
                .and_then(|(_, tail)| tail.split_once(end))
                .map_or("", |(body, _)| body)
        };
        let registered = match shell {
            "bash" => block("pysculpt__subcmd__check)", ";;")
                .lines()
                .filter_map(|line| line.trim().strip_prefix("opts=\"")?.strip_suffix('"'))
                .any(|options| options.split_whitespace().any(|option| option == "--quiet")),
            "zsh" => block("(check)\n_arguments ", ";;").lines().any(|line| {
                line.trim_start().starts_with("'--quiet[") && line.trim_end().ends_with("]' \\")
            }),
            "fish" => script.lines().any(|line| {
                line.starts_with(
                    "complete -c pysculpt -n \"__fish_pysculpt_using_subcommand check\" -s q -l quiet -d ",
                )
            }),
            "powershell" => block("'pysculpt;check' {", "\n        }").lines().any(|line| {
                line.trim_start().starts_with(
                    "[CompletionResult]::new('--quiet', '--quiet', [CompletionResultType]::ParameterName, ",
                )
            }),
            "elvish" => block("&'pysculpt;check'= {", "}").lines().any(|line| {
                line.trim_start().starts_with("cand --quiet '")
            }),
            _ => unreachable!(),
        };
        assert!(registered, "{shell}: --quiet must be registered for check");
        assert!(err.is_empty(), "{shell}: {err}");
    }
}

#[test]
fn quiet_success_has_no_output_for_empty_or_clean_projects() {
    let p = Project::new();
    assert_eq!(p.run(&["check", "-q"], 0), (String::new(), String::new()));
    p.put("clean.py", "pass\n");
    assert_eq!(p.run(&["check", "-q"], 0), (String::new(), String::new()));
}

#[test]
fn quiet_groups_in_file_and_source_order_without_excerpts_or_summaries() {
    let p = Project::new();
    p.put(
        "a.py",
        concat!(
            "from enum import Enum\n",
            "class Outer:\n",
            "    def _base(self): pass\n",
            "    def start(self): pass\n",
            "    def stop(self): pass\n",
            "    class Config:\n",
            "        def _prepare(self): pass\n",
            "        def load(self): pass\n",
            "    class Status(Enum):\n",
            "        def ready(self): pass\n",
            "        ON = 1\n",
            "    def finish(self): pass\n",
            "class Mode(Enum): pass\n",
            "class Other:\n",
            "    def _setup(self): pass\n",
            "    def run(self): pass\n",
            "import os\n",
        ),
    );
    p.put("clean.py", "pass\n");
    p.put(
        "雪.py",
        "class Café:\n    def _préparer(self): pass\n    def vérifier(self): pass\n",
    );

    let (compact, err) = p.run(&["check", "雪.py", ".", "--quiet", "--color", "never"], 1);
    let expected = concat!(
        "a.py\n",
        "  [Outer] PSC001\n",
        "  4:5 start (public methods) before _base (protected methods, 3)\n",
        "  5:5 stop (public methods) before _base (protected methods, 3)\n",
        "  6:5 Config (nested classes) before _base (protected methods, 3)\n",
        "  [Outer.Config] PSC001\n",
        "  8:9 load (public methods) before _prepare (protected methods, 7)\n",
        "  [Outer] PSC001\n",
        "  9:5 Status (nested classes) before _base (protected methods, 3)\n",
        "  [Outer.Status] PSC001\n",
        "  11:9 ON (enum members) before ready (public methods, 10)\n",
        "  [Outer] PSC001\n",
        "  12:5 finish (public methods) before _base (protected methods, 3)\n",
        "  [<module>] PSC002\n",
        "  13:1 Mode (enums) before Outer (classes, 2)\n",
        "  [Other] PSC001\n",
        "  16:5 run (public methods) before _setup (protected methods, 15)\n",
        "  [<module>] PSC002\n",
        "  17:1 os (imports) before Outer (classes, 2)\n",
        "雪.py\n",
        "  [Café] PSC001\n",
        "  3:5 vérifier (public methods) before _préparer (protected methods, 2)\n",
    );
    assert_eq!(compact, expected);
    assert!(err.is_empty());

    let (text, err) = p.run(&["check", "--color", "never"], 1);
    assert!(err.is_empty());
    assert!(text.contains("  |     def start(self): pass\n  |     ^^^^^^^^^\n"));
    assert!(text.ends_with("Checked 3 Python files.\nFound 11 violations.\n"));
    let (json, err) = p.run(&["check", "--output-format", "json"], 1);
    assert!(err.is_empty());
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["summary"]["violation_count"], 11);
    assert_eq!(json["errors"], serde_json::json!([]));
    let mut previous = None;
    let mut expected_compact = String::new();
    let mut expected_text_lines = Vec::new();
    for violation in json["violations"].as_array().unwrap() {
        use std::fmt::Write as _;
        let path = violation["path"].as_str().unwrap();
        let scope = violation["scope"].as_str();
        let rule = violation["rule_id"].as_str().unwrap();
        let name = |role: &str| violation[role]["name"].as_str().unwrap();
        let category = |role: &str| {
            violation[role]["category"]
                .as_str()
                .unwrap()
                .replace('-', " ")
        };
        let line = violation["element"]["line"].as_u64().unwrap();
        let column = violation["element"]["column"].as_u64().unwrap();
        let preceding = violation["preceding"]["line"].as_u64().unwrap();
        if previous.is_none_or(|(last, _, _)| last != path) {
            writeln!(expected_compact, "{path}").unwrap();
        }
        if previous != Some((path, scope, rule)) {
            writeln!(
                expected_compact,
                "  [{}] {rule}",
                scope.unwrap_or("<module>")
            )
            .unwrap();
        }
        previous = Some((path, scope, rule));
        writeln!(
            expected_compact,
            "  {line}:{column} {} ({}) before {} ({}, {preceding})",
            name("element"),
            category("element"),
            name("preceding"),
            category("preceding"),
        )
        .unwrap();

        let message = violation["message"].as_str().unwrap();
        let scope = scope.map_or_else(String::new, |scope| format!(" [{scope}]"));
        expected_text_lines.push(format!("{path}:{line}:{column}: {rule} {message}{scope}"));
    }
    assert_eq!(compact, expected_compact);
    assert_eq!(
        text.lines()
            .filter(|line| line.contains(": PSC00"))
            .collect::<Vec<_>>(),
        expected_text_lines,
    );
}

#[test]
fn quiet_and_json_conflict_before_loading_config() {
    let p = Project::new();
    p.put("pysculpt.toml", "[invalid");
    for flag in ["--quiet", "-q"] {
        let (out, err) = p.run(&["check", "--output-format=json", flag], 2);
        assert!(out.is_empty());
        assert!(err.contains("--quiet cannot be used with --output-format json"));
    }
}

#[test]
fn quiet_respects_rule_selection_and_custom_order() {
    let p = config_project();
    p.put("pysculpt.toml", CLASS_CONFIG);
    let (out, err) = p.run(&["check", "-q", "--select", "PSC002"], 1);
    assert_eq!(
        out,
        "case.py\n  [<module>] PSC002\n  2:1 Service (classes) before run (public functions, 1)\n"
    );
    assert!(err.is_empty());
    assert_eq!(
        p.run(&["check", "--quiet", "--select", "PSC001"], 0),
        (String::new(), String::new())
    );
}

#[cfg(unix)]
#[test]
fn quiet_escapes_control_characters_in_paths_and_declarations() {
    let p = Project::new();
    p.put(
        "bad\n\x1b.py",
        "if\t__name__ == '__main__': pass\nimport os\n",
    );
    let (out, err) = p.run(&["check", "-q"], 1);
    assert_eq!(
        out,
        "bad\\n\\u{1b}.py\n  [<module>] PSC002\n  2:1 os (imports) before if\\t__name__ == '__main__' (main guard, 1)\n"
    );
    assert!(err.is_empty());
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn quiet_auto_color_honors_no_color_on_a_terminal() {
    use std::{io::Read, os::fd::FromRawFd, ptr};

    let p = Project::new();
    p.put("bad.py", CLASS);
    for (mode, no_color, colored) in [
        ("auto", None, true),
        ("auto", Some("1"), false),
        ("always", Some("1"), true),
        ("never", None, false),
    ] {
        let (mut master, mut slave) = (-1, -1);
        // SAFETY: The output pointers are writable and the optional arguments are null.
        let result = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        assert_eq!(result, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: openpty succeeded and returned two distinct owned descriptors.
        let (mut master, slave) =
            unsafe { (fs::File::from_raw_fd(master), fs::File::from_raw_fd(slave)) };
        let mut command = Command::new(env!("CARGO_BIN_EXE_pysculpt"));
        command
            .current_dir(p.root())
            .args(["check", "--quiet", "--color", mode])
            .env("TERM", "xterm")
            .stdout(slave);
        if let Some(value) = no_color {
            command.env("NO_COLOR", value);
        } else {
            command.env_remove("NO_COLOR");
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty());
        // Keep the slave alive while draining: macOS discards unread output on close.
        let flags = rustix::fs::fcntl_getfl(&master).unwrap();
        rustix::fs::fcntl_setfl(&master, flags | rustix::fs::OFlags::NONBLOCK).unwrap();
        let mut stdout = Vec::new();
        if let Err(error) = master.read_to_end(&mut stdout) {
            assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
        }
        drop(command);
        let stdout = String::from_utf8(stdout).unwrap();
        assert!(stdout.contains("PSC001"));
        assert_eq!(stdout.contains("\x1b[1;31mPSC001\x1b[0m"), colored);
    }
}

#[test]
fn quiet_preserves_stderr_for_configuration_and_processing_errors() {
    let p = Project::new();
    let (out, err) = p.run(&["check", "missing.py", "--quiet"], 2);
    assert!(out.is_empty());
    assert!(err.starts_with("missing.py: Discovery error:"));

    p.put("syntax.py", "if !\n");
    let (out, err) = p.run(&["check", "syntax.py", "--quiet"], 2);
    assert!(out.is_empty());
    assert!(err.starts_with("syntax.py:1:4: Parse error:"));

    p.put("invalid.toml", "[invalid");
    let args = ["check", "--config", "invalid.toml"];
    let (_, default_err) = p.run(&args, 2);
    let (out, err) = p.run(&[&args[..], &["--quiet"]].concat(), 2);
    assert!(out.is_empty());
    assert!(err.contains("invalid.toml"));
    assert_eq!(err, default_err);

    p.put("bad.py", CLASS);
    p.put("encoding.py", "# coding: latin-1\n");
    fs::File::create(p.root().join("oversized.py"))
        .unwrap()
        .set_len(pysculpt::MAX_SOURCE_BYTES as u64 + 1)
        .unwrap();
    for mode in ["auto", "always", "never"] {
        let (_, default_err) = p.run(&["check", ".", "missing.py", "--color", mode], 2);
        let (out, err) = p.run(&["check", ".", "missing.py", "--color", mode, "--quiet"], 2);
        let expected = if mode == "always" {
            QUIET_CLASS.replace("PSC001", "\x1b[1;31mPSC001\x1b[0m")
        } else {
            QUIET_CLASS.into()
        };
        assert_eq!(out, expected);
        assert_eq!(err, default_err);
        assert_eq!(err.lines().count(), 4);
        for kind in [
            "Encoding error",
            "Discovery error",
            "File error",
            "Parse error",
        ] {
            assert!(err.contains(kind), "{err}");
        }
        assert_eq!(err.contains("\x1b["), mode == "always");
    }
}

#[test]
fn paths_are_normalized_deduplicated_and_sorted() {
    let p = Project::new();
    let first = "a src/заказ.py";
    p.put(first, CLASS);
    p.put("z/sub/model.py", MODULE);
    let absolute = p.root().join(first);
    let a = p.run(
        &["check", "z", absolute.to_str().unwrap(), "a src", "./a src"],
        1,
    );
    let b = p.run(&["check", first, "z/sub/model.py"], 1);
    assert_eq!(a, b);
    let (out, err) = a;
    assert!(err.is_empty());
    let first_path = Path::new("a src").join("заказ.py");
    assert!(out.starts_with(&format!("{}:3:5: PSC001", first_path.display())));
    assert!(out.contains(
        "'pay' (public methods) must precede '_validate' (protected methods, line 2) [Service]"
    ));
    assert!(out.contains("  |     def pay(self): pass\n  |     ^^^^^^^"));
    assert!(out.contains("PSC002 'Status' (enums) must precede 'Order' (classes, line 2)"));
    assert!(out.ends_with("Checked 2 Python files.\nFound 2 violations.\n"));
}

#[test]
fn nested_decorated_multiline_declarations_use_keyword_locations() {
    let p = Project::new();
    p.put("nested.py", "\u{feff}class Outer:\r\n\tclass Config:\r\n\t\tdef _earlier(self): pass\r\n\t\tpass\r\n\t\t@wrapper\r\n\t\tasync def vérifier(\r\n\t\t\tself): pass\r\nclass Later: pass\r\nimport os\r\n");
    let (out, _) = p.run(&["check", "nested.py"], 1);
    assert!(out.starts_with("nested.py:6:3: PSC001 'vérifier'"));
    assert!(out.contains("[Outer.Config]\n  | \t\tasync def vérifier(\n"));
    assert!(out.contains("nested.py:9:1: PSC002"));
    assert!(!out.contains('\r'));
}

#[test]
fn first_line_unicode_column_excludes_bom_and_counts_scalars() {
    let p = Project::new();
    p.put("columns.py", "\u{feff}É = '雪'; import os\r\n");
    let (out, _) = p.run(&["check", "columns.py"], 1);
    assert!(out.starts_with("columns.py:1:10: PSC002 'os'"));
    assert!(out.contains("  | É = '雪'; import os\n"));
    assert!(!out.contains('^'));
}

#[test]
fn errors_take_precedence_and_all_source_bytes_survive() {
    let p = Project::new();
    let files: &[(&str, &[u8])] = &[
        ("a.py", b"pass\n"),
        ("b.py", CLASS.as_bytes()),
        ("c.py", b"def f(): pass\nclass Order: pass\nif !\n"),
        ("d.py", b"# coding: latin-1\n"),
        ("e.py", b"\xff"),
        ("f.py", b"\xef\xbb\xbfpass\r\n"),
    ];
    for &(path, bytes) in files {
        p.put(path, bytes);
    }
    let (out, err) = p.run(&["check", ".", "missing"], 2);
    assert!(out.ends_with("Checked 3 of 6 Python files.\nFound 1 violation.\nFailed to process 3 files.\n4 processing errors.\n"));
    assert_eq!(err.lines().count(), 4);
    for (line, expected) in err.lines().zip([
        "c.py:3:",
        "d.py: Encoding error: Unsupported",
        "e.py: Encoding error:",
        "missing: Discovery error:",
    ]) {
        assert!(line.starts_with(expected), "{line}");
    }
    assert!(!err.contains("PSC"));
    for &(path, bytes) in files {
        assert_eq!(fs::read(p.root().join(path)).unwrap(), bytes);
    }
    assert_eq!(fs::read_dir(p.root()).unwrap().count(), files.len());
}

#[test]
fn color_overrides_apply_to_both_streams() {
    let p = Project::new();
    p.put("bad.py", CLASS);
    for mode in ["auto", "always", "never"] {
        let (out, err) = p.run(&["check", ".", "missing", "--color", mode], 2);
        for stream in [out, err] {
            assert_eq!(stream.contains("\x1b["), mode == "always");
        }
    }
}

#[cfg(unix)]
#[test]
fn symlink_cycles_external_targets_and_hard_links() {
    use std::os::unix::fs::symlink;
    let p = Project::new();
    let outside = Project::new();
    outside.put("other.py", CLASS);
    p.put("src/item.py", CLASS);
    fs::hard_link(p.root().join("src/item.py"), p.root().join("a.py")).unwrap();
    symlink("src/item.py", p.root().join("alias.py")).unwrap();
    symlink("..", p.root().join("src/cycle")).unwrap();
    symlink(outside.root(), p.root().join("external")).unwrap();
    symlink(outside.root().join("other.py"), p.root().join("other.py")).unwrap();
    let (out, _) = p.run(&["check", ".", "alias.py"], 1);
    assert!(out.starts_with("a.py:3:5"));
    assert!(out.contains("Checked 1 Python file."));
    assert!(p.run(&["check", "other.py"], 1).0.contains("other.py:3:5"));
    assert!(
        p.run(&["check", "external/"], 2)
            .1
            .contains("directory symlinks")
    );
}

#[cfg(unix)]
#[test]
fn unreadable_inputs_report_errors_when_permissions_are_enforced() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new();
    p.put("denied.py", CLASS);
    p.put("closed/x.py", CLASS);
    for (name, original) in [("denied.py", 0o600), ("closed", 0o700)] {
        let path = p.root().join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let denied = if name == "closed" {
            fs::read_dir(&path).is_err()
        } else {
            fs::File::open(&path).is_err()
        };
        if denied {
            let (_, err) = p.run(&["check", name], 2);
            assert!(err.contains(if name == "closed" {
                "Discovery error"
            } else {
                "Read error"
            }));
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(original)).unwrap();
    }
}

#[test]
fn cr_diagnostics_show_one_physical_line_and_unicode_columns() {
    let p = Project::new();
    let source =
        "\u{feff}# heading\rpass\r# coding: latin-1\r\nÉ = '雪'; from pkg import (\r    a, b\r)\n";
    p.put("mixed.py", source);
    let (out, err) = p.run(&["check"], 1);
    assert!(err.is_empty());
    assert!(out.starts_with(
        "mixed.py:4:10: PSC002 'from pkg import (' (imports) must precede 'É' (constants, line 4)\n"
    ));
    assert!(out.contains("  | É = '雪'; from pkg import (\n"));
    assert_eq!(
        fs::read(p.root().join("mixed.py")).unwrap(),
        source.as_bytes()
    );

    p.put("syntax.py", "pass\rif !\r");
    let (out, err) = p.run(&["check", "syntax.py"], 2);
    assert!(out.contains("Checked 0 of 1 Python files."));
    assert!(err.starts_with("syntax.py:2:4: Parse error"));
    assert!(err.contains("structural checks skipped for this file"));
    assert!(!err.contains("byte range"));
}

const CONFIG_SOURCE: &str =
    "def run(): pass\nclass Service:\n    def _helper(self): pass\n    def work(self): pass\n";

const MODULE_DIAG: &str =
    "case.py:2:1: PSC002 'Service' (classes) must precede 'run' (public functions, line 1)";
const CLASS_DIAG: &str = "case.py:4:5: PSC001 'work' (public methods) must precede '_helper' (protected methods, line 3) [Service]";

const MODULE_CONFIG: &str = r#"
[module]
order = [
    ["imports"],
    ["constants", "type-aliases", "exceptions"],
    ["enums", "schemas"],
    ["public-functions"],
    ["classes"],
    ["private-functions"],
    ["protected-functions"],
    ["main-guard"],
]
"#;

const CLASS_CONFIG: &str = r#"
[class]
order = [
    ["class-variables", "constants", "slots", "enum-members"],
    ["nested-classes"],
    ["initializers", "post-initializers"],
    ["dunder-methods", "properties"],
    ["protected-methods", "private-methods"],
    ["public-methods"],
    ["classmethods"],
    ["staticmethods"],
]
"#;

fn config_project() -> Project {
    let p = Project::new();
    p.put("case.py", CONFIG_SOURCE);
    p
}

fn assert_diagnostics(p: &Project, args: &[&str], expected: &[&str]) {
    let (out, err) = p.run(args, i32::from(!expected.is_empty()));
    assert!(err.is_empty(), "{err}");
    let lines: Vec<_> = out
        .lines()
        .filter(|line| line.contains(": PSC00"))
        .collect();
    assert_eq!(lines, expected);
}

fn assert_config_error(p: &Project, args: &[&str], fragments: &[&str]) {
    let (out, err) = p.run(args, 2);
    assert!(out.is_empty(), "{out}");
    for fragment in fragments {
        assert!(err.contains(fragment), "expected {fragment:?} in {err}");
    }
}

#[test]
fn config_formats_and_independent_orders() {
    let p = config_project();
    assert_diagnostics(&p, &["check"], &[MODULE_DIAG, CLASS_DIAG]);
    p.put("pysculpt.toml", "");
    assert_diagnostics(&p, &["check"], &[MODULE_DIAG, CLASS_DIAG]);
    p.put("pysculpt.toml", MODULE_CONFIG);
    assert_diagnostics(&p, &["check"], &[CLASS_DIAG]);
    p.put("pysculpt.toml", CLASS_CONFIG);
    assert_diagnostics(&p, &["check"], &[MODULE_DIAG]);

    let both = format!("{MODULE_CONFIG}{CLASS_CONFIG}");
    p.put("pysculpt.toml", &both);
    p.put(
        "pyproject.toml",
        format!(
            "[project]\nname = 'example'\n[tool.ruff]\nfuture-key = false\n{}",
            both.replace("[module]", "[tool.pysculpt.module]")
                .replace("[class]", "[tool.pysculpt.class]")
        ),
    );
    let (standalone, _) = p.run(&["check"], 0);
    let absolute = p.root().join("pyproject.toml");
    let (pyproject, _) = p.run(&["check", "--config", absolute.to_str().unwrap()], 0);
    assert_eq!(standalone, pyproject);
    assert_eq!(
        fs::read_to_string(p.root().join("case.py")).unwrap(),
        CONFIG_SOURCE
    );
}

#[test]
fn config_discovery_selects_one_nearest_applicable_file() {
    let p = config_project();
    p.put("pysculpt.toml", "[lint]\nselect = ['PSC001']\n");
    p.put("sub/case.py", CONFIG_SOURCE);
    p.put("sub/pyproject.toml", "[tool.other]\nunknown = 3");
    p.put("sub/target/pysculpt.toml", "invalid TOML");
    p.put("sub/target/other.py", CONFIG_SOURCE);
    let run = |expected: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_pysculpt"))
            .current_dir(p.root().join("sub"))
            .args([
                "check",
                "case.py",
                "target",
                "../case.py",
                "--color",
                "never",
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<_> = stdout
            .lines()
            .filter(|line| line.contains(": PSC00"))
            .collect();
        assert_eq!(lines.len(), 3 * expected.len(), "{stdout}");
        for path in [
            "case.py".to_owned(),
            Path::new("target").join("other.py").display().to_string(),
            p.root()
                .canonicalize()
                .unwrap()
                .join("case.py")
                .display()
                .to_string(),
        ] {
            for diagnostic in expected {
                let suffix = diagnostic.strip_prefix("case.py").unwrap();
                assert!(
                    lines.contains(&format!("{path}{suffix}").as_str()),
                    "{stdout}"
                );
            }
        }
    };
    run(&[CLASS_DIAG]);
    p.put(
        "sub/pyproject.toml",
        "[tool.pysculpt.lint]\nselect = ['PSC002']",
    );
    run(&[MODULE_DIAG]);
    p.put("sub/pysculpt.toml", "");
    run(&[MODULE_DIAG, CLASS_DIAG]);
    assert_diagnostics(
        &p,
        &["check", "case.py", "--config", "sub/pyproject.toml"],
        &[MODULE_DIAG],
    );
}

#[test]
fn config_errors_stop_analysis_before_file_discovery() {
    let p = config_project();
    p.put("pysculpt.toml", "");
    p.put("pyproject.toml", "[project]\nname = 'example'");
    for (name, fragments) in [
        ("missing.toml", &["reading", "missing.toml"][..]),
        ("unsupported.json", &["format", "unsupported.json"]),
        ("pyproject.toml", &["schema", "tool.pysculpt"]),
    ] {
        assert_config_error(&p, &["check", "missing.py", "--config", name], fragments);
    }
    fs::create_dir(p.root().join("directory.toml")).unwrap();
    assert_config_error(
        &p,
        &["check", "--config", "directory.toml"],
        &["reading", "regular file"],
    );
    p.put("pysculpt.toml", "bad TOML");
    p.put("pyproject.toml", "[tool.pysculpt]");
    assert_config_error(&p, &["check"], &["TOML parsing", "pysculpt.toml"]);
    assert_diagnostics(
        &p,
        &["check", "case.py", "--config", "pyproject.toml"],
        &[MODULE_DIAG, CLASS_DIAG],
    );
    fs::remove_file(p.root().join("pysculpt.toml")).unwrap();
    p.put("pyproject.toml", "[tool.other");
    assert_config_error(&p, &["check"], &["TOML parsing", "pyproject.toml"]);
}

#[cfg(unix)]
#[test]
fn unreadable_config_is_a_reading_error() {
    use std::os::unix::fs::PermissionsExt;
    let p = config_project();
    p.put("pysculpt.toml", "");
    let config = p.root().join("pysculpt.toml");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&config).is_err() {
        assert_config_error(&p, &["check"], &["reading", "pysculpt.toml"]);
    }
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn invalid_config_values_name_the_setting() {
    let p = config_project();
    for (source, setting, reason) in [
        ("typo = true", "typo", "unknown field"),
        ("[lint]\nselcet = []", "selcet", "unknown field"),
        ("[module]\nordinal = []", "ordinal", "unknown field"),
        ("exclude = 'generated'", "exclude", "invalid type"),
        ("class = false", "class", "invalid type"),
        ("lint = []", "lint", "invalid type"),
        ("module = [[]]", "module", "invalid type"),
        ("[lint]\nselect = [1]", "select", "invalid type"),
        ("[lint]\nignore = ['PSC']", "lint.ignore", "unknown rule"),
        (
            "[class]\norder = ['public-methods']",
            "order",
            "invalid type",
        ),
        ("[class]\norder = []", "class.order", "at least one group"),
        (
            "[class]\norder = [[]]",
            "class.order",
            "groups must not be empty",
        ),
        (
            "[class]\norder = [['constants']]",
            "class.order",
            "missing category",
        ),
        (
            "[class]\norder = [['slots'], ['slots']]",
            "class.order",
            "duplicate category",
        ),
        (
            "[module]\norder = [['public-methods']]",
            "module.order",
            "other scope",
        ),
        (
            "[class]\norder = [['imports']]",
            "class.order",
            "other scope",
        ),
        (
            "[class]\norder = [['functions']]",
            "class.order",
            "unknown category",
        ),
        ("exclude = ['[broken']", "exclude[0]", "exclusion"),
        ("exclude = ['!generated/']", "exclude[0]", "negation"),
    ] {
        p.put("pysculpt.toml", source);
        assert_config_error(&p, &["check"], &["pysculpt.toml", setting, reason]);
    }
    p.put("pyproject.toml", "[tool]\npysculpt = true");
    assert_config_error(
        &p,
        &["check", "--config", "pyproject.toml"],
        &["pyproject.toml", "invalid type"],
    );
}

#[test]
fn rule_lists_replace_independently_and_ignore_wins() {
    let p = config_project();
    assert_diagnostics(&p, &["check", "--select", "PSC001"], &[CLASS_DIAG]);
    assert_diagnostics(&p, &["check", "--select", "PSC002"], &[MODULE_DIAG]);
    assert_diagnostics(
        &p,
        &["check", "--select", "PSC002,PSC001"],
        &[MODULE_DIAG, CLASS_DIAG],
    );
    p.put(
        "pysculpt.toml",
        "[lint]\nselect = ['PSC001', 'PSC001']\nignore = ['PSC002']",
    );
    assert_diagnostics(&p, &["check"], &[CLASS_DIAG]);
    assert_diagnostics(
        &p,
        &["check", "--select", "PSC001", "--select", "PSC002,PSC002"],
        &[CLASS_DIAG],
    );
    assert_diagnostics(
        &p,
        &["check", "--select", "PSC002", "--ignore", "PSC001"],
        &[MODULE_DIAG],
    );
    assert_diagnostics(
        &p,
        &["check", "--ignore", "PSC001", "--ignore", "PSC002"],
        &[],
    );
    p.put("pysculpt.toml", "[lint]\nselect = []");
    assert_diagnostics(&p, &["check"], &[]);
    p.put("broken.py", "def (");
    let (out, err) = p.run(&["check", "case.py", "broken.py", "absent.py"], 2);
    assert!(!out.contains("PSC00"), "{out}");
    assert!(
        err.contains("broken.py") && err.contains("absent.py"),
        "{err}"
    );
    for rule in ["PSC", "psc001", "PSC003", "PSC001,", ""] {
        assert_config_error(&p, &["check", "--select", rule], &["--select"]);
    }
}

#[test]
fn config_exclusions_are_additive_and_config_relative() {
    let p = Project::new();
    p.put(
        "config/pysculpt.toml",
        "exclude = ['/src/exact.py', 'generated/', 'src/nested/**', '*.skip.py']",
    );
    p.put("config/.gitignore", "ignored.py\n!exact.py\n");
    for path in [
        "config/src/exact.py",
        "config/src/deeper/exact.py",
        "config/src/ignored.py",
        "config/src/generated/generated.py",
        "config/src/nested/sub/hidden.py",
        "config/src/venv/hidden.py",
        "config/src/skip.skip.py",
        "outside/src/exact.py",
        "outside/src/generated/sub/hidden.py",
        "outside/foo.skip.py",
    ] {
        p.put(path, CONFIG_SOURCE);
    }
    let (out, err) = p.run(
        &[
            "check",
            "--config",
            "config/pysculpt.toml",
            "config/src",
            "config/src/nested/sub",
            "outside",
            "outside/src/generated/sub",
            "config/src/exact.py",
        ],
        1,
    );
    assert!(err.is_empty(), "{err}");
    let diagnostics: Vec<_> = out
        .lines()
        .filter(|line| line.contains(": PSC00"))
        .collect();
    let expected: Vec<_> = [
        "config/src/deeper/exact.py",
        "config/src/exact.py",
        "outside/src/exact.py",
    ]
    .into_iter()
    .flat_map(|path| {
        let path: std::path::PathBuf = path.split('/').collect();
        [MODULE_DIAG, CLASS_DIAG].map(|diag| diag.replace("case.py", &path.display().to_string()))
    })
    .collect();
    assert_eq!(diagnostics, expected);
}

#[test]
fn custom_class_order_reaches_nested_enum_and_merges_or_splits_ties() {
    let p = Project::new();
    p.put("case.py", "from enum import Enum\nclass Outer:\n    class Status(Enum):\n        def ready(self): pass\n        ON = 1\n    @staticmethod\n    def build(): pass\n    @classmethod\n    def make(cls): pass\n");
    let member = "case.py:5:9: PSC001 'ON' (enum members) must precede 'ready' (public methods, line 4) [Outer.Status]";
    let factory = "case.py:9:5: PSC001 'make' (classmethods) must precede 'build' (staticmethods, line 7) [Outer]";
    assert_diagnostics(&p, &["check"], &[member]);
    let custom = CLASS_CONFIG.replace(", \"enum-members\"", "").replace(
        "[\"public-methods\"]",
        "[\"public-methods\", \"enum-members\"]",
    );
    p.put("pysculpt.toml", &custom);
    assert_diagnostics(&p, &["check"], &[factory]);
    p.put(
        "pysculpt.toml",
        custom.replace(
            "[\"classmethods\"],\n    [\"staticmethods\"]",
            "[\"classmethods\", \"staticmethods\"]",
        ),
    );
    assert_diagnostics(&p, &["check"], &[]);
}

#[test]
fn every_category_changes_rank_in_independent_custom_orders() {
    let p = Project::new();
    let module = [
        ("imports", "import math", "math"),
        ("constants", "CAP = 4", "CAP"),
        ("type-aliases", "type Key = int", "Key"),
        ("exceptions", "class Error(Exception): pass", "Error"),
        ("enums", "class Mode(Enum): pass", "Mode"),
        ("schemas", "class Payload(TypedDict): pass", "Payload"),
        ("classes", "class Service: pass", "Service"),
        ("public-functions", "def run(): pass", "run"),
        ("protected-functions", "def _task(): pass", "_task"),
        ("private-functions", "def __task(): pass", "__task"),
        (
            "main-guard",
            "if __name__ == '__main__': pass",
            "if __name__ == '__main__'",
        ),
    ];
    let class = [
        ("class-variables", "value: int", "value"),
        ("constants", "LIMIT = 1", "LIMIT"),
        ("slots", "__slots__ = ()", "__slots__"),
        ("enum-members", "ON = 1", "ON"),
        ("nested-classes", "class Inner: pass", "Inner"),
        ("initializers", "def __init__(self): pass", "__init__"),
        (
            "post-initializers",
            "def __post_init__(self): pass",
            "__post_init__",
        ),
        ("dunder-methods", "def __repr__(self): pass", "__repr__"),
        ("properties", "@property\ndef item(self): pass", "item"),
        ("public-methods", "def show(self): pass", "show"),
        ("protected-methods", "def _task(self): pass", "_task"),
        ("private-methods", "def __task(self): pass", "__task"),
        ("classmethods", "@classmethod\ndef make(cls): pass", "make"),
        ("staticmethods", "@staticmethod\ndef build(): pass", "build"),
    ];
    for (scope, declarations) in [("module", &module[..]), ("class", &class[..])] {
        for &(category, declaration, name) in declarations {
            let other: Vec<_> = declarations
                .iter()
                .map(|(key, _, _)| *key)
                .filter(|key| *key != category)
                .collect();
            let witness = if category.starts_with("public-") {
                "_witness"
            } else {
                "witness"
            };
            let visibility = if witness.starts_with('_') {
                "protected"
            } else {
                "public"
            };
            let (prefix, indent, args, rule, kind, suffix) = if scope == "module" {
                let prefix = match category {
                    "enums" => "from enum import Enum\n",
                    "schemas" => "from typing import TypedDict\n",
                    _ => "",
                };
                (prefix, "", "", "PSC002", "functions", "")
            } else {
                let prefix = if category == "enum-members" {
                    "from enum import Enum\nclass Subject(Enum):\n"
                } else {
                    "class Subject:\n"
                };
                (prefix, "    ", "self", "PSC001", "methods", " [Subject]")
            };
            let mut source = prefix.to_owned();
            for line in declaration.lines() {
                source.push_str(&format!("{indent}{line}\n"));
            }
            let prior = source.lines().count();
            source.push_str(&format!("{indent}def {witness}({args}): pass\n"));
            p.put("case.py", source);
            p.put(
                "pysculpt.toml",
                format!("[{scope}]\norder = [{other:?}, [{category:?}]]"),
            );
            let label = category.replace('-', " ");
            let expected = format!(
                "case.py:{}:{}: {rule} '{witness}' ({visibility} {kind}) must precede '{name}' ({label}, line {prior}){suffix}",
                prior + 1,
                indent.len() + 1
            );
            assert_diagnostics(&p, &["check", "case.py"], &[&expected]);

            p.put(
                "pysculpt.toml",
                format!("[{scope}]\norder = [[{category:?}], {other:?}]"),
            );
            if !matches!(category, "enums" | "schemas") {
                assert_diagnostics(&p, &["check", "case.py"], &[]);
            }
        }
    }
}

#[test]
fn oversized_file_does_not_prevent_checking_other_files() {
    let project = Project::new();
    fs::File::create(project.root().join("a.py"))
        .unwrap()
        .set_len(pysculpt::MAX_SOURCE_BYTES as u64 + 1)
        .unwrap();
    project.put("b.py", "X = 1\n");
    let (out, err) = project.run(&["check"], 2);
    assert!(err.contains("8 MiB"));
    assert!(out.contains("Checked 1 of 2 Python files."));
}

#[test]
fn reinstalling_completions_replaces_script_and_keeps_one_startup_block() {
    let project = Project::new();
    let script = project
        .root()
        .join(".local/share/pysculpt/completions/pysculpt.bash");
    project.put(
        ".local/share/pysculpt/completions/pysculpt.bash",
        "previous",
    );
    let previous = project.root().join("previous-script");
    fs::hard_link(&script, &previous).unwrap();
    project.put(".bashrc", "# existing");
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_pysculpt"))
            .env("HOME", project.root())
            .args(["install-completions", "--shell", "bash", "--yes"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(fs::read_to_string(previous).unwrap(), "previous");
    let rc = fs::read_to_string(project.root().join(".bashrc")).unwrap();
    assert!(rc.starts_with("# existing\n"));
    assert_eq!(rc.matches("# >>> pysculpt completions >>>").count(), 1);
}

#[test]
fn total_work_boundary_is_shared_by_the_library_and_cli() {
    // The list uses 65,534 significant tokens. Its newlines and comment are trivia.
    let prefix = format!("x=[{}]\n# comment\n", "1,\n".repeat(32_765));
    let project = Project::new();
    for extra in 1..=3 {
        let source = format!("{prefix}{}", "pass\n".repeat(extra));
        project.put("boundary.py", &source);
        let result = pysculpt::analyze("boundary.py", source.as_bytes());
        if extra <= 2 {
            assert!(result.is_ok());
            project.run(&["check", "boundary.py"], 0);
        } else {
            let Err(pysculpt::ProcessingError::Limit(message)) = result else {
                panic!("expected a total work limit error")
            };
            assert!(message.contains("65536 significant tokens per file"));
            let (_, stderr) = project.run(&["check", "boundary.py"], 2);
            assert!(stderr.contains(&format!("boundary.py: File error: {message}")));
        }
    }
}

#[test]
fn resource_limit_messages_distinguish_cost_depth_and_syntax() {
    let project = Project::new();
    project.put(
        "cost.py",
        format!("\u{feff}é=(\r\n    {}0)\n", "-".repeat(270)),
    );
    project.put("depth.py", format!("{}0{}", "(".repeat(33), ")".repeat(33)));
    project.put("syntax.py", "x =\n");
    let (stdout, stderr) = project.run(&["check", "--output-format", "json"], 2);
    assert!(stderr.is_empty());
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let errors = report["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 3);
    for (error, message) in errors[..2].iter().zip([
        "expression complexity limit of 256 cost units at line 2, column 258",
        "combined nesting and indentation limit of 32 levels at line 1, column 33",
    ]) {
        assert_eq!(error["kind"], "file");
        assert!(
            error["message"].as_str().unwrap().contains(message),
            "{error}"
        );
        for field in ["range", "line", "column"] {
            assert_eq!(
                error.get(field),
                Some(&serde_json::Value::Null),
                "{field}: {error}"
            );
        }
    }
    assert_eq!(errors[2]["kind"], "parse");
    assert_eq!(errors[2]["line"], 1);
    assert!(errors[2]["range"].is_object());
}

#[test]
fn single_recursive_check_can_discover_more_than_ten_thousand_files() {
    let project = Project::new();
    for file in 0..10_001 {
        project.put(&format!("pkg/{:02}/{file:05}.py", file / 1000), "pass\n");
    }
    project.put("pysculpt.toml", "exclude = [\"ignored/\"]\n");
    project.put("ignored/bad.py", "not valid syntax!");
    let (stdout, stderr) = project.run(&["check", ".", "--output-format", "json"], 0);
    assert!(stderr.is_empty());
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["summary"]["discovered_files"], 10_001);
    assert_eq!(report["summary"]["checked_files"], 10_001);
    assert_eq!(report["errors"], serde_json::json!([]));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn corrupt_cache_falls_back_and_unsafe_cleanup_reports_failure() {
    let p = Project::new();
    p.put("case.py", CLASS);
    let expected = p.run(
        &["check", "case.py", "--no-cache", "--output-format", "json"],
        1,
    );
    let args = &[
        "check",
        "case.py",
        "--cache-dir",
        "cache",
        "--output-format",
        "json",
    ];
    assert_eq!(p.run(args, 1), expected);
    assert_eq!(p.run(args, 1), expected);
    let namespace = p.root().join("cache/.pysculpt-check-cache");
    let entries: Vec<_> = fs::read_dir(&namespace)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "entry"))
        .collect();
    assert!(!entries.is_empty());
    for entry in entries {
        fs::write(entry, b"corrupt").unwrap();
    }
    assert_eq!(p.run(args, 1), expected);
    fs::write(namespace.join("pysculpt-owner"), b"not an owner marker").unwrap();
    assert_eq!(p.run(args, 1), expected);
    let (_, error) = p.run(&["clean", "--cache-dir", "cache"], 2);
    assert!(!error.is_empty());
    assert_eq!(
        fs::read(namespace.join("pysculpt-owner")).unwrap(),
        b"not an owner marker"
    );
}

#[test]
fn json_failures_preserve_counters_before_and_after_discovery() {
    let p = Project::new();
    p.put("pysculpt.toml", "unknown = true\n");
    let args = &["check", "--no-cache", "--output-format", "json"];
    let (out, err) = p.run(args, 2);
    assert!(err.is_empty());
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        report["summary"],
        serde_json::json!({"discovered_files": 0, "checked_files": 0, "failed_files": 0, "violation_count": 0, "error_count": 1})
    );
    assert_eq!(report["errors"][0]["kind"], "configuration");
    fs::remove_file(p.root().join("pysculpt.toml")).unwrap();
    p.put("good.py", "x = 1\n");
    p.put("bad.py", "class Broken:\n");
    let (out, err) = p.run(args, 2);
    assert!(err.is_empty());
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        report["summary"],
        serde_json::json!({"discovered_files": 2, "checked_files": 1, "failed_files": 1, "violation_count": 0, "error_count": 1})
    );
    assert_eq!(report["violations"], serde_json::json!([]));
    assert_eq!(report["errors"][0]["kind"], "parse");
}

#[test]
fn cli_source_size_limit_accepts_exact_capacity() {
    let p = Project::new();
    for size in [
        pysculpt::MAX_SOURCE_BYTES - 1,
        pysculpt::MAX_SOURCE_BYTES,
        pysculpt::MAX_SOURCE_BYTES + 1,
    ] {
        let mut bytes = vec![b' '; size];
        bytes[0] = b'#';
        p.put("comment.py", bytes);
        let accepted = size <= pysculpt::MAX_SOURCE_BYTES;
        let (out, err) = p.run(
            &[
                "check",
                "comment.py",
                "--no-cache",
                "--output-format",
                "json",
            ],
            if accepted { 0 } else { 2 },
        );
        assert!(err.is_empty());
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["summary"]["checked_files"], usize::from(accepted));
        assert_eq!(report["summary"]["failed_files"], usize::from(!accepted));
        if !accepted {
            assert_eq!(report["errors"][0]["kind"], "file");
        }
    }
}

const SUPPRESSION_SOURCE: &str =
    "def first(): pass\nclass Example:\n    def _private(self): pass\n    def public(self): pass\n";

fn suppression_report(project: &Project, args: &[&str], code: i32) -> serde_json::Value {
    let mut command = vec!["check", "--no-cache", "--output-format", "json"];
    command.extend(args);
    let (stdout, stderr) = project.run(&command, code);
    assert!(stderr.is_empty(), "{stderr}");
    serde_json::from_str(&stdout).unwrap()
}

fn visible_rules(report: &serde_json::Value) -> Vec<&str> {
    let violations = report["violations"].as_array().unwrap();
    assert_eq!(report["summary"]["violation_count"], violations.len());
    violations
        .iter()
        .map(|row| row["rule_id"].as_str().unwrap())
        .collect()
}

#[test]
fn inline_suppression_matches_primary_physical_lines_in_nested_scopes() {
    let p = Project::new();
    let source = concat!(
        "def first(): pass\n",
        "# pysculpt: noqa\n",
        "class Outer(  # pysculpt: noqa: PSC002\n",
        "    object,\n",
        "):\n",
        "    def _before(self): pass  # pysculpt: noqa\n",
        "    class Inner:  # pysculpt: noqa\n",
        "        def _private(self): pass\n",
        "        @wrapper  # pysculpt: noqa\n",
        "        def visible(\n",
        "            self,  # pysculpt: noqa\n",
        "        ):  # pysculpt: noqa\n",
        "            pass  # pysculpt: noqa\n",
        "        def hidden(  # pysculpt: noqa: PSC001\n",
        "            self,\n",
        "        ): pass\n",
        "    def _next(self): pass\n",
        "    def public(self): pass\n",
    );
    p.put("file.py", source);
    let report = suppression_report(&p, &["file.py"], 1);
    assert_eq!(visible_rules(&report), ["PSC001", "PSC001"]);
    let rows = report["violations"].as_array().unwrap();
    for (row, scope, name, line, witness, witness_line) in [
        (&rows[0], "Outer.Inner", "visible", 10, "_private", 8),
        (&rows[1], "Outer", "public", 18, "_before", 6),
    ] {
        assert_eq!(row["scope"], scope);
        assert_eq!(row["element"]["name"], name);
        assert_eq!(row["element"]["line"], line);
        assert_eq!(row["preceding"]["name"], witness);
        assert_eq!(row["preceding"]["line"], witness_line);
        let start = source.find(&format!("def {witness}(")).unwrap();
        assert_eq!(
            row["preceding"]["range"],
            serde_json::json!({"start": start, "end": start + 4 + witness.len()})
        );
    }
    let decorated = source.replace("class Outer(  # pysculpt: noqa: PSC002", "class Outer(");
    p.put("file.py", decorated);
    let report = suppression_report(&p, &["file.py"], 1);
    assert_eq!(visible_rules(&report), ["PSC002", "PSC001", "PSC001"]);
    assert_eq!(report["violations"][0]["element"]["line"], 3);
}

#[test]
fn a_trailing_directive_filters_every_conflict_anchored_on_its_line() {
    let p = Project::new();
    for (trailer, expected_count) in [
        ("", 3),
        ("# pysculpt: noqa", 1),
        ("# pysculpt: noqa: PSC001", 3),
        ("# pysculpt: noqa: PSC001, E501, PSC002, PSC002", 1),
        ("# pysculpt: noqa: PSC999", 3),
        ("# pysculpt: noqa: PSC002,", 3),
        ("# pysculpt: noqa:", 3),
        ("# noqa: PSC002", 3),
    ] {
        p.put(
            "file.py",
            format!("def first(): pass\nimport math; VALUE = 1  {trailer}\nimport time\n"),
        );
        let report = suppression_report(&p, &["file.py"], 1);
        assert_eq!(visible_rules(&report), vec!["PSC002"; expected_count]);
        let rows = report["violations"].as_array().unwrap();
        assert_eq!(rows.last().unwrap()["element"]["name"], "time");
        assert_eq!(rows.last().unwrap()["preceding"]["name"], "first");
    }
}

#[test]
fn header_directives_combine_before_the_first_statement_and_keep_parse_errors() {
    let p = Project::new();
    for (header, expected) in [
        ("", &["PSC002", "PSC001"][..]),
        (
            "#!/usr/bin/env python\n# coding: utf-8\n\n# context\n# pysculpt: noqa\n",
            &[],
        ),
        ("# pysculpt: noqa: PSC001\n", &["PSC002"]),
        ("# pysculpt: noqa: PSC002\n", &["PSC001"]),
        ("# pysculpt: noqa: PSC001\n# pysculpt: noqa: PSC002\n", &[]),
        ("# pysculpt: noqa\n# pysculpt: noqa: PSC002\n", &[]),
        ("# pysculpt: noqa\n\"\"\"docstring\"\"\"\n", &[]),
        (
            "\"\"\"docstring\"\"\"\n# pysculpt: noqa\n",
            &["PSC002", "PSC001"],
        ),
        ("pass\n# pysculpt: noqa\n", &["PSC002", "PSC001"]),
        ("    # pysculpt: noqa\n", &["PSC002", "PSC001"]),
        (
            "# noqa\n# ruff: noqa\n# flake8: noqa\n",
            &["PSC002", "PSC001"],
        ),
    ] {
        p.put("file.py", format!("{header}{SUPPRESSION_SOURCE}"));
        for input in ["file.py", "."] {
            let report = suppression_report(&p, &[input], i32::from(!expected.is_empty()));
            assert_eq!(visible_rules(&report), expected, "{header:?} {input}");
            assert_eq!(report["summary"]["checked_files"], 1);
        }
    }

    let nested = "def first(): pass\nclass Outer:\n    class Inner:\n        def _before(self): pass\n        def after(self): pass\n";
    for (header, expected) in [
        ("# pysculpt: noqa: PSC001\n", &["PSC002"][..]),
        ("# pysculpt: noqa\n", &[]),
        ("@wrapper\n# pysculpt: noqa\n", &["PSC002", "PSC001"]),
    ] {
        p.put("file.py", format!("{header}{nested}"));
        let report = suppression_report(&p, &["file.py"], i32::from(!expected.is_empty()));
        assert_eq!(visible_rules(&report), expected, "{header:?}");
    }

    p.put("file.py", "# pysculpt: noqa\ndef broken(");
    let report = suppression_report(&p, &["file.py"], 2);
    assert!(visible_rules(&report).is_empty());
    assert_eq!(report["summary"]["failed_files"], 1);
    assert_eq!(report["errors"][0]["kind"], "parse");
}

#[test]
fn comments_use_original_physical_lines_and_ignore_directive_like_strings() {
    let p = Project::new();
    for newline in ["\n", "\r\n", "\r"] {
        let source = concat!(
            "\u{feff}# pysculpt: noqa: PSC002\n",
            "\"\"\"Module docstring\n",
            "# pysculpt: noqa\n",
            "\"\"\"\n",
            "def first(): pass\n",
            "class Café:\n",
            "    def _first(self): pass\n",
            "    def caché(self): pass  # pysculpt: noqa\n",
            "    def déjà(self): return '# pysculpt: noqa'\n",
            "    def visible(self): return \"\"\"\n",
            "# pysculpt: noqa\n",
            "\"\"\"\n",
        )
        .replace('\n', newline);
        p.put("file.py", source.as_bytes());
        let report = suppression_report(&p, &["file.py"], 1);
        assert_eq!(visible_rules(&report), ["PSC001", "PSC001"]);
        let row = &report["violations"][0]["element"];
        assert_eq!(row["name"], "déjà");
        assert_eq!(row["line"], 9);
        assert_eq!(row["column"], 5);
        assert_eq!(row["range"]["start"], source.find("def déjà").unwrap());
        assert_eq!(report["violations"][1]["element"]["line"], 10);
    }

    p.put(
        "file.py",
        "\u{feff}VALUE = 1; import math  # pysculpt: noqa\n",
    );
    let report = suppression_report(&p, &["file.py"], 0);
    assert!(visible_rules(&report).is_empty());
}

#[test]
fn per_file_ignores_union_patterns_relative_to_the_selected_configuration() {
    let p = Project::new();
    for file in [
        "project/tests/nested/fixture.py",
        "project/tests/nested/__init__.py",
        "project/exact.py",
        "project/other.py",
        "outside/tests/nested/fixture.py",
        "outside/__init__.py",
        "outside/loose.py",
    ] {
        p.put(file, SUPPRESSION_SOURCE);
    }
    for (name, table) in [
        ("pysculpt.toml", "lint"),
        ("pyproject.toml", "tool.pysculpt.lint"),
    ] {
        let config = format!("project/{name}");
        p.put(
            &config,
            format!(
                "[{table}.per-file-ignores]\n\"tests/**/*.py\" = [\"PSC001\"]\n\"**/__init__.py\" = [\"PSC002\"]\n\"/exact.py\" = [\"PSC002\"]\n\"loose.py\" = [\"PSC001\"]\n\"other.py\" = []\n",
            ),
        );
        for (file, expected) in [
            ("project/tests/nested/fixture.py", &["PSC002"][..]),
            ("project/tests/nested/__init__.py", &[]),
            ("project/exact.py", &["PSC001"]),
            ("project/other.py", &["PSC002", "PSC001"]),
            ("outside/tests/nested/fixture.py", &["PSC002", "PSC001"]),
            ("outside/__init__.py", &["PSC002", "PSC001"]),
            ("outside/loose.py", &["PSC002"]),
        ] {
            let report = suppression_report(
                &p,
                &[file, "--config", &config],
                i32::from(!expected.is_empty()),
            );
            assert_eq!(visible_rules(&report), expected, "{name} {file}");
            assert_eq!(report["summary"]["checked_files"], 1);
        }
    }
}

#[test]
fn invalid_per_file_ignores_fail_before_discovery_even_when_rules_are_disabled() {
    let p = Project::new();
    for (entry, message) in [
        ("\"a[.py\" = [\"PSC001\"]", "a[.py"),
        ("\"a[.py\" = []", "a[.py"),
        ("\"!a.py\" = [\"PSC001\"]", "!a.py"),
        ("\"a.py\" = [\"PSC999\"]", "unknown rule"),
        ("\"a.py\" = \"PSC001\"", "per-file-ignores"),
    ] {
        p.put(
            "pysculpt.toml",
            format!("[lint]\nselect = []\n[lint.per-file-ignores]\n{entry}\n"),
        );
        let report = suppression_report(&p, &["missing.py"], 2);
        assert_eq!(report["summary"]["discovered_files"], 0);
        assert_eq!(report["summary"]["error_count"], 1);
        let error = &report["errors"][0];
        assert_eq!(error["kind"], "configuration");
        let text = error["message"].as_str().unwrap();
        assert!(
            text.contains("per-file-ignores") && text.contains(message),
            "{text}"
        );
    }
}

#[test]
fn cli_replaces_global_rule_lists_before_additive_suppression() {
    let p = Project::new();
    p.put(
        "pysculpt.toml",
        "[lint]\nselect = [\"PSC001\"]\nignore = [\"PSC001\"]\n[lint.per-file-ignores]\n\"file.py\" = [\"PSC001\"]\n\"broken.py\" = [\"PSC001\", \"PSC002\"]\n",
    );
    p.put("file.py", SUPPRESSION_SOURCE);
    assert!(visible_rules(&suppression_report(&p, &["file.py"], 0)).is_empty());
    let args = ["file.py", "--select", "PSC001,PSC002", "--ignore", "PSC002"];
    assert!(visible_rules(&suppression_report(&p, &args, 0)).is_empty());
    let args = ["file.py", "--select", "PSC001,PSC002"];
    assert_eq!(visible_rules(&suppression_report(&p, &args, 1)), ["PSC002"]);
    for source in [
        format!("# pysculpt: noqa: PSC002\n{SUPPRESSION_SOURCE}"),
        SUPPRESSION_SOURCE.replace("class Example:", "class Example:  # pysculpt: noqa: PSC002"),
    ] {
        p.put("file.py", source);
        let report = suppression_report(&p, &args, 0);
        assert!(visible_rules(&report).is_empty());
        assert_eq!(report["summary"]["checked_files"], 1);
        assert_eq!(
            p.run(&["check", "--no-cache", "file.py", "--select", "PSC002"], 0),
            (
                "Checked 1 Python file.\nAll checks passed!\n".into(),
                String::new()
            )
        );
        assert_eq!(
            p.run(
                &["check", "--no-cache", "file.py", "--select", "PSC002", "-q"],
                0
            ),
            (String::new(), String::new())
        );
    }
    p.put("broken.py", "def broken(");
    let report = suppression_report(&p, &["broken.py", "--select", "PSC001,PSC002"], 2);
    assert_eq!(report["errors"][0]["kind"], "parse");
}

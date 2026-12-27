use pysculpt::{CanonicalOrder, ClassCategory, ModuleCategory, analyze, validate};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

fn run(root: &Path, args: &[&str], code: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_pysculpt"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    output
}

#[test]
fn json_preserves_diagnostic_ranges_and_unnamed_elements() {
    let root = tempdir().unwrap();
    let source = "\u{feff}É = '雪'; import a, b\r\nclass Café:\r    def _p(self): pass\r    def vérifier(self): pass\r";
    fs::write(root.path().join("雪.py"), source).unwrap();
    let output = run(
        root.path(),
        &["check", "--output-format", "json", "--color", "always"],
        1,
    );
    assert!(output.stderr.is_empty());
    assert!(!output.stdout.contains(&27));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["summary"]["checked_files"], 1);
    let hits = report["violations"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["element"].get("name"), Some(&Value::Null));
    assert_eq!(hits[0]["element"]["column"], 10);
    assert_eq!(hits[1]["scope"], "Café");
    assert_eq!(hits[1]["element"]["line"], 4);
    for (hit, expected) in hits.iter().zip(["import a, b", "def vérifier"]) {
        let element = &hit["element"];
        let start = element["range"]["start"].as_u64().unwrap() as usize;
        let end = element["range"]["end"].as_u64().unwrap() as usize;
        assert_eq!(&source[start..end], expected);
    }
}

#[test]
fn init_round_trips_every_typed_builtin_priority() {
    let root = tempdir().unwrap();
    let output = run(root.path(), &["init", "--stdout"], 0);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let generated = String::from_utf8(output.stdout).unwrap();
    let config: toml::Table = generated.parse().unwrap();
    let defaults = CanonicalOrder::default();
    for (scope, categories) in [
        (
            "module",
            ModuleCategory::ALL
                .iter()
                .map(|&c| (c.key(), defaults.module.priority(c)))
                .collect::<Vec<_>>(),
        ),
        (
            "class",
            ClassCategory::ALL
                .iter()
                .map(|&c| (c.key(), defaults.class.priority(c)))
                .collect::<Vec<_>>(),
        ),
    ] {
        let groups = config[scope]["order"].as_array().unwrap();
        assert_eq!(
            groups
                .iter()
                .map(|g| g.as_array().unwrap().len())
                .sum::<usize>(),
            categories.len()
        );
        for (key, rank) in categories {
            assert!(
                groups[rank]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v.as_str() == Some(key))
            );
        }
    }
    fs::write(
        root.path().join("case.py"),
        "def f(): pass\nclass A: pass\n",
    )
    .unwrap();
    let before = run(root.path(), &["check", "--output-format", "json"], 1);
    run(root.path(), &["init"], 0);
    assert_eq!(
        fs::read_to_string(root.path().join("pysculpt.toml")).unwrap(),
        generated
    );
    assert_eq!(
        run(root.path(), &["check", "--output-format", "json"], 1).stdout,
        before.stdout
    );
    run(root.path(), &["init"], 2);
    assert_eq!(
        fs::read_to_string(root.path().join("pysculpt.toml")).unwrap(),
        generated
    );
}

#[test]
fn explanation_examples_are_checked_by_the_engine() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("pysculpt.toml"), "broken [").unwrap();
    for rule in ["PSC001", "PSC002"] {
        let output = run(root.path(), &["explain", rule], 0);
        let text = String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n");
        let examples: Vec<_> = text
            .split("```python\n")
            .skip(1)
            .map(|s| s.split_once("\n```").unwrap().0)
            .collect();
        assert_eq!(examples.len(), 2);
        for (index, example) in examples.iter().enumerate() {
            let scope = analyze("example.py", example.as_bytes()).unwrap();
            let order = CanonicalOrder::default();
            let hits = validate(&scope, &order);
            assert_eq!(hits.len(), usize::from(index == 0));
            if let Some(hit) = hits.first() {
                assert_eq!(
                    matches!(hit, pysculpt::Violation::PSC001(_)),
                    rule == "PSC001"
                );
            }
        }
        assert!(text.contains("Automatic fixes are not supported"));
        for (label, path) in [
            ("Complete recognition policy:", "docs/RULES.md"),
            ("Normative category order:", "docs/references/STYLEGUIDE.md"),
        ] {
            let destination = text.lines().skip_while(|line| *line != label).nth(1);
            let expected = format!("https://github.com/mrKazzila/pysculpt/blob/main/{path}");
            assert_eq!(destination, Some(expected.as_str()), "{rule}: {label}");
        }
    }
    run(root.path(), &["explain", "PSC003"], 2);
    let rules = run(root.path(), &["rules"], 0);
    assert_eq!(String::from_utf8(rules.stdout).unwrap().lines().count(), 2);
}

#[test]
fn hardlinks_are_deduplicated_on_supported_platforms() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("b.py"), "def f(): pass\nclass A: pass\n").unwrap();
    fs::hard_link(root.path().join("b.py"), root.path().join("a.py")).unwrap();
    let output = run(root.path(), &["check", "--output-format", "json"], 1);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["discovered_files"], 1);
    assert_eq!(report["violations"][0]["path"], "a.py");
}

#[cfg(any(unix, windows))]
#[test]
fn init_preserves_symlink_and_target() {
    let root = tempdir().unwrap();
    let target = root.path().join("target.toml");
    let link = root.path().join("pysculpt.toml");
    fs::write(&target, "original bytes").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&target, &link) {
        if error.raw_os_error() == Some(1314) {
            eprintln!("SKIP symlink test: Windows privilege not held: {error}");
            return;
        }
        panic!("symlink creation failed: {error}");
    }
    run(root.path(), &["init"], 2);
    assert_eq!(fs::read_to_string(&target).unwrap(), "original bytes");
    assert_eq!(fs::read_link(&link).unwrap(), target);
    fs::remove_file(&target).unwrap();
    run(root.path(), &["init"], 2);
    assert!(!target.exists());
    assert!(fs::symlink_metadata(link).unwrap().is_symlink());
}

use pysculpt::{
    CanonicalOrder, ClassCategory as C, Conflict, ModuleCategory as M, Scope, Violation, analyze,
    validate,
};

fn elements<C: Copy>(scope: &Scope<C>) -> Vec<(Option<&str>, Option<C>)> {
    scope
        .elements
        .iter()
        .map(|element| (element.name.as_deref(), element.category))
        .collect()
}

fn model(path: &str, source: &str, expected: &[(&str, Option<M>)]) -> Scope<M> {
    let scope = analyze(path, source.as_bytes()).unwrap();
    assert_eq!(scope.qualified_name, path);
    assert_eq!(scope.range, 0..source.len());
    let expected: Vec<_> = expected
        .iter()
        .map(|&(name, category)| ((!name.is_empty()).then_some(name), category))
        .collect();
    assert_eq!(elements(&scope), expected, "{path}");
    scope
}

fn diagnostics(scope: &Scope<M>, expected: &[(usize, usize)]) {
    let expected: Vec<_> = expected
        .iter()
        .map(|&(offending, preceding)| {
            Violation::PSC002(Conflict {
                scope,
                offending: &scope.elements[offending],
                preceding: &scope.elements[preceding],
            })
        })
        .collect();
    assert_eq!(validate(scope, &CanonicalOrder::default()), expected);
}

fn header(scope: &Scope<M>, index: usize, source: &str, line: usize, expected: &str) {
    let start = source
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum::<usize>();
    let span = scope.elements[index].diagnostic.clone();
    assert_eq!(span, start..start + expected.len(), "line {line}");
    assert_eq!(&source[span], expected);
}

fn class(scope: &Scope<M>, name: &str, expected: &[(Option<&str>, Option<C>)]) {
    let [class] = scope.classes.as_slice() else {
        panic!("expected exactly one class scope");
    };
    assert_eq!(class.qualified_name, name);
    let declaration = scope
        .elements
        .iter()
        .find(|element| {
            element.name.as_deref() == Some(name) && element.category == Some(M::Classes)
        })
        .unwrap();
    assert_eq!(class.range, declaration.range);
    assert_eq!(elements(class), expected);
    assert!(class.classes.is_empty());
}

#[test]
fn metadata_has_identity_without_a_module_rank() {
    let source = include_str!("fixtures/module_regression/MOD-01.py");
    let scope = model(
        "MOD-01.py",
        source,
        &[
            ("", None),
            ("annotations", None),
            ("__all__", None),
            ("__version__", None),
            ("__author__", None),
            ("__license__", None),
            ("math", Some(M::Imports)),
            ("public", Some(M::PublicFunctions)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[]);

    let source = include_str!("fixtures/module_regression/MOD-02.py");
    let scope = model(
        "MOD-02.py",
        source,
        &[
            ("platform", Some(M::Imports)),
            ("__version__", None),
            ("__build__", None),
            ("version_info", Some(M::PublicFunctions)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[]);
}

#[test]
fn export_mutations_do_not_create_ranked_declarations() {
    let source = include_str!("fixtures/module_regression/MOD-03.py");
    let scope = model(
        "MOD-03.py",
        source,
        &[
            ("User", Some(M::Classes)),
            ("run", Some(M::PublicFunctions)),
            ("_helper", Some(M::ProtectedFunctions)),
            ("__all__", None),
            ("", None),
            ("", None),
        ],
    );
    class(&scope, "User", &[(None, None)]);
    diagnostics(&scope, &[]);
}

#[test]
fn package_reexports_keep_import_identity_and_classes_own_their_bodies() {
    let source = include_str!("fixtures/module_regression/mod04_pkg/__init__.py");
    let scope = model(
        "mod04_pkg/__init__.py",
        source,
        &[
            ("", None),
            ("__all__", None),
            ("User", Some(M::Imports)),
            ("Repository", Some(M::Imports)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[]);
    header(&scope, 2, source, 5, "from .models import User as User");
    header(
        &scope,
        3,
        source,
        6,
        "from .repository import Repository as Repository",
    );

    let scope = model(
        "mod04_pkg/models.py",
        include_str!("fixtures/module_regression/mod04_pkg/models.py"),
        &[("User", Some(M::Classes))],
    );
    class(&scope, "User", &[(Some("__init__"), Some(C::Initializers))]);
    diagnostics(&scope, &[]);
    let scope = model(
        "mod04_pkg/repository.py",
        include_str!("fixtures/module_regression/mod04_pkg/repository.py"),
        &[("User", Some(M::Imports)), ("Repository", Some(M::Classes))],
    );
    class(
        &scope,
        "Repository",
        &[(Some("get"), Some(C::PublicMethods))],
    );
    diagnostics(&scope, &[]);
}

#[test]
fn module_runtime_assignments_and_explicit_final_have_distinct_ranks() {
    let source = include_str!("fixtures/module_regression/MOD-05.py");
    let scope = model(
        "MOD-05.py",
        source,
        &[
            ("logging", Some(M::Imports)),
            ("Final", Some(M::Imports)),
            ("TIMEOUT", Some(M::Constants)),
            ("logger", None),
            ("registry", None),
            ("_cache", None),
            ("counter", None),
            ("MODULE_NAME", None),
            ("Settings", Some(M::Classes)),
            ("settings", None),
            ("run", Some(M::PublicFunctions)),
            ("max_items", Some(M::Constants)),
        ],
    );
    class(
        &scope,
        "Settings",
        &[(Some("timeout"), Some(C::ClassVariables))],
    );
    diagnostics(&scope, &[(11, 10)]);
    header(&scope, 10, source, 23, "def run");
    header(&scope, 11, source, 27, "max_items");
}

#[test]
fn module_attribute_hooks_leave_the_protected_function_as_witness() {
    let source = include_str!("fixtures/module_regression/MOD-06.py");
    let scope = model(
        "MOD-06.py",
        source,
        &[
            ("SimpleNamespace", Some(M::Imports)),
            ("__all__", None),
            ("_build_client", Some(M::ProtectedFunctions)),
            ("__getattr__", None),
            ("__dir__", None),
            ("ping", Some(M::PublicFunctions)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[(5, 2)]);
    header(&scope, 5, source, 22, "def ping");
    header(&scope, 2, source, 7, "def _build_client");
}

#[test]
fn optional_and_future_imports_do_not_rank_as_direct_ordinary_imports() {
    let source = include_str!("fixtures/module_regression/MOD-07.py");
    let scope = model(
        "MOD-07.py",
        source,
        &[
            ("", None),
            ("annotations", None),
            ("sys", Some(M::Imports)),
            ("", None),
            ("", None),
            ("run", Some(M::PublicFunctions)),
            ("math", Some(M::Imports)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[(6, 5)]);
    header(&scope, 6, source, 24, "import math");
    header(&scope, 5, source, 20, "def run");
}

#[test]
fn main_guard_witness_uses_the_condition_and_requires_direct_equality() {
    let fixture = include_str!("fixtures/module_regression/MOD-08.py");
    for (condition, category) in [
        (r#"__name__ == "__main__""#, Some(M::MainGuard)),
        (r#""__main__" == __name__"#, Some(M::MainGuard)),
        (r#"__name__ == "__main__" and True"#, None),
        (r#"__name__ != "__main__""#, None),
        (r#"__name__.endswith("__main__")"#, None),
    ] {
        let source = fixture.replace(r#"__name__ == "__main__""#, condition);
        let scope = model(
            "MOD-08.py",
            &source,
            &[
                ("main", Some(M::PublicFunctions)),
                ("", category),
                ("later", Some(M::PublicFunctions)),
            ],
        );
        assert!(scope.classes.is_empty());
        if category.is_some() {
            diagnostics(&scope, &[(2, 1)]);
            header(&scope, 1, &source, 5, &format!("if {condition}"));
            header(&scope, 2, &source, 9, "def later");
        } else {
            diagnostics(&scope, &[]);
        }
    }
}

#[test]
fn explicit_lazy_imports_resolve_final_aliases_and_obey_shadowing() {
    let fixture = include_str!("fixtures/module_regression/MOD-09A.py");
    let mut expected = vec![
        ("t", Some(M::Imports)),
        ("Marker", Some(M::Imports)),
        ("first", Some(M::Constants)),
        ("second", Some(M::Constants)),
        ("lazy", None),
        ("run", Some(M::PublicFunctions)),
        ("math_module", Some(M::Imports)),
    ];
    let scope = model("MOD-09A.py", fixture, &expected);
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[(6, 5)]);
    header(&scope, 0, fixture, 1, "lazy import typing as t");
    header(
        &scope,
        1,
        fixture,
        2,
        "lazy from typing import Final as Marker",
    );
    header(&scope, 5, fixture, 11, "def run");
    header(&scope, 6, fixture, 15, "lazy import math as math_module");
    assert_eq!(scope.elements[6].range, scope.elements[6].diagnostic);

    let source = fixture.replace(
        "def run",
        "Marker = str\nthird: Marker[int] = int(\"30\")\n\n\ndef run",
    );
    expected.splice(5..5, [("Marker", None), ("third", None)]);
    let scope = model("MOD-09A.py", &source, &expected);
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[(8, 7)]);
}

#[test]
fn lazy_modules_metadata_only_ranks_with_explicit_final() {
    let fixture = include_str!("fixtures/module_regression/MOD-09B.py");
    let mut expected = [
        ("sys", Some(M::Imports)),
        ("Final", Some(M::Imports)),
        ("__lazy_modules__", Some(M::Constants)),
        ("dependency", Some(M::Imports)),
        ("loaded_before", None),
        ("resolve", Some(M::PublicFunctions)),
    ];
    let scope = model("MOD-09B.py", fixture, &expected);
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[(3, 2)]);
    header(&scope, 2, fixture, 6, "__lazy_modules__");
    header(
        &scope,
        3,
        fixture,
        10,
        "import mod_lazy_probe_dependency as dependency",
    );

    let source = fixture.replace(": Final[tuple[str, ...]]", "");
    expected[2].1 = None;
    let scope = model("MOD-09B.py", &source, &expected);
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[]);
}

#[test]
fn lazy_imports_are_ranked_without_loading_their_dependencies() {
    let source = include_str!("fixtures/module_regression/MOD-09C.py");
    let scope = model(
        "MOD-09C.py",
        source,
        &[
            ("dependency", Some(M::Imports)),
            ("secondary", Some(M::Imports)),
            ("mod_lazy_audit_missing_dependency", Some(M::Imports)),
            ("sys", Some(M::Imports)),
            ("loaded_before", None),
            ("resolve_first", Some(M::PublicFunctions)),
            ("resolve_second", Some(M::PublicFunctions)),
            ("resolve_missing", Some(M::PublicFunctions)),
        ],
    );
    assert!(scope.classes.is_empty());
    diagnostics(&scope, &[]);
}

//! These are parser inputs, never executed by the distribution test interpreters.
use pysculpt::{ModuleCategory, ProcessingError, analyze};

fn assert_function(source: &str) {
    let scope = analyze("syntax.py", source.as_bytes()).expect("pinned Ruff syntax contract");
    let function = scope.elements.last().unwrap();
    assert_eq!(function.category, Some(ModuleCategory::PublicFunctions));
    assert_eq!(function.name.as_deref(), Some("feature"));
    assert_eq!(&source[function.diagnostic.clone()], "def feature");
}

#[test]
fn python39_relaxed_decorators_and_context_managers() {
    assert_function(include_str!("fixtures/python_syntax/py39.py"));
}

#[test]
fn python310_structural_pattern_matching() {
    assert_function(include_str!("fixtures/python_syntax/py310.py"));
}

#[test]
fn python311_exception_groups_and_starred_types() {
    assert_function(include_str!("fixtures/python_syntax/py311.py"));
}

#[test]
fn python312_type_parameters_aliases_and_fstrings() {
    let source = include_str!("fixtures/python_syntax/py312.py");
    assert_function(source);
    let scope = analyze("syntax.py", source.as_bytes()).unwrap();
    assert_eq!(
        scope.elements[0].category,
        Some(ModuleCategory::TypeAliases)
    );
}

#[test]
fn python313_type_parameter_defaults() {
    assert_function(include_str!("fixtures/python_syntax/py313.py"));
}

#[test]
fn python314_templates_and_unparenthesized_exceptions() {
    assert_function(include_str!("fixtures/python_syntax/py314.py"));
}

#[test]
fn python315_lazy_imports_unpacking_and_signed_patterns() {
    let source = include_str!("fixtures/python_syntax/py315.py");
    assert_function(source);
    let scope = analyze("syntax.py", source.as_bytes()).unwrap();
    assert_eq!(scope.elements[0].category, Some(ModuleCategory::Imports));
    assert_eq!(scope.elements[1].category, Some(ModuleCategory::Imports));
}

#[test]
fn malformed_modern_syntax_is_a_processing_error() {
    for source in [
        "type Alias[T = ] = list[T]\n",
        "def feature():\n    return t'{value'\n",
        "lazy from import item\n",
        "values = [**item for item in rows]\n",
    ] {
        assert!(
            matches!(
                analyze("invalid.py", source.as_bytes()),
                Err(ProcessingError::Syntax { .. })
            ),
            "accepted malformed syntax: {source}"
        );
    }
}

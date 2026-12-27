use std::fmt::Debug;

use pysculpt::{CanonicalOrder, ClassCategory as C, Conflict, Scope, Violation, analyze, validate};

fn assert_elements<C: Copy + Debug + Eq>(
    source: &str,
    scope: &Scope<C>,
    expected: &[(Option<&str>, Option<C>, &str)],
) {
    let actual: Vec<_> = scope
        .elements
        .iter()
        .map(|element| {
            (
                element.name.as_deref(),
                element.category,
                &source[element.diagnostic.clone()],
            )
        })
        .collect();
    assert_eq!(actual, expected, "{}", scope.qualified_name);
}

fn class_conflict(scope: &Scope<C>, preceding: usize, offending: usize) -> Violation<'_> {
    Violation::PSC001(Conflict {
        scope,
        preceding: &scope.elements[preceding],
        offending: &scope.elements[offending],
    })
}

#[test]
fn special_method_conflicts_cite_the_public_method_in_each_class() {
    use C::*;
    let source = include_str!("fixtures/method_diagnostics/MET-01.py");
    let module = analyze("MET-01.py", source.as_bytes()).unwrap();
    let [a, b, c, d, e, f] = module.classes.as_slice() else {
        panic!("expected six class scopes");
    };
    for (scope, qualified_name, name, category, fragment) in [
        (a, "A", "__new__", DunderMethods, "def __new__"),
        (b, "B", "__init__", Initializers, "def __init__"),
        (
            c,
            "C",
            "__post_init__",
            PostInitializers,
            "def __post_init__",
        ),
        (d, "D", "__str__", DunderMethods, "def __str__"),
        (e, "E", "save", PublicMethods, "def save"),
        (f, "F", "delete", PublicMethods, "def delete"),
    ] {
        assert_eq!(scope.qualified_name, qualified_name);
        assert_elements(
            source,
            scope,
            &[
                (Some("foo"), Some(PublicMethods), "def foo"),
                (Some(name), Some(category), fragment),
            ],
        );
    }

    assert_eq!(
        validate(&module, &CanonicalOrder::default()),
        [a, b, c, d].map(|scope| class_conflict(scope, 0, 1))
    );
}

#[test]
fn sync_and_async_dunders_share_the_category_after_initializers() {
    use C::*;
    let source = include_str!("fixtures/method_diagnostics/MET-02.py");
    let module = analyze("MET-02.py", source.as_bytes()).unwrap();
    let [class] = module.classes.as_slice() else {
        panic!("expected one class scope");
    };
    assert_eq!(class.qualified_name, "Example");
    assert_elements(
        source,
        class,
        &[
            (Some("__init__"), Some(Initializers), "def __init__"),
            (
                Some("__post_init__"),
                Some(PostInitializers),
                "def __post_init__",
            ),
            (Some("__new__"), Some(DunderMethods), "def __new__"),
            (Some("__repr__"), Some(DunderMethods), "def __repr__"),
            (Some("__str__"), Some(DunderMethods), "def __str__"),
            (Some("__eq__"), Some(DunderMethods), "def __eq__"),
            (Some("__iter__"), Some(DunderMethods), "def __iter__"),
            (Some("__enter__"), Some(DunderMethods), "def __enter__"),
            (
                Some("__aenter__"),
                Some(DunderMethods),
                "async def __aenter__",
            ),
            (Some("__call__"), Some(DunderMethods), "def __call__"),
            (Some("run"), Some(PublicMethods), "def run"),
            (Some("_helper"), Some(ProtectedMethods), "def _helper"),
            (Some("__internal"), Some(PrivateMethods), "def __internal"),
        ],
    );
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn nested_unicode_method_conflict_retains_qualified_scope_and_byte_spans() {
    let source = include_str!("fixtures/method_diagnostics/MET-06.py");
    let module = analyze("MET-06.py", source.as_bytes()).unwrap();
    let [outer] = module.classes.as_slice() else {
        panic!("expected one top-level class scope");
    };
    let [inner] = outer.classes.as_slice() else {
        panic!("expected one nested class scope");
    };
    assert_eq!(outer.qualified_name, "Outer");
    assert_eq!(inner.qualified_name, "Outer.Café");
    assert_elements(
        source,
        outer,
        &[(Some("Café"), Some(C::NestedClasses), "class Café")],
    );
    assert_elements(
        source,
        inner,
        &[
            (
                Some("_préparer"),
                Some(C::ProtectedMethods),
                "def _préparer",
            ),
            (Some("vérifier"), Some(C::PublicMethods), "def vérifier"),
        ],
    );
    assert_eq!(inner.elements[0].diagnostic, 38..52);
    assert_eq!(inner.elements[1].diagnostic, 86..99);
    assert_eq!(
        validate(&module, &CanonicalOrder::default()),
        [class_conflict(inner, 0, 1)]
    );
}

#[test]
fn method_attribute_assignments_have_no_declaration_identity() {
    let source = include_str!("fixtures/method_diagnostics/MET-07.py");
    let module = analyze("MET-07.py", source.as_bytes()).unwrap();
    let [class] = module.classes.as_slice() else {
        panic!("expected one class scope");
    };
    assert_eq!(class.qualified_name, "MyAdmin");
    assert_elements(
        source,
        class,
        &[
            (Some("is_married"), Some(C::PublicMethods), "def is_married"),
            (None, None, "is_married.short_description = \"Is married\""),
            (
                None,
                None,
                "is_married.admin_order_field = \"marital_status\"",
            ),
        ],
    );
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn method_attribute_assignments_preserve_the_order_witness() {
    let source = include_str!("fixtures/method_diagnostics/MET-08.py");
    let module = analyze("MET-08.py", source.as_bytes()).unwrap();
    let [class] = module.classes.as_slice() else {
        panic!("expected one class scope");
    };
    assert_eq!(class.qualified_name, "MyAdmin");
    assert_elements(
        source,
        class,
        &[
            (Some("is_married"), Some(C::PublicMethods), "def is_married"),
            (None, None, "is_married.short_description = \"Is married\""),
            (
                None,
                None,
                "is_married.admin_order_field = \"marital_status\"",
            ),
            (
                Some("list_display"),
                Some(C::ClassVariables),
                "list_display",
            ),
        ],
    );
    assert_eq!(
        validate(&module, &CanonicalOrder::default()),
        [class_conflict(class, 0, 3)]
    );
}

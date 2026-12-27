use ClassCategory::*;
use pysculpt::{
    CanonicalOrder, ClassCategory, ModuleCategory, Scope, Span, Violation, analyze, validate,
};

type Declaration<'a> = (usize, &'a str, Option<ClassCategory>);

type ExpectedConflict<'a> = (&'a str, usize, usize, Span, Span);

fn analyze_fixture(name: &str, source: &str) -> Scope<ModuleCategory> {
    analyze(name, source.as_bytes()).unwrap_or_else(|error| panic!("{name}: {error:?}"))
}

fn line_at(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
        + 1
}

fn assert_classification(
    source: &str,
    module: &Scope<ModuleCategory>,
    expected: &[(&str, &[Declaration<'_>])],
) {
    assert_eq!(
        module.classes.len(),
        expected.len(),
        "{}",
        module.qualified_name
    );
    for (class, (qualified_name, declarations)) in module.classes.iter().zip(expected) {
        assert_eq!(&class.qualified_name, qualified_name);
        let actual: Vec<_> = class
            .elements
            .iter()
            .map(|element| {
                (
                    line_at(source, element.diagnostic.start),
                    element.name.as_deref().unwrap(),
                    element.category,
                )
            })
            .collect();
        assert_eq!(
            actual, *declarations,
            "{}: {qualified_name}",
            module.qualified_name
        );
    }
}

fn assert_class_order(
    source: &str,
    module: &Scope<ModuleCategory>,
    expected: &[ExpectedConflict<'_>],
) {
    let actual: Vec<_> = validate(module, &CanonicalOrder::default())
        .into_iter()
        .filter_map(|violation| match violation {
            Violation::PSC001(hit) => Some((
                hit.scope.qualified_name.as_str(),
                line_at(source, hit.offending.diagnostic.start),
                line_at(source, hit.preceding.diagnostic.start),
                hit.offending.diagnostic.clone(),
                hit.preceding.diagnostic.clone(),
            )),
            // The property fixtures specify class order (PSC001).
            Violation::PSC002(_) => None,
        })
        .collect();
    assert_eq!(actual, expected, "{}", module.qualified_name);
}

#[test]
fn property_pair_before_classmethod() {
    let source = include_str!("fixtures/property_regression/PROP-01.py");
    let module = analyze_fixture("PROP-01.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "Foo",
            &[
                (2, "__ACLASSATTR", Some(Constants)),
                (4, "__init__", Some(Initializers)),
                (8, "n", Some(Properties)),
                (13, "n", Some(Properties)),
                (18, "a_classattr", Some(ClassMethods)),
            ],
        )],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn two_independent_property_pairs() {
    let source = include_str!("fixtures/property_regression/PROP-02.py");
    let module = analyze_fixture("PROP-02.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "LogMessage",
            &[
                (3, "package", Some(Properties)),
                (7, "package", Some(Properties)),
                (11, "message", Some(Properties)),
                (15, "message", Some(Properties)),
            ],
        )],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn property_accessors_override_visibility() {
    let source = include_str!("fixtures/property_regression/PROP-03.py");
    let module = analyze_fixture("PROP-03.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "Foo",
            &[
                (2, "__str__", Some(DunderMethods)),
                (6, "bar", Some(Properties)),
                (10, "bar", Some(Properties)),
                (14, "bar", Some(Properties)),
                (18, "_bar", Some(Properties)),
                (22, "_bar", Some(Properties)),
                (26, "_bar", Some(Properties)),
                (30, "__bar", Some(Properties)),
                (34, "__bar", Some(Properties)),
                (38, "__bar", Some(Properties)),
                (42, "_egg", Some(StaticMethods)),
            ],
        )],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn aliased_cached_properties_and_accessor_chain() {
    let source = include_str!("fixtures/property_regression/PROP-04.py");
    let module = analyze_fixture("PROP-04.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "Service",
            &[
                (7, "cached_alias", Some(Properties)),
                (11, "cached_qualified", Some(Properties)),
                (15, "value", Some(Properties)),
                (19, "value", Some(Properties)),
                (23, "value", Some(Properties)),
                (27, "value", Some(Properties)),
                (30, "run", Some(PublicMethods)),
            ],
        )],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn each_misordered_accessor_cites_public_method() {
    let source = include_str!("fixtures/property_regression/PROP-05.py");
    let module = analyze_fixture("PROP-05.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "Service",
            &[
                (2, "run", Some(PublicMethods)),
                (6, "value", Some(Properties)),
                (10, "value", Some(Properties)),
                (14, "value", Some(Properties)),
            ],
        )],
    );
    assert_class_order(
        source,
        &module,
        &[
            ("Service", 6, 2, 66..75, 19..26),
            ("Service", 10, 2, 133..142, 19..26),
            ("Service", 14, 2, 217..226, 19..26),
        ],
    );
}

#[test]
fn misordered_qualified_cached_property_cites_public_method() {
    let source = include_str!("fixtures/property_regression/PROP-06.py");
    let module = analyze_fixture("PROP-06.py", source);
    assert_classification(
        source,
        &module,
        &[(
            "Service",
            &[
                (5, "run", Some(PublicMethods)),
                (9, "cached_value", Some(Properties)),
            ],
        )],
    );
    assert_class_order(source, &module, &[("Service", 9, 5, 101..117, 44..51)]);
}

#[test]
fn unrelated_setter_uses_method_visibility() {
    let source = include_str!("fixtures/property_regression/PROP-07.py");
    let module = analyze_fixture("PROP-07.py", source);
    assert_classification(
        source,
        &module,
        &[
            ("CustomDecorator", &[(2, "setter", Some(PublicMethods))]),
            ("Service", &[(11, "action", Some(PublicMethods))]),
        ],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn reassignment_invalidates_property_binding() {
    let source = include_str!("fixtures/property_regression/PROP-08.py");
    let module = analyze_fixture("PROP-08.py", source);
    assert_classification(
        source,
        &module,
        &[
            ("CustomDecorator", &[(2, "setter", Some(PublicMethods))]),
            (
                "Service",
                &[
                    (8, "value", Some(Properties)),
                    (11, "value", Some(ClassVariables)),
                    (14, "value", Some(PublicMethods)),
                ],
            ),
        ],
    );
    assert_class_order(source, &module, &[("Service", 11, 8, 145..150, 106..115)]);
}

#[test]
fn base_class_property_accessor_is_outside_binding_resolution() {
    let source = include_str!("fixtures/property_regression/PROP-10.py");
    let module = analyze_fixture("PROP-10.py", source);
    assert_classification(
        source,
        &module,
        &[
            ("Base", &[(3, "value", Some(Properties))]),
            ("Child", &[(9, "value", Some(PublicMethods))]),
        ],
    );
    assert_class_order(source, &module, &[]);
}

#[test]
fn property_and_staticmethod_conflict_is_unknown() {
    let source = include_str!("fixtures/property_regression/PROP-11.py");
    let module = analyze_fixture("PROP-11.py", source);
    assert_classification(source, &module, &[("Service", &[(4, "value", None)])]);
    assert_class_order(source, &module, &[]);
}

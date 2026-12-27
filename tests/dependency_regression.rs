use std::ops::Range;

use pysculpt::{
    CanonicalOrder, ClassCategory as C, Conflict, ModuleCategory as M, Order, Scope, Violation,
    analyze, validate,
};

fn assert_declarations<C: Copy + std::fmt::Debug + Eq>(
    scope: &Scope<C>,
    expected: &[(&str, C, Range<usize>)],
) {
    let actual: Vec<_> = scope
        .elements
        .iter()
        .map(|element| {
            (
                element.name.as_deref(),
                element.category,
                element.diagnostic.clone(),
            )
        })
        .collect();
    let expected: Vec<_> = expected
        .iter()
        .map(|(name, category, span)| (Some(*name), Some(*category), span.clone()))
        .collect();
    assert_eq!(actual, expected, "{}", scope.qualified_name);
}

fn assert_class_case(
    file: &str,
    source: &str,
    class_name: &str,
    declarations: [(&str, C, Range<usize>); 2],
    violates: bool,
) -> Scope<M> {
    let module = analyze(file, source.as_bytes()).unwrap();
    assert_eq!(module.qualified_name, file);
    let [class] = module.classes.as_slice() else {
        panic!("{file}: expected one top-level class");
    };
    assert_eq!(class.qualified_name, class_name, "{file}");
    assert_declarations(
        &module,
        &[(class_name, M::Classes, 0..6 + class_name.len())],
    );
    assert_declarations(class, &declarations);

    let nested_scopes: Vec<_> = class
        .classes
        .iter()
        .map(|scope| scope.qualified_name.as_str())
        .collect();
    let expected_nested_scopes: Vec<_> = declarations
        .iter()
        .filter(|(_, category, _)| *category == C::NestedClasses)
        .map(|(name, _, _)| format!("{class_name}.{name}"))
        .collect();
    assert_eq!(nested_scopes, expected_nested_scopes, "{file}");

    let expected = violates.then(|| {
        Violation::PSC001(Conflict {
            scope: class,
            preceding: &class.elements[0],
            offending: &class.elements[1],
        })
    });
    let hits = validate(&module, &CanonicalOrder::default());
    assert_eq!(hits.as_slice(), expected.as_slice(), "{file}");
    module
}

#[test]
fn dependent_class_attributes_are_class_variables_under_both_orders() {
    use C::*;
    let module = assert_class_case(
        "DEP-01.py",
        include_str!("fixtures/dependency_regression/DEP-01.py"),
        "T",
        [
            ("_d", ClassVariables, 13..15),
            ("M", ClassVariables, 26..27),
        ],
        false,
    );
    let order = CanonicalOrder {
        class: Order::<C>::from_groups(&[
            &[Constants],
            &[ClassVariables, Slots, EnumMembers],
            &[NestedClasses],
            &[Initializers, PostInitializers],
            &[DunderMethods],
            &[Properties],
            &[PublicMethods],
            &[ProtectedMethods, PrivateMethods],
            &[ClassMethods, StaticMethods],
        ])
        .unwrap(),
        ..CanonicalOrder::default()
    };
    assert_eq!(validate(&module, &order), []);
}

#[test]
fn nested_class_call_remains_a_class_variable() {
    assert_class_case(
        "DEP-02.py",
        include_str!("fixtures/dependency_regression/DEP-02.py"),
        "Service",
        [
            ("Config", C::NestedClasses, 19..31),
            ("config", C::ClassVariables, 51..57),
        ],
        true,
    );
}

#[test]
fn method_reference_assignment_remains_a_class_variable() {
    assert_class_case(
        "DEP-03.py",
        include_str!("fixtures/dependency_regression/DEP-03.py"),
        "Service",
        [
            ("run", C::PublicMethods, 19..26),
            ("callback", C::ClassVariables, 52..60),
        ],
        true,
    );
}

#[test]
fn local_decorator_preserves_public_method_category() {
    assert_class_case(
        "DEP-04.py",
        include_str!("fixtures/dependency_regression/DEP-04.py"),
        "Service",
        [
            ("_decorate", C::ProtectedMethods, 19..32),
            ("run", C::PublicMethods, 80..87),
        ],
        true,
    );
}

#[test]
fn default_argument_call_preserves_method_order_conflict() {
    assert_class_case(
        "DEP-05.py",
        include_str!("fixtures/dependency_regression/DEP-05.py"),
        "Service",
        [
            ("_factory", C::ProtectedMethods, 19..31),
            ("run", C::PublicMethods, 58..65),
        ],
        true,
    );
}

#[test]
fn annotation_call_preserves_method_order_conflict() {
    assert_class_case(
        "DEP-06.py",
        include_str!("fixtures/dependency_regression/DEP-06.py"),
        "Service",
        [
            ("_annotation_type", C::ProtectedMethods, 19..39),
            ("run", C::PublicMethods, 67..74),
        ],
        true,
    );
}

#[test]
fn local_base_call_preserves_nested_class_category() {
    assert_class_case(
        "DEP-07.py",
        include_str!("fixtures/dependency_regression/DEP-07.py"),
        "Service",
        [
            ("_base", C::ProtectedMethods, 19..28),
            ("Config", C::NestedClasses, 59..71),
        ],
        true,
    );
}

#[test]
fn final_initialized_by_earlier_function_remains_a_module_constant() {
    let source = include_bytes!("fixtures/dependency_regression/DEP-08.py");
    let module = analyze("DEP-08.py", source).unwrap();
    assert_eq!(module.qualified_name, "DEP-08.py");
    assert!(module.classes.is_empty());
    assert_declarations(
        &module,
        &[
            ("Final", M::Imports, 0..24),
            ("build", M::PublicFunctions, 27..36),
            ("DEFAULT", M::Constants, 56..63),
        ],
    );
    assert_eq!(
        validate(&module, &CanonicalOrder::default()),
        [Violation::PSC002(Conflict {
            scope: &module,
            preceding: &module.elements[1],
            offending: &module.elements[2],
        })],
    );
}

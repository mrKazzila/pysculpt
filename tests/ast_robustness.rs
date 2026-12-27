use std::{fmt::Debug, ops::Range};

use pysculpt::{
    CanonicalOrder, ClassCategory as C, Conflict, ModuleCategory as M, Scope, Violation, analyze,
    validate,
};

// Exercise both checkout styles on every platform.
fn newline_variants(source: &str) -> [String; 2] {
    let lf = source.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    [lf, crlf]
}

fn span_on_line(source: &str, line: usize, text: &str) -> Range<usize> {
    let line_start: usize = source
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let line_text = source[line_start..].lines().next().expect("expected line");
    let start = line_start + line_text.find(text).expect("expected diagnostic text");
    start..start + text.len()
}

fn analyze_fixture(file: &str, source: &str) -> Scope<M> {
    let module = analyze(file, source.as_bytes()).expect(file);
    assert_eq!(module.qualified_name, file);
    module
}

fn assert_elements<C: Copy + Debug + Eq>(
    source: &str,
    scope: &Scope<C>,
    expected: &[(usize, Option<&str>, Option<C>)],
) {
    let actual: Vec<_> = scope
        .elements
        .iter()
        .map(|element| {
            let line = source[..element.range.start].matches('\n').count() + 1;
            (line, element.name.as_deref(), element.category)
        })
        .collect();
    assert_eq!(actual, expected, "{}", scope.qualified_name);
}

fn unranked<C>(line: usize) -> (usize, Option<&'static str>, Option<C>) {
    (line, None, None)
}

fn declaration<C>(line: usize, name: &str, category: C) -> (usize, Option<&str>, Option<C>) {
    (line, Some(name), Some(category))
}

fn only_class<'a>(source: &str, module: &'a Scope<M>, name: &str) -> &'a Scope<C> {
    assert_elements(source, module, &[declaration(1, name, M::Classes)]);
    let [class] = module.classes.as_slice() else {
        panic!("{}: expected one top-level class", module.qualified_name);
    };
    assert_eq!(class.qualified_name, name);
    class
}

#[test]
fn tuple_unpacking_after_call_is_unranked() {
    let source = include_str!("fixtures/ast_robustness/AST-01.py");
    let module = analyze_fixture("AST-01.py", source);
    let class = only_class(source, &module, "Foo");

    assert_elements(source, class, &[unranked(2), unranked(3)]);
    assert!(class.classes.is_empty());
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn complex_assignment_targets_have_no_declaration_identity() {
    let source = include_str!("fixtures/ast_robustness/AST-02.py");
    let module = analyze_fixture("AST-02.py", source);
    let class = only_class(source, &module, "Example");

    assert_elements(source, class, &[2, 3, 4, 6, 8, 9, 11, 12, 14].map(unranked));
    assert!(class.classes.is_empty());
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn unknown_assignments_preserve_class_order_witness() {
    for source in newline_variants(include_str!("fixtures/ast_robustness/AST-03.py")) {
        let source = source.as_str();
        let module = analyze_fixture("AST-03.py", source);
        let class = only_class(source, &module, "Service");

        assert_elements(
            source,
            class,
            &[
                declaration(2, "run", C::PublicMethods),
                unranked(5),
                unranked(6),
                unranked(7),
                declaration(9, "value", C::ClassVariables),
            ],
        );
        assert!(class.classes.is_empty());
        assert_eq!(
            class.elements[0].diagnostic,
            span_on_line(source, 2, "def run"),
            "preceding span"
        );
        assert_eq!(
            class.elements[4].diagnostic,
            span_on_line(source, 9, "value"),
            "offending span"
        );
        assert_eq!(
            validate(&module, &CanonicalOrder::default()),
            [Violation::PSC001(Conflict {
                scope: class,
                preceding: &class.elements[0],
                offending: &class.elements[4],
            })],
        );
    }
}

#[test]
fn ellipsis_and_pass_are_unnamed_class_elements() {
    let source = include_str!("fixtures/ast_robustness/AST-04.py");
    let module = analyze_fixture("AST-04.py", source);

    assert_elements(
        source,
        &module,
        &[
            declaration(1, "Empty", M::Classes),
            declaration(5, "Passed", M::Classes),
        ],
    );
    let [empty, passed] = module.classes.as_slice() else {
        panic!("expected exactly two top-level classes");
    };
    assert_eq!(empty.qualified_name, "Empty");
    assert_eq!(passed.qualified_name, "Passed");
    assert_elements(source, empty, &[unranked(2)]);
    assert_elements(source, passed, &[unranked(6)]);
    assert!(empty.classes.is_empty());
    assert!(passed.classes.is_empty());
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn docstring_and_other_literal_expressions_are_unnamed_and_unranked() {
    let source = include_str!("fixtures/ast_robustness/AST-05.py");
    let module = analyze_fixture("AST-05.py", source);
    let class = only_class(source, &module, "Example");

    assert_elements(
        source,
        class,
        &[
            unranked(2),
            declaration(4, "value", C::ClassVariables),
            unranked(6),
            unranked(8),
            unranked(9),
            unranked(10),
            unranked(11),
            declaration(13, "run", C::PublicMethods),
        ],
    );
    assert!(class.classes.is_empty());
    assert_eq!(validate(&module, &CanonicalOrder::default()), []);
}

#[test]
fn control_flow_bodies_are_excluded_and_preserve_class_order_witness() {
    for source in newline_variants(include_str!("fixtures/ast_robustness/AST-06.py")) {
        let source = source.as_str();
        let module = analyze_fixture("AST-06.py", source);
        let class = only_class(source, &module, "Service");

        assert_elements(
            source,
            class,
            &[
                declaration(2, "run", C::PublicMethods),
                unranked(5),
                unranked(8),
                unranked(11),
                unranked(14),
                unranked(19),
                unranked(22),
                declaration(26, "value", C::ClassVariables),
            ],
        );
        assert!(class.classes.is_empty());
        assert_eq!(
            class.elements[0].diagnostic,
            span_on_line(source, 2, "def run"),
            "preceding span"
        );
        assert_eq!(
            class.elements[7].diagnostic,
            span_on_line(source, 26, "value"),
            "offending span"
        );
        assert_eq!(
            validate(&module, &CanonicalOrder::default()),
            [Violation::PSC001(Conflict {
                scope: class,
                preceding: &class.elements[0],
                offending: &class.elements[7],
            })],
        );
    }
}

#[test]
fn only_direct_nested_class_contributes_an_independent_order_conflict() {
    for source in newline_variants(include_str!("fixtures/ast_robustness/AST-07.py")) {
        let source = source.as_str();
        let module = analyze_fixture("AST-07.py", source);
        let outer = only_class(source, &module, "Outer");

        assert_elements(
            source,
            outer,
            &[
                unranked(2),
                declaration(9, "Visible", C::NestedClasses),
                declaration(15, "execute", C::PublicMethods),
            ],
        );
        let [visible] = outer.classes.as_slice() else {
            panic!("expected exactly one nested class");
        };
        assert_eq!(visible.qualified_name, "Outer.Visible");
        assert!(visible.classes.is_empty());
        assert_elements(
            source,
            visible,
            &[
                declaration(10, "run", C::PublicMethods),
                declaration(13, "value", C::ClassVariables),
            ],
        );
        assert_eq!(
            visible.elements[0].diagnostic,
            span_on_line(source, 10, "def run"),
            "preceding span"
        );
        assert_eq!(
            visible.elements[1].diagnostic,
            span_on_line(source, 13, "value"),
            "offending span"
        );
        assert_eq!(
            validate(&module, &CanonicalOrder::default()),
            [Violation::PSC001(Conflict {
                scope: visible,
                preceding: &visible.elements[0],
                offending: &visible.elements[1],
            })],
        );
    }
}

#[test]
fn unknown_module_statements_preserve_module_order_witness() {
    for source in newline_variants(include_str!("fixtures/ast_robustness/AST-08.py")) {
        let source = source.as_str();
        let module = analyze_fixture("AST-08.py", source);

        assert_elements(
            source,
            &module,
            &[
                declaration(1, "run", M::PublicFunctions),
                unranked(5),
                unranked(6),
                unranked(8),
                unranked(9),
                unranked(11),
                unranked(13),
                declaration(16, "VALUE", M::Constants),
            ],
        );
        assert!(module.classes.is_empty());
        assert_eq!(
            module.elements[0].diagnostic,
            span_on_line(source, 1, "def run"),
            "preceding span"
        );
        assert_eq!(
            module.elements[7].diagnostic,
            span_on_line(source, 16, "VALUE"),
            "offending span"
        );
        assert_eq!(
            validate(&module, &CanonicalOrder::default()),
            [Violation::PSC002(Conflict {
                scope: &module,
                preceding: &module.elements[0],
                offending: &module.elements[7],
            })],
        );
    }
}

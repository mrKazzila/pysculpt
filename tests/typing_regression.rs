use pysculpt::{
    CanonicalOrder, ClassCategory as C, Conflict, Element, ModuleCategory as M, Scope, Span,
    Violation, analyze, validate,
};

fn assert_elements<C: Copy + Eq + std::fmt::Debug>(
    scope: &Scope<C>,
    expected: &[(Option<&str>, Option<C>)],
) {
    let actual: Vec<_> = scope
        .elements
        .iter()
        .map(|element| (element.name.as_deref(), element.category))
        .collect();
    assert_eq!(actual, expected, "{}", scope.qualified_name);
}

fn module(file: &str, source: &str, expected: &[(Option<&str>, Option<M>)]) -> Scope<M> {
    let model = analyze(file, source.as_bytes()).unwrap();
    assert_eq!(model.qualified_name, file);
    assert_eq!(model.range, 0..source.len());
    assert_elements(&model, expected);
    model
}

fn assert_scopes(model: &Scope<M>, expected: &[&str]) {
    let names: Vec<_> = model
        .classes
        .iter()
        .map(|class| {
            assert!(class.classes.is_empty(), "{}", class.qualified_name);
            class.qualified_name.as_str()
        })
        .collect();
    assert_eq!(names, expected);
}

fn assert_diagnostics(model: &Scope<M>, expected: &[Violation<'_>]) {
    assert_eq!(validate(model, &CanonicalOrder::default()), expected);
}

fn assert_header<C>(source: &str, element: &Element<C>, line: usize, column: usize, text: &str) {
    let line_start: usize = source
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let start = line_start + column - 1;
    assert_eq!(element.diagnostic, start..start + text.len());
    assert_eq!(&source[element.diagnostic.clone()], text);
}

fn statement(source: &str, start_line: usize, end_line: usize) -> Span {
    let start: usize = source
        .split_inclusive('\n')
        .take(start_line - 1)
        .map(str::len)
        .sum::<usize>()
        + source.lines().nth(start_line - 1).unwrap().len()
        - source
            .lines()
            .nth(start_line - 1)
            .unwrap()
            .trim_start()
            .len();
    let end = source
        .split_inclusive('\n')
        .take(end_line)
        .map(str::len)
        .sum::<usize>()
        - 1;
    start..end
}

fn assert_group<C>(source: &str, group: &Element<C>, lines: &[(usize, usize)]) {
    let expected: Vec<_> = lines
        .iter()
        .map(|&(start, end)| statement(source, start, end))
        .collect();
    assert_eq!(group.constituents, expected);
    assert_eq!(
        group.range,
        expected.first().unwrap().start..expected.last().unwrap().end
    );
}

#[test]
fn explicit_and_modern_aliases_have_declaration_header_spans() {
    let source = include_str!("fixtures/typing_regression/TYP-01A.py");
    let model = module(
        "TYP-01A.py",
        source,
        &[
            (Some("typing"), Some(M::Imports)),
            (Some("Alias"), Some(M::Imports)),
            (Some("Explicit"), Some(M::TypeAliases)),
            (Some("Qualified"), Some(M::TypeAliases)),
            (Some("Implicit"), None),
            (Some("Modern"), Some(M::TypeAliases)),
            (Some("Tree"), Some(M::TypeAliases)),
            (Some("Result"), Some(M::TypeAliases)),
        ],
    );
    for (element, (line, header)) in model.elements[2..].iter().zip([
        (6, "Explicit"),
        (7, "Qualified"),
        (9, "Implicit"),
        (11, "type Modern"),
        (12, "type Tree"),
        (13, "type Result"),
    ]) {
        assert_header(source, element, line, 1, header);
        assert_eq!(element.range, statement(source, line, line));
    }
    assert_scopes(&model, &[]);
    assert_diagnostics(&model, &[]);
}

#[test]
fn eager_and_lazy_aliases_share_the_class_as_order_witness() {
    let source = include_str!("fixtures/typing_regression/TYP-01B.py");
    let model = module(
        "TYP-01B.py",
        source,
        &[
            (Some("annotations"), None),
            (Some("TypeAlias"), Some(M::Imports)),
            (Some("User"), Some(M::Classes)),
            (Some("Users"), Some(M::TypeAliases)),
            (Some("ModernUsers"), Some(M::TypeAliases)),
        ],
    );
    assert_scopes(&model, &["User"]);
    assert_elements(&model.classes[0], &[(None, None)]);
    let user = &model.elements[2];
    let eager = &model.elements[3];
    let lazy = &model.elements[4];
    assert_header(source, user, 6, 1, "class User");
    assert_header(source, eager, 10, 1, "Users");
    assert_header(source, lazy, 12, 1, "type ModernUsers");
    assert_diagnostics(
        &model,
        &[eager, lazy].map(|offending| {
            Violation::PSC002(Conflict {
                scope: &model,
                offending,
                preceding: user,
            })
        }),
    );
}

#[test]
fn rebinding_an_imported_type_alias_marker_changes_only_later_annotations() {
    let source = include_str!("fixtures/typing_regression/TYP-01C.py");
    let model = module(
        "TYP-01C.py",
        source,
        &[
            (Some("Alias"), Some(M::Imports)),
            (Some("Before"), Some(M::TypeAliases)),
            (Some("Alias"), None),
            (Some("After"), None),
        ],
    );
    assert_header(source, &model.elements[2], 6, 1, "Alias");
    assert_header(source, &model.elements[3], 8, 1, "After");
    assert_scopes(&model, &[]);
    assert_diagnostics(&model, &[]);
}

#[test]
fn typing_parameter_and_type_factories_remain_unclassified() {
    let params = module(
        "TYP-02.py",
        include_str!("fixtures/typing_regression/TYP-02.py"),
        &[
            (None, Some(M::Imports)),
            (Some("Parameters"), Some(M::Imports)),
            (Some("T"), None),
            (Some("P"), None),
            (Some("Ts"), None),
            (Some("DefaultT"), None),
            (Some("User"), Some(M::Classes)),
            (Some("BoundT"), None),
            (Some("invoke"), Some(M::PublicFunctions)),
            (Some("pack"), Some(M::PublicFunctions)),
        ],
    );
    let factories = module(
        "TYP-03.py",
        include_str!("fixtures/typing_regression/TYP-03.py"),
        &[
            (Some("Nominal"), Some(M::Imports)),
            (Some("AliasFactory"), Some(M::Imports)),
            (Some("UserId"), None),
            (Some("Identifier"), None),
            (Some("User"), Some(M::Classes)),
            (Some("UserKey"), None),
            (Some("Users"), None),
        ],
    );
    for model in [&params, &factories] {
        assert_scopes(model, &["User"]);
        assert_elements(&model.classes[0], &[(None, None)]);
        assert_diagnostics(model, &[]);
    }
}

#[test]
fn modern_generic_headers_and_class_scoped_alias_preserve_class_order() {
    let source = include_str!("fixtures/typing_regression/TYP-04.py");
    let model = module(
        "TYP-04.py",
        source,
        &[
            (Some("Pair"), Some(M::TypeAliases)),
            (Some("Variadic"), Some(M::TypeAliases)),
            (Some("Container"), Some(M::Classes)),
            (Some("identity"), Some(M::PublicFunctions)),
        ],
    );
    for (element, (line, end, header)) in model.elements.iter().zip([
        (1, 1, "type Pair"),
        (3, 3, "type Variadic"),
        (6, 12, "class Container"),
        (15, 16, "def identity"),
    ]) {
        assert_header(source, element, line, 1, header);
        assert_eq!(element.range, statement(source, line, end));
    }
    assert_scopes(&model, &["Container"]);
    let class = &model.classes[0];
    assert_elements(
        class,
        &[
            (Some("Value"), None),
            (Some("get"), Some(C::PublicMethods)),
            (Some("value"), Some(C::ClassVariables)),
        ],
    );
    assert_header(source, &class.elements[0], 7, 5, "type Value");
    assert_class_conflict(&model, class, source, (2, 12, "value"), (1, 9, "def get"));
}

fn assert_class_conflict(
    model: &Scope<M>,
    class: &Scope<C>,
    source: &str,
    (offending, line, header): (usize, usize, &str),
    (preceding, preceding_line, preceding_header): (usize, usize, &str),
) {
    let offending = &class.elements[offending];
    let preceding = &class.elements[preceding];
    assert_header(source, offending, line, 5, header);
    assert_header(source, preceding, preceding_line, 5, preceding_header);
    assert_diagnostics(
        model,
        &[Violation::PSC001(Conflict {
            scope: class,
            offending,
            preceding,
        })],
    );
}

#[test]
fn overload_implementation_and_signatures_keep_individual_spans() {
    let source = include_str!("fixtures/typing_regression/TYP-05A.py");
    let model = module(
        "TYP-05A.py",
        source,
        &[
            (None, Some(M::Imports)),
            (Some("Parser"), Some(M::Classes)),
            (Some("encode"), Some(M::PublicFunctions)),
        ],
    );
    assert_scopes(&model, &["Parser"]);
    let class = &model.classes[0];
    assert_elements(
        class,
        &[
            (Some("parse"), Some(C::ClassMethods)),
            (Some("run"), Some(C::PublicMethods)),
        ],
    );
    let encode = &model.elements[2];
    assert_header(source, encode, 22, 1, "def encode");
    assert_group(source, encode, &[(21, 22), (25, 26), (29, 30)]);
    assert_group(source, &class.elements[0], &[(5, 7), (9, 11), (13, 15)]);
    assert_class_conflict(
        &model,
        class,
        source,
        (1, 17, "def run"),
        (0, 7, "def parse"),
    );
}

#[test]
fn a_signature_after_its_implementation_starts_an_equal_rank_group() {
    let source = "from typing import overload\n@overload\ndef run(x: str): ...\ndef run(x): return x\n@overload\ndef run(x: int): ...\n";
    let model = module(
        "late.py",
        source,
        &[
            (Some("overload"), Some(M::Imports)),
            (Some("run"), Some(M::PublicFunctions)),
            (Some("run"), Some(M::PublicFunctions)),
        ],
    );
    assert_scopes(&model, &[]);
    assert_group(source, &model.elements[1], &[(2, 3), (4, 4)]);
    assert_group(source, &model.elements[2], &[(5, 6)]);
    assert_header(source, &model.elements[1], 3, 1, "def run");
    assert_header(source, &model.elements[2], 6, 1, "def run");
    assert_diagnostics(&model, &[]);
}

#[test]
fn api_ranks_signature_only_groups_in_stub_source() {
    let source = include_str!("fixtures/typing_regression/TYP-05B.pyi");
    let model = module(
        "TYP-05B.pyi",
        source,
        &[
            (Some("overload"), Some(M::Imports)),
            (Some("Parser"), Some(M::Classes)),
            (Some("parse"), Some(M::PublicFunctions)),
        ],
    );
    assert_scopes(&model, &["Parser"]);
    let class = &model.classes[0];
    assert_elements(
        class,
        &[
            (Some("parse"), Some(C::ClassMethods)),
            (Some("run"), Some(C::PublicMethods)),
        ],
    );
    let parse = &model.elements[2];
    assert_group(source, parse, &[(16, 17), (20, 21)]);
    assert_group(source, &class.elements[0], &[(5, 7), (9, 11)]);
    assert_header(source, parse, 17, 1, "def parse");
    assert_class_conflict(
        &model,
        class,
        source,
        (1, 13, "def run"),
        (0, 7, "def parse"),
    );
}

#[test]
fn protocol_members_are_checked_and_only_direct_typed_dict_base_is_a_schema() {
    let source = include_str!("fixtures/typing_regression/TYP-06.py");
    let model = module(
        "TYP-06.py",
        source,
        &[
            (None, Some(M::Imports)),
            (Some("Reader"), None),
            (Some("Payload"), Some(M::Schemas)),
            (Some("FunctionalPayload"), None),
        ],
    );
    assert_scopes(&model, &["Reader", "Payload"]);
    let reader = &model.classes[0];
    assert_elements(
        reader,
        &[
            (Some("read"), Some(C::PublicMethods)),
            (Some("closed"), Some(C::Properties)),
        ],
    );
    assert_elements(
        &model.classes[1],
        &[
            (Some("id"), Some(C::ClassVariables)),
            (Some("name"), Some(C::ClassVariables)),
            (Some("revision"), Some(C::ClassVariables)),
        ],
    );
    assert_class_conflict(
        &model,
        reader,
        source,
        (1, 16, "def closed"),
        (0, 13, "def read"),
    );
}

#[test]
fn type_checking_blocks_do_not_contribute_elements_or_reset_the_module_witness() {
    let source = include_str!("fixtures/typing_regression/TYP-07.py");
    let model = module(
        "TYP-07.py",
        source,
        &[
            (Some("annotations"), None),
            (Some("Final"), Some(M::Imports)),
            (Some("CHECK"), Some(M::Imports)),
            (None, None),
            (Some("serialize"), Some(M::PublicFunctions)),
            (None, None),
            (Some("LIMIT"), Some(M::Constants)),
        ],
    );
    assert_scopes(&model, &[]);
    let serialize = &model.elements[4];
    let limit = &model.elements[6];
    assert_header(source, &model.elements[3], 7, 1, "if CHECK");
    assert_header(source, &model.elements[5], 15, 1, "if CHECK");
    assert_header(source, serialize, 11, 1, "def serialize");
    assert_header(source, limit, 25, 1, "LIMIT");
    assert_diagnostics(
        &model,
        &[Violation::PSC002(Conflict {
            scope: &model,
            offending: limit,
            preceding: serialize,
        })],
    );
}

#[test]
fn outer_typing_qualifiers_and_structural_decorators_control_member_categories() {
    let source = include_str!("fixtures/typing_regression/TYP-08A.py");
    let model = module(
        "TYP-08A.py",
        source,
        &[
            (None, Some(M::Imports)),
            (Some("ExtFinal"), Some(M::Imports)),
            (Some("ExtAlias"), Some(M::Imports)),
            (Some("override"), Some(M::Imports)),
            (Some("LegacyAlias"), Some(M::TypeAliases)),
            (Some("max_requests"), Some(M::Constants)),
            (Some("Parent"), Some(M::Classes)),
            (Some("Child"), None),
        ],
    );
    assert_scopes(&model, &["Parent", "Child"]);
    assert_elements(&model.classes[0], &[(Some("name"), Some(C::Properties))]);
    let child = &model.classes[1];
    assert_elements(
        child,
        &[
            (Some("limit"), Some(C::Constants)),
            (Some("budget"), Some(C::ClassVariables)),
            (Some("plain"), Some(C::Constants)),
            (Some("name"), Some(C::Properties)),
            (Some("build"), Some(C::ClassMethods)),
            (Some("run"), Some(C::PublicMethods)),
        ],
    );
    assert_class_conflict(
        &model,
        child,
        source,
        (5, 34, "def run"),
        (4, 31, "def build"),
    );
}

#[test]
fn dataclass_transform_does_not_infer_the_category_of_a_decorated_class() {
    let source = include_str!("fixtures/typing_regression/TYP-08B.py");
    let model = module(
        "TYP-08B.py",
        source,
        &[
            (Some("dataclass"), Some(M::Imports)),
            (Some("transform"), Some(M::Imports)),
            (Some("record"), Some(M::PublicFunctions)),
            (Some("Record"), None),
        ],
    );
    assert_scopes(&model, &["Record"]);
    assert_elements(
        &model.classes[0],
        &[
            (Some("value"), Some(C::ClassVariables)),
            (Some("get"), Some(C::PublicMethods)),
        ],
    );
    assert_header(source, &model.elements[2], 6, 1, "def record");
    assert_header(source, &model.elements[3], 11, 1, "class Record");
    assert_diagnostics(&model, &[]);
}

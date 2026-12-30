use ClassCategory::*;
use ModuleCategory::Classes;
use pysculpt::{
    CanonicalOrder, ClassCategory, ModuleCategory, Order, Scope, Violation, analyze, validate,
};
use std::ops::Range;

type Member<'a> = (&'a str, ClassCategory);
type Body<'a> = (&'a str, Option<ModuleCategory>, &'a [Member<'a>]);
type Position<'a> = (&'a str, ClassCategory, usize, usize, Range<usize>);
type Diagnostic<'a> = (&'a str, Position<'a>, Position<'a>);

const REGULAR: Option<ModuleCategory> = Some(Classes);

fn assert_structure(
    file: &str,
    source: &str,
    import_count: usize,
    unclassified_assignment: Option<&str>,
    bodies: &[Body<'_>],
) -> Scope<ModuleCategory> {
    let module = analyze(file, source.as_bytes()).unwrap();
    assert_eq!(module.qualified_name, file);
    let (imports, declarations) = module.elements.split_at(import_count);
    assert!(
        imports
            .iter()
            .all(|element| element.category == Some(ModuleCategory::Imports))
    );
    let declarations: Vec<_> = declarations
        .iter()
        .map(|element| (element.name.as_deref().unwrap(), element.category))
        .collect();
    let expected: Vec<_> = unclassified_assignment
        .map(|name| (name, None))
        .into_iter()
        .chain(bodies.iter().map(|&(name, category, _)| (name, category)))
        .collect();
    assert_eq!(declarations, expected, "{file}: module declarations");

    assert_eq!(module.classes.len(), bodies.len(), "{file}: class scopes");
    for (class, &(name, _, members)) in module.classes.iter().zip(bodies) {
        assert_eq!(class.qualified_name, name);
        assert!(class.classes.is_empty());
        // Unnamed, unclassified statements such as pass are outside declaration ordering.
        let actual: Vec<_> = class
            .elements
            .iter()
            .filter(|element| element.name.is_some() || element.category.is_some())
            .map(|element| (element.name.as_deref().unwrap(), element.category.unwrap()))
            .collect();
        assert_eq!(actual, members, "{file}: {name} members");
    }
    module
}

fn assert_diagnostics(
    module: &Scope<ModuleCategory>,
    source: &str,
    order: &CanonicalOrder,
    expected: &[Diagnostic<'_>],
) {
    let position = |element: &pysculpt::Element<ClassCategory>| {
        let span = element.diagnostic.clone();
        let prefix = &source[..span.start];
        let line = prefix.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let column = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
        (element.category.unwrap(), line, column, span)
    };
    let violations = validate(module, order);
    let actual: Vec<_> = violations
        .iter()
        .map(|violation| {
            let Violation::PSC001(hit) = violation else {
                panic!(
                    "{}: unexpected PSC002: {violation:?}",
                    module.qualified_name
                );
            };
            let (category, line, column, range) = position(hit.offending);
            let offending = (
                hit.offending.name.as_deref().unwrap(),
                category,
                line,
                column,
                range,
            );
            let (category, line, column, range) = position(hit.preceding);
            let preceding = (
                hit.preceding.name.as_deref().unwrap(),
                category,
                line,
                column,
                range,
            );
            (hit.scope.qualified_name.as_str(), offending, preceding)
        })
        .collect();
    assert_eq!(
        actual, expected,
        "{}: class-order violations",
        module.qualified_name
    );
}

fn assert_default(
    file: &str,
    source: &str,
    imports: (usize, Option<&str>),
    bodies: &[Body<'_>],
    expected: &[Diagnostic<'_>],
) -> Scope<ModuleCategory> {
    let module = assert_structure(file, source, imports.0, imports.1, bodies);
    assert_diagnostics(&module, source, &CanonicalOrder::default(), expected);
    module
}

fn constants_before_variables() -> CanonicalOrder {
    CanonicalOrder {
        class: Order::<ClassCategory>::from_groups(&[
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
    }
}

#[test]
fn frozen_slotted_dataclass_keeps_structural_field_categories() {
    assert_default(
        "DC-01.py",
        include_str!("fixtures/dataclass_regression/DC-01.py"),
        (2, None),
        &[(
            "UserDTO",
            REGULAR,
            &[
                ("VERSION", Constants),
                ("id", ClassVariables),
                ("name", ClassVariables),
                ("roles", ClassVariables),
                ("_metadata", ClassVariables),
                ("display_name", PublicMethods),
            ],
        )],
        &[],
    );
}

#[test]
fn init_vars_have_equal_priority_and_post_init_has_its_own_category() {
    let source = include_str!("fixtures/dataclass_regression/DC-02.py");
    let swapped = source.replace(
        "left: InitVar[int]\n    right: InitVar[int]",
        "right: InitVar[int]\n    left: InitVar[int]",
    );
    for (source, [first, second]) in [(source, ["left", "right"]), (&swapped, ["right", "left"])] {
        assert_default(
            "DC-02.py",
            source,
            (1, None),
            &[(
                "Difference",
                REGULAR,
                &[
                    (first, ClassVariables),
                    (second, ClassVariables),
                    ("result", ClassVariables),
                    ("__post_init__", PostInitializers),
                ],
            )],
            &[],
        );
    }
}

#[test]
fn value_object_uses_structural_method_ranks() {
    assert_default(
        "DC-03.py",
        include_str!("fixtures/dataclass_regression/DC-03.py"),
        (1, None),
        &[(
            "Money",
            REGULAR,
            &[
                ("amount", ClassVariables),
                ("currency", ClassVariables),
                ("__post_init__", PostInitializers),
                ("is_zero", Properties),
                ("zero", ClassMethods),
                ("add", PublicMethods),
            ],
        )],
        &[(
            "Money",
            ("add", PublicMethods, 21, 5, 427..434),
            ("zero", ClassMethods, 18, 5, 333..341),
        )],
    );
}

#[test]
fn ordered_dataclass_fields_can_appear_in_either_relative_order() {
    let source = include_str!("fixtures/dataclass_regression/DC-04.py");
    let swapped = source.replace(
        "priority: int\n    sequence: int",
        "sequence: int\n    priority: int",
    );
    for (source, [first, second]) in [
        (source, ["priority", "sequence"]),
        (&swapped, ["sequence", "priority"]),
    ] {
        assert_default(
            "DC-04.py",
            source,
            (1, None),
            &[(
                "SortKey",
                REGULAR,
                &[(first, ClassVariables), (second, ClassVariables)],
            )],
            &[],
        );
    }
}

#[test]
fn uppercase_dataclass_field_has_constant_rank_under_a_split_order() {
    let source = include_str!("fixtures/dataclass_regression/DC-05.py");
    let module = assert_default(
        "DC-05.py",
        source,
        (1, None),
        &[(
            "RequestDTO",
            REGULAR,
            &[("name", ClassVariables), ("LIMIT", Constants)],
        )],
        &[],
    );
    assert_diagnostics(
        &module,
        source,
        &constants_before_variables(),
        &[(
            "RequestDTO",
            ("LIMIT", Constants, 8, 5, 84..89),
            ("name", ClassVariables, 6, 5, 69..73),
        )],
    );
}

#[test]
fn keyword_only_marker_ranks_as_an_annotation_only_class_variable() {
    let source = include_str!("fixtures/dataclass_regression/DC-06.py");
    let module = assert_default(
        "DC-06.py",
        source,
        (1, None),
        &[(
            "Pagination",
            REGULAR,
            &[("_", ClassVariables), ("LIMIT", Constants)],
        )],
        &[],
    );
    assert_diagnostics(
        &module,
        source,
        &constants_before_variables(),
        &[(
            "Pagination",
            ("LIMIT", Constants, 8, 5, 94..99),
            ("_", ClassVariables, 6, 5, 78..79),
        )],
    );
}

#[test]
fn inherited_dataclass_headers_are_unknown_but_direct_members_are_checked() {
    assert_default(
        "DC-07.py",
        include_str!("fixtures/dataclass_regression/DC-07.py"),
        (1, None),
        &[
            (
                "BaseDTO",
                REGULAR,
                &[("id", ClassVariables), ("label", ClassVariables)],
            ),
            (
                "DerivedDTO",
                None,
                &[("label", ClassVariables), ("extra", ClassVariables)],
            ),
            (
                "UndecoratedDTO",
                None,
                &[("display", PublicMethods), ("active", ClassVariables)],
            ),
        ],
        &[(
            "UndecoratedDTO",
            ("active", ClassVariables, 20, 5, 303..309),
            ("display", PublicMethods, 17, 5, 246..257),
        )],
    );
}

#[test]
fn dataclass_aliases_are_transparent_but_generic_base_does_not_establish_a_category() {
    let source = include_str!("fixtures/dataclass_regression/DC-08.py");
    let no_generic_base = source.replace("Envelope(Generic[T])", "Envelope");
    for (source, envelope_category) in [(source, None), (&no_generic_base, REGULAR)] {
        assert_default(
            "DC-08.py",
            source,
            (3, Some("T")),
            &[
                (
                    "Envelope",
                    envelope_category,
                    &[("payload", ClassVariables), ("wrap", ClassMethods)],
                ),
                ("MetadataDTO", REGULAR, &[("request_id", ClassVariables)]),
                ("PlainDTO", REGULAR, &[("request_id", ClassVariables)]),
            ],
            &[],
        );
    }
}

#[test]
fn pydantic_dataclass_header_is_unknown_but_explicit_descriptors_rank() {
    assert_default(
        "DC-09.py",
        include_str!("fixtures/dataclass_regression/DC-09.py"),
        (3, None),
        &[(
            "ProductDTO",
            None,
            &[
                ("product_id", ClassVariables),
                ("name", ClassVariables),
                ("tags", ClassVariables),
                ("__post_init__", PostInitializers),
                ("normalize_name", ClassMethods),
                ("display_name", Properties),
            ],
        )],
        &[(
            "ProductDTO",
            ("display_name", Properties, 23, 5, 541..557),
            ("normalize_name", ClassMethods, 18, 5, 429..447),
        )],
    );
}

#[test]
fn mapped_dataclass_mixin_does_not_change_structural_declaration_categories() {
    assert_default(
        "DC-10.py",
        include_str!("fixtures/dataclass_regression/DC-10.py"),
        (2, None),
        &[
            ("Base", None, &[]),
            (
                "Product",
                None,
                &[
                    ("__tablename__", ClassVariables),
                    ("VERSION", Constants),
                    ("id", ClassVariables),
                    ("name", ClassVariables),
                    ("quantity", ClassVariables),
                    ("available", Properties),
                ],
            ),
        ],
        &[],
    );
}

#[test]
fn registry_mapped_dataclass_decorator_leaves_the_body_checkable() {
    assert_default(
        "DC-11.py",
        include_str!("fixtures/dataclass_regression/DC-11.py"),
        (1, Some("mapper_registry")),
        &[(
            "Account",
            None,
            &[
                ("__tablename__", ClassVariables),
                ("id", ClassVariables),
                ("display", PublicMethods),
                ("name", ClassVariables),
            ],
        )],
        &[(
            "Account",
            ("name", ClassVariables, 19, 5, 326..330),
            ("display", PublicMethods, 16, 5, 270..281),
        )],
    );
}

#[test]
fn provider_class_keyword_preserves_unknown_headers_and_structural_body() {
    assert_default(
        "DC-12.py",
        include_str!("fixtures/dataclass_regression/DC-12.py"),
        (2, None),
        &[
            ("Base", None, &[]),
            (
                "Customer",
                None,
                &[
                    ("__tablename__", ClassVariables),
                    ("id", ClassVariables),
                    ("name", ClassVariables),
                    ("display", PublicMethods),
                ],
            ),
        ],
        &[],
    );
}

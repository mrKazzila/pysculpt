use ClassCategory::*;
use pysculpt::{
    CanonicalOrder, ClassCategory, ModuleCategory, Order, Scope, Violation, analyze, validate,
};
use std::ops::Range;

type Member<'a> = (&'a str, ClassCategory);
type Body<'a> = (&'a str, Option<ModuleCategory>, &'a [Member<'a>]);
type Position<'a> = (&'a str, ClassCategory, usize, usize, Range<usize>);
type Diagnostic<'a> = (&'a str, Position<'a>, Position<'a>);

const SCHEMA: Option<ModuleCategory> = Some(ModuleCategory::Schemas);

fn assert_structure(
    file: &str,
    source: &str,
    import_count: usize,
    bodies: &[Body<'_>],
) -> Scope<ModuleCategory> {
    let module = analyze(file, source.as_bytes()).unwrap();
    assert_eq!(module.qualified_name, file);
    let (imports, classes) = module.elements.split_at(import_count);
    assert!(
        imports
            .iter()
            .all(|element| element.category == Some(ModuleCategory::Imports))
    );
    let declarations: Vec<_> = classes
        .iter()
        .map(|element| (element.name.as_deref().unwrap(), element.category))
        .collect();
    let expected: Vec<_> = bodies
        .iter()
        .map(|&(name, category, _)| (name, category))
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
    import_count: usize,
    bodies: &[Body<'_>],
    expected: &[Diagnostic<'_>],
) -> Scope<ModuleCategory> {
    let module = assert_structure(file, source, import_count, bodies);
    assert_diagnostics(&module, source, &CanonicalOrder::default(), expected);
    module
}

#[test]
fn fields_config_and_private_attributes_follow_assignment_rules() {
    assert_default(
        "PD-01.py",
        include_str!("fixtures/pydantic_regression/PD-01.py"),
        2,
        &[(
            "UserSchema",
            SCHEMA,
            &[
                ("VERSION", Constants),
                ("model_config", ClassVariables),
                ("id", ClassVariables),
                ("name", ClassVariables),
                ("age", ClassVariables),
                ("tags", ClassVariables),
                ("_token", ClassVariables),
                ("_cache", ClassVariables),
                ("display_name", PublicMethods),
            ],
        )],
        &[],
    );
}

#[test]
fn indirect_schema_body_is_checked_without_module_classification() {
    assert_default(
        "PD-02.py",
        include_str!("fixtures/pydantic_regression/PD-02.py"),
        3,
        &[
            ("AliasSchema", SCHEMA, &[("id", ClassVariables)]),
            ("QualifiedSchema", SCHEMA, &[("name", ClassVariables)]),
            ("Items", SCHEMA, &[]),
            (
                "DerivedSchema",
                None,
                &[("display", PublicMethods), ("active", ClassVariables)],
            ),
        ],
        &[(
            "DerivedSchema",
            ("active", ClassVariables, 22, 5, 331..337),
            ("display", PublicMethods, 19, 5, 272..283),
        )],
    );
}

#[test]
fn computed_field_preserves_explicit_property_decorators() {
    assert_default(
        "PD-03.py",
        include_str!("fixtures/pydantic_regression/PD-03.py"),
        2,
        &[(
            "ProductSchema",
            SCHEMA,
            &[
                ("price", ClassVariables),
                ("quantity", ClassVariables),
                ("total", Properties),
                ("discounted_total", Properties),
                ("description", PublicMethods),
            ],
        )],
        &[],
    );
}

#[test]
fn validators_with_explicit_classmethod_keep_their_structural_rank() {
    assert_default(
        "PD-04.py",
        include_str!("fixtures/pydantic_regression/PD-04.py"),
        2,
        &[(
            "UserSchema",
            SCHEMA,
            &[
                ("name", ClassVariables),
                ("age", ClassVariables),
                ("normalize_name", ClassMethods),
                ("check_model", PublicMethods),
                ("prepare_data", ClassMethods),
            ],
        )],
        &[(
            "UserSchema",
            ("check_model", PublicMethods, 16, 5, 312..327),
            ("normalize_name", ClassMethods, 12, 5, 199..217),
        )],
    );
}

#[test]
fn serializer_decorators_do_not_override_method_visibility() {
    assert_default(
        "PD-05.py",
        include_str!("fixtures/pydantic_regression/PD-05.py"),
        1,
        &[(
            "EventSchema",
            SCHEMA,
            &[
                ("name", ClassVariables),
                ("_serialize_name", ProtectedMethods),
                ("serialize_model", PublicMethods),
            ],
        )],
        &[(
            "EventSchema",
            ("serialize_model", PublicMethods, 12, 5, 263..282),
            ("_serialize_name", ProtectedMethods, 8, 5, 148..167),
        )],
    );
}

#[test]
fn dependent_default_factories_do_not_rank_fields_within_a_group() {
    assert_default(
        "PD-06.py",
        include_str!("fixtures/pydantic_regression/PD-06.py"),
        1,
        &[
            (
                "ValidSchema",
                SCHEMA,
                &[("country", ClassVariables), ("label", ClassVariables)],
            ),
            (
                "InvalidOrderSchema",
                SCHEMA,
                &[("label", ClassVariables), ("country", ClassVariables)],
            ),
        ],
        &[],
    );
}

#[test]
fn validation_info_data_does_not_rank_fields_within_a_group() {
    assert_default(
        "PD-07.py",
        include_str!("fixtures/pydantic_regression/PD-07.py"),
        1,
        &[
            (
                "ValidRange",
                SCHEMA,
                &[
                    ("start", ClassVariables),
                    ("end", ClassVariables),
                    ("check_end", ClassMethods),
                ],
            ),
            (
                "InvalidOrderRange",
                SCHEMA,
                &[
                    ("end", ClassVariables),
                    ("start", ClassVariables),
                    ("check_end", ClassMethods),
                ],
            ),
        ],
        &[],
    );
}

#[test]
fn literal_uppercase_field_conflicts_only_after_splitting_default_group() {
    let source = include_str!("fixtures/pydantic_regression/PD-08.py");
    let module = assert_default(
        "PD-08.py",
        source,
        1,
        &[(
            "IdentifierSchema",
            SCHEMA,
            &[("PREFIX", Constants), ("identifier", ClassVariables)],
        )],
        &[],
    );
    let order = CanonicalOrder {
        class: Order::<ClassCategory>::from_groups(&[
            &[ClassVariables],
            &[Constants, Slots, EnumMembers],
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
    assert_diagnostics(
        &module,
        source,
        &order,
        &[(
            "IdentifierSchema",
            ("identifier", ClassVariables, 7, 5, 105..115),
            ("PREFIX", Constants, 5, 5, 79..85),
        )],
    );
}

#[test]
fn validator_signature_alone_does_not_supply_classmethod_category() {
    assert_default(
        "PD-09.py",
        include_str!("fixtures/pydantic_regression/PD-09.py"),
        1,
        &[(
            "ScoreSchema",
            SCHEMA,
            &[
                ("score", ClassVariables),
                ("increment", ClassMethods),
                ("multiply", PublicMethods),
            ],
        )],
        &[(
            "ScoreSchema",
            ("multiply", PublicMethods, 13, 5, 274..286),
            ("increment", ClassMethods, 9, 5, 161..174),
        )],
    );
}

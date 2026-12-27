use ClassCategory::*;
use pysculpt::{CanonicalOrder, ClassCategory, ModuleCategory, Span, Violation, analyze, validate};

type Member<'a> = (usize, &'a str, ClassCategory);

type ExpectedConflict<'a> = (&'a str, usize, usize, Span, Span);

fn assert_fixture(
    file: &str,
    source: &str,
    module_declarations: &[(&str, Option<ModuleCategory>)],
    class_bodies: &[(&str, &[Member<'_>])],
    conflicts: &[ExpectedConflict<'_>],
) {
    let module =
        analyze(file, source.as_bytes()).unwrap_or_else(|error| panic!("{file}: {error:?}"));
    let line_at = |offset| {
        source.as_bytes()[..offset]
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count()
            + 1
    };

    let declarations: Vec<_> = module
        .elements
        .iter()
        .filter(|element| element.category != Some(ModuleCategory::Imports))
        .map(|element| (element.name.as_deref().unwrap(), element.category))
        .collect();
    assert_eq!(
        declarations, module_declarations,
        "{file}: module categories"
    );

    assert_eq!(module.classes.len(), class_bodies.len(), "{file}");
    for (class, (name, members)) in module.classes.iter().zip(class_bodies) {
        assert_eq!(class.qualified_name, *name, "{file}");
        let declarations: Vec<_> = class
            .elements
            .iter()
            // An unclassified pass in DeclarativeBase has no declaration name.
            .filter(|element| element.name.is_some() || element.category.is_some())
            .map(|element| {
                (
                    line_at(element.diagnostic.start),
                    element.name.as_deref(),
                    element.category,
                )
            })
            .collect();
        let expected: Vec<_> = members
            .iter()
            .map(|&(line, name, category)| (line, Some(name), Some(category)))
            .collect();
        assert_eq!(declarations, expected, "{file}: {name} members");
    }

    let violations = validate(&module, &CanonicalOrder::default());
    let actual: Vec<_> = violations
        .iter()
        .map(|violation| {
            let Violation::PSC001(hit) = violation else {
                panic!("{file}: unexpected module violation: {violation:?}");
            };
            (
                hit.scope.qualified_name.as_str(),
                line_at(hit.offending.diagnostic.start),
                line_at(hit.preceding.diagnostic.start),
                hit.offending.diagnostic.clone(),
                hit.preceding.diagnostic.clone(),
            )
        })
        .collect();
    assert_eq!(actual, conflicts, "{file}: ordering violations");
}

#[test]
fn declarative_fields_and_metadata() {
    assert_fixture(
        "SA-01.py",
        include_str!("fixtures/sqlalchemy_regression/SA-01.py"),
        &[("Base", None), ("User", None)],
        &[
            ("Base", &[]),
            (
                "User",
                &[
                    (12, "__tablename__", ClassVariables),
                    (13, "__table_args__", ClassVariables),
                    (14, "__mapper_args__", ClassVariables),
                    (16, "id", ClassVariables),
                    (17, "name", ClassVariables),
                    (19, "VERSION", Constants),
                ],
            ),
        ],
        &[],
    );
}

#[test]
fn relationships_and_descriptor_assignments_are_fields() {
    assert_fixture(
        "SA-02.py",
        include_str!("fixtures/sqlalchemy_regression/SA-02.py"),
        &[("Base", None), ("User", None), ("Order", None)],
        &[
            ("Base", &[]),
            (
                "User",
                &[
                    (18, "__tablename__", ClassVariables),
                    (20, "id", ClassVariables),
                    (21, "name", ClassVariables),
                    (23, "name_alias", ClassVariables),
                    (24, "name_length", ClassVariables),
                    (26, "orders", ClassVariables),
                ],
            ),
            (
                "Order",
                &[
                    (32, "__tablename__", ClassVariables),
                    (34, "id", ClassVariables),
                    (35, "user_id", ClassVariables),
                    (37, "user", ClassVariables),
                    (38, "user_name", ClassVariables),
                ],
            ),
        ],
        &[],
    );
}

#[test]
fn declared_attr_does_not_override_method_visibility() {
    assert_fixture(
        "SA-03.py",
        include_str!("fixtures/sqlalchemy_regression/SA-03.py"),
        &[("OwnerMixin", Some(ModuleCategory::Classes))],
        &[(
            "OwnerMixin",
            &[
                (6, "owner_id", ClassVariables),
                (9, "owner", PublicMethods),
                (12, "enabled", ClassVariables),
            ],
        )],
        &[("OwnerMixin", 12, 9, 297..304, 222..231)],
    );
}

#[test]
fn classmethod_takes_precedence_under_declared_attr() {
    assert_fixture(
        "SA-04.py",
        include_str!("fixtures/sqlalchemy_regression/SA-04.py"),
        &[("ModelMixin", Some(ModuleCategory::Classes))],
        &[(
            "ModelMixin",
            &[
                (6, "__tablename__", DunderMethods),
                (10, "id", PublicMethods),
                (15, "owner", ClassMethods),
            ],
        )],
        &[],
    );
}

#[test]
fn traditional_hybrid_accessors_are_distinct_public_methods() {
    assert_fixture(
        "SA-05.py",
        include_str!("fixtures/sqlalchemy_regression/SA-05.py"),
        &[("Base", None), ("Product", None)],
        &[
            ("Base", &[]),
            (
                "Product",
                &[
                    (10, "__tablename__", ClassVariables),
                    (12, "id", ClassVariables),
                    (13, "price", ClassVariables),
                    (14, "quantity", ClassVariables),
                    (17, "total", PublicMethods),
                    (21, "total", PublicMethods),
                    (25, "total", PublicMethods),
                ],
            ),
        ],
        &[],
    );
}

#[test]
fn hybrid_inplace_accessors_follow_visibility_and_classmethod_precedence() {
    assert_fixture(
        "SA-06.py",
        include_str!("fixtures/sqlalchemy_regression/SA-06.py"),
        &[("Base", None), ("Product", None)],
        &[
            ("Base", &[]),
            (
                "Product",
                &[
                    (10, "__tablename__", ClassVariables),
                    (12, "id", ClassVariables),
                    (13, "price", ClassVariables),
                    (14, "quantity", ClassVariables),
                    (17, "total", PublicMethods),
                    (21, "_total_setter", ProtectedMethods),
                    (26, "_total_expression", ClassMethods),
                    (29, "recalculate", PublicMethods),
                ],
            ),
        ],
        &[("Product", 29, 26, 651..666, 578..599)],
    );
}

#[test]
fn equal_rank_orm_hooks_preserve_the_first_witness() {
    assert_fixture(
        "SA-07.py",
        include_str!("fixtures/sqlalchemy_regression/SA-07.py"),
        &[("Base", None), ("User", None)],
        &[
            ("Base", &[]),
            (
                "User",
                &[
                    (16, "__tablename__", ClassVariables),
                    (18, "id", ClassVariables),
                    (19, "name", ClassVariables),
                    (22, "_validate_name", ProtectedMethods),
                    (26, "_on_load", ProtectedMethods),
                    (30, "matches", PublicMethods),
                ],
            ),
        ],
        &[("User", 30, 22, 531..542, 358..376)],
    );
}

#[test]
fn registry_mapped_class_is_unknown_but_its_body_is_validated() {
    assert_fixture(
        "SA-08.py",
        include_str!("fixtures/sqlalchemy_regression/SA-08.py"),
        &[("mapper_registry", None), ("Event", None)],
        &[(
            "Event",
            &[
                (9, "__tablename__", ClassVariables),
                (11, "run", PublicMethods),
                (14, "id", ClassVariables),
            ],
        )],
        &[("Event", 14, 11, 196..198, 163..170)],
    );
}

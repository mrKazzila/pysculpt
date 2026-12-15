use ClassCategory as C;
use ModuleCategory as M;
use pysculpt::*;

const EXAMPLES: &str = include_str!("../docs/references/STYLEGUIDE_EXAMPLES.md");

type ClassFixture = (&'static str, &'static [Option<C>]);
type Pair<'a> = (&'a str, &'a str, &'a str, &'a str);

fn example(index: usize) -> Scope<M> {
    let examples = EXAMPLES.replace("\r\n", "\n");
    let source = examples
        .split("```python\n")
        .nth(index + 1)
        .unwrap()
        .split_once("\n```")
        .unwrap()
        .0;
    analyze("example.py", source.as_bytes()).unwrap()
}
fn identities<C: Copy>(scope: &Scope<C>) -> Vec<Option<C>> {
    scope.elements.iter().map(|e| e.category).collect()
}
fn pairs<'a>(scope: &'a Scope<M>, order: &CanonicalOrder) -> Vec<Pair<'a>> {
    fn pair<'a, C>(rule: &'a str, c: Conflict<'a, C>) -> Pair<'a> {
        (
            rule,
            &c.scope.qualified_name,
            c.offending.name.as_deref().unwrap(),
            c.preceding.name.as_deref().unwrap(),
        )
    }
    validate(scope, order)
        .into_iter()
        .map(|v| match v {
            Violation::PSC001(c) => pair("PSC001", c),
            Violation::PSC002(c) => pair("PSC002", c),
        })
        .collect()
}
fn check(index: usize, module: &[Option<M>], classes: &[ClassFixture], conflicts: &[Pair]) {
    fn visit<'a>(scopes: &'a [Scope<C>], out: &mut Vec<(&'a str, Vec<Option<C>>)>) {
        for scope in scopes {
            out.push((&scope.qualified_name, identities(scope)));
            visit(&scope.classes, out);
        }
    }
    let scope = example(index);
    assert_eq!(identities(&scope), module);
    let mut actual = Vec::new();
    visit(&scope.classes, &mut actual);
    assert_eq!(
        actual,
        classes
            .iter()
            .map(|(n, c)| (*n, c.to_vec()))
            .collect::<Vec<_>>()
    );
    assert_eq!(pairs(&scope, &CanonicalOrder::default()), conflicts);
}

#[test]
fn valid_module() {
    use M::*;
    check(
        0,
        &[
            None,
            Some(Imports),
            Some(Imports),
            Some(Constants),
            Some(TypeAliases),
            Some(Exceptions),
            Some(Enums),
            Some(Schemas),
            Some(Classes),
            Some(PublicFunctions),
            Some(ProtectedFunctions),
            Some(PrivateFunctions),
            Some(MainGuard),
        ],
        &[
            ("OrderError", &[None]),
            ("OrderStatus", &[Some(C::EnumMembers); 2]),
            ("OrderDTO", &[Some(C::ClassVariables); 2]),
            ("OrderService", &[None]),
        ],
        &[],
    );
}
#[test]
fn invalid_module() {
    check(
        1,
        &[Some(M::PublicFunctions), Some(M::Classes)],
        &[("OrderService", &[None])],
        &[("PSC002", "example.py", "OrderService", "main")],
    );
}
#[test]
fn valid_class() {
    use C::*;
    check(
        2,
        &[Some(M::Classes)],
        &[(
            "Order",
            &[
                None,
                Some(Constants),
                Some(Slots),
                Some(Initializers),
                Some(DunderMethods),
                Some(Properties),
                Some(Properties),
                Some(PublicMethods),
                Some(ProtectedMethods),
                Some(PrivateMethods),
                Some(ClassMethods),
                Some(StaticMethods),
            ],
        )],
        &[],
    );
}
#[test]
fn invalid_class() {
    check(
        3,
        &[Some(M::Classes)],
        &[(
            "Order",
            &[Some(C::ProtectedMethods), Some(C::PublicMethods)],
        )],
        &[("PSC001", "Order", "pay", "_validate")],
    );
}

fn custom_class(groups: &[&[C]]) -> CanonicalOrder {
    CanonicalOrder {
        class: Order::<C>::from_groups(groups).unwrap(),
        ..Default::default()
    }
}
#[test]
fn factory_tie_can_be_split() {
    use C::*;
    check(
        4,
        &[Some(M::Classes)],
        &[("Factory", &[Some(StaticMethods), Some(ClassMethods)])],
        &[],
    );
    let order = custom_class(&[
        &[ClassVariables, Constants, Slots, EnumMembers],
        &[NestedClasses],
        &[Initializers, PostInitializers],
        &[DunderMethods],
        &[Properties],
        &[PublicMethods],
        &[ProtectedMethods, PrivateMethods],
        &[ClassMethods],
        &[StaticMethods],
    ]);
    assert_eq!(
        pairs(&example(4), &order),
        [("PSC001", "Factory", "create", "default_value")]
    );
}
#[test]
fn factory_after_constructor() {
    use C::*;
    check(
        5,
        &[Some(M::Classes)],
        &[(
            "Order",
            &[Some(Initializers), Some(ClassMethods), Some(PublicMethods)],
        )],
        &[("PSC001", "Order", "pay", "create")],
    );
    let order = custom_class(&[
        &[ClassVariables, Constants, Slots, EnumMembers],
        &[NestedClasses],
        &[Initializers, PostInitializers],
        &[ClassMethods],
        &[DunderMethods],
        &[Properties],
        &[PublicMethods],
        &[ProtectedMethods, PrivateMethods],
        &[StaticMethods],
    ]);
    assert!(pairs(&example(5), &order).is_empty());
}
#[test]
fn ambiguous_elements() {
    check(
        6,
        &[Some(M::Imports), None, Some(M::PublicFunctions), None],
        &[],
        &[],
    );
}
#[test]
fn valid_module_visibility() {
    check(
        7,
        &[
            Some(M::PublicFunctions),
            Some(M::PrivateFunctions),
            Some(M::ProtectedFunctions),
        ],
        &[],
        &[],
    );
}
#[test]
fn invalid_module_visibility() {
    check(
        8,
        &[Some(M::ProtectedFunctions), Some(M::PublicFunctions)],
        &[],
        &[("PSC002", "example.py", "process", "_validate")],
    );
}
#[test]
fn valid_enum() {
    use C::*;
    check(
        9,
        &[
            Some(M::Imports),
            Some(M::Imports),
            Some(M::Enums),
            Some(M::Classes),
        ],
        &[
            (
                "Status",
                &[
                    Some(EnumMembers),
                    Some(EnumMembers),
                    Some(EnumMembers),
                    Some(PublicMethods),
                    Some(ClassMethods),
                ],
            ),
            ("Order", &[None]),
        ],
        &[],
    );
}
#[test]
fn misplaced_enum() {
    check(
        10,
        &[Some(M::Imports), Some(M::Classes), Some(M::Enums)],
        &[("Order", &[None]), ("Status", &[Some(C::EnumMembers)])],
        &[("PSC002", "example.py", "Status", "Order")],
    );
}
#[test]
fn misplaced_enum_member() {
    check(
        11,
        &[Some(M::Imports), Some(M::Enums)],
        &[("Status", &[Some(C::PublicMethods), Some(C::EnumMembers)])],
        &[("PSC001", "Status", "ACTIVE", "is_active")],
    );
}
#[test]
fn decorators_and_dunders() {
    use C::*;
    check(
        12,
        &[Some(M::Classes)],
        &[(
            "Service",
            &[
                Some(Initializers),
                Some(DunderMethods),
                Some(Properties),
                Some(PublicMethods),
                Some(ProtectedMethods),
                Some(PrivateMethods),
                Some(ClassMethods),
                Some(StaticMethods),
            ],
        )],
        &[],
    );
}
#[test]
fn nested_classes() {
    use C::*;
    check(
        13,
        &[Some(M::Imports), Some(M::Classes)],
        &[
            (
                "PaymentService",
                &[
                    Some(Constants),
                    Some(NestedClasses),
                    Some(NestedClasses),
                    Some(Initializers),
                    Some(PublicMethods),
                ],
            ),
            (
                "PaymentService.Status",
                &[Some(EnumMembers), Some(EnumMembers), Some(PublicMethods)],
            ),
            (
                "PaymentService.Config",
                &[Some(ClassVariables), Some(NestedClasses)],
            ),
            ("PaymentService.Config.Retry", &[Some(ClassVariables)]),
        ],
        &[],
    );
}
#[test]
fn misplaced_nested_class() {
    use C::*;
    check(
        14,
        &[Some(M::Classes)],
        &[
            (
                "PaymentService",
                &[Some(PublicMethods), Some(NestedClasses)],
            ),
            ("PaymentService.Config", &[Some(ClassVariables)]),
        ],
        &[("PSC001", "PaymentService", "Config", "process")],
    );
    let order = custom_class(&[
        &[ClassVariables, Constants, Slots, EnumMembers],
        &[Initializers, PostInitializers],
        &[DunderMethods],
        &[Properties],
        &[PublicMethods],
        &[ProtectedMethods, PrivateMethods],
        &[ClassMethods, StaticMethods],
        &[NestedClasses],
    ]);
    assert!(pairs(&example(14), &order).is_empty());
}
#[test]
fn nested_violation_only() {
    use C::*;
    check(
        15,
        &[Some(M::Classes)],
        &[
            (
                "PaymentService",
                &[Some(NestedClasses), Some(PublicMethods)],
            ),
            (
                "PaymentService.Config",
                &[Some(ProtectedMethods), Some(PublicMethods)],
            ),
        ],
        &[("PSC001", "PaymentService.Config", "validate", "_validate")],
    );
}
#[test]
fn fixture_inventory() {
    assert_eq!(
        EXAMPLES.lines().filter(|line| *line == "```python").count(),
        16
    );
}

#[test]
fn builtins_match_every_group_in_the_guide() {
    // Read the two literal arrays in the normative example without a TOML runtime dependency.
    let guide = include_str!("../docs/references/STYLEGUIDE.md").replace("\r\n", "\n");
    let groups: Vec<Vec<Vec<&str>>> = guide
        .split("order = [\n")
        .skip(1)
        .map(|part| {
            part.split_once("\n]")
                .unwrap()
                .0
                .lines()
                .map(|line| line.split('"').skip(1).step_by(2).collect())
                .collect()
        })
        .collect();
    let order = CanonicalOrder::default();
    fn compare<C: Copy>(
        groups: &[Vec<&str>],
        all: &[C],
        key: impl Fn(C) -> &'static str,
        rank: impl Fn(C) -> usize,
    ) {
        let keys: Vec<_> = groups.iter().flatten().copied().collect();
        assert_eq!(keys.len(), all.len());
        for &category in all {
            assert_eq!(keys.iter().filter(|k| **k == key(category)).count(), 1);
            assert!(groups[rank(category)].contains(&key(category)));
        }
    }
    assert_eq!(groups.len(), 2);
    compare(&groups[0], M::ALL, M::key, |c| order.module.priority(c));
    compare(&groups[1], C::ALL, C::key, |c| order.class.priority(c));
}

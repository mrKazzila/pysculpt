//! Exercise ties with actual classified elements, including categories that
//! cannot occur together in the same kind of Python class.
use pysculpt::{
    CanonicalOrder, ClassCategory as C, ModuleCategory as M, Order, Violation, analyze, validate,
};

#[test]
fn every_class_pair_under_strict_and_builtin_orders() {
    use C::*;
    let mut module = analyze(
        "qa",
        b"from enum import Enum
class E(Enum):
    red = 1
class A:
    a: int
    B = 2
    __slots__ = ()
    class Inner: pass
    def __init__(self): pass
    def __post_init__(self): pass
    def __repr__(self): pass
    @property
    def prop(self): pass
    def f(self): pass
    def _p(self): pass
    def __p(self): pass
    @classmethod
    def cm(cls): pass
    @staticmethod
    def sm(): pass
",
    )
    .unwrap();
    let mut ordinary = module.classes.pop().unwrap();
    let member = module.classes.pop().unwrap().elements.remove(0);
    ordinary.elements.insert(3, member);
    let elements = ordinary.elements.clone();
    let expected = [
        ClassVariables,
        Constants,
        Slots,
        EnumMembers,
        NestedClasses,
        Initializers,
        PostInitializers,
        DunderMethods,
        Properties,
        PublicMethods,
        ProtectedMethods,
        PrivateMethods,
        ClassMethods,
        StaticMethods,
    ];
    assert_eq!(
        elements
            .iter()
            .map(|element| element.category)
            .collect::<Vec<_>>(),
        expected.map(Some),
        "recognized class categories must match the complete fixture"
    );
    let groups = [0, 0, 0, 0, 1, 2, 2, 3, 4, 5, 6, 6, 7, 7];
    let strict = CanonicalOrder {
        module: Order::<M>::from_groups(&[M::ALL]).unwrap(),
        class: Order::<C>::from_groups(
            &expected
                .iter()
                .map(std::slice::from_ref)
                .collect::<Vec<_>>(),
        )
        .unwrap(),
    };
    let builtin = CanonicalOrder::default();
    module.classes.push(ordinary);
    for (i, a) in elements.iter().enumerate() {
        for (j, b) in elements.iter().enumerate() {
            module.classes[0].elements = vec![a.clone(), b.clone()];
            for (name, order, violates) in [
                ("strict", &strict, i > j),
                ("built-in", &builtin, groups[i] > groups[j]),
            ] {
                let hits = validate(&module, order);
                let pair = (expected[i], expected[j]);
                match (violates, hits.as_slice()) {
                    (false, []) => {}
                    (true, [Violation::PSC001(conflict)]) => {
                        assert_eq!(
                            (conflict.preceding, conflict.offending),
                            (a, b),
                            "{name} order, pair {pair:?}"
                        );
                    }
                    _ => panic!(
                        "{name} order, pair {pair:?}, expected violation: {violates}, got {hits:?}"
                    ),
                }
            }
        }
    }
}

#[test]
fn module_ties_split_by_identity() {
    let source =
        b"LIMIT = 1\ntype Alias = str\nclass E(Exception): pass\ndef _p(): pass\ndef __p(): pass\n";
    let module = analyze("qa", source).unwrap();
    let categories = [
        M::Constants,
        M::TypeAliases,
        M::Exceptions,
        M::ProtectedFunctions,
        M::PrivateFunctions,
    ];
    assert_eq!(
        module
            .elements
            .iter()
            .map(|e| e.category.unwrap())
            .collect::<Vec<_>>(),
        categories
    );
    let order = CanonicalOrder {
        module: Order::<M>::from_groups(
            &M::ALL
                .iter()
                .rev()
                .map(std::slice::from_ref)
                .collect::<Vec<_>>(),
        )
        .unwrap(),
        ..Default::default()
    };
    let hits = validate(&module, &order);
    assert_eq!(hits.len(), 4);
    for (hit, e) in hits.iter().zip(&module.elements[1..]) {
        let Violation::PSC002(c) = hit else {
            panic!("wrong scope")
        };
        assert_eq!((c.preceding, c.offending), (&module.elements[0], e));
    }
}

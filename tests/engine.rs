use ClassCategory as C;
use ModuleCategory as M;
use pysculpt::*;

fn structure(source: &str) -> Scope<M> {
    analyze("test.py", source.as_bytes()).unwrap()
}
fn categories<C: Copy>(s: &Scope<C>) -> Vec<Option<C>> {
    s.elements.iter().map(|e| e.category).collect()
}

#[test]
fn empty_and_modern_python() {
    assert!(structure("").elements.is_empty());
    let scope = structure(
        "#!/usr/bin/python
# coding: UTF-8
from __future__ import annotations
type Pair[T] = tuple[T, T]
async def đọc[T](x: T):
    match x:
        case _: return x
",
    );
    assert_eq!(
        categories(&scope),
        [None, Some(M::TypeAliases), Some(M::PublicFunctions)]
    );
    assert_eq!(scope.elements[2].name.as_deref(), Some("đọc"));
}
#[test]
fn syntax_errors_prevent_partial_analysis() {
    let source = "\u{feff}def f(): pass\n€\n";
    let Err(ProcessingError::Syntax { range, .. }) = analyze("bad", source.as_bytes()) else {
        panic!("expected parse error")
    };
    assert_eq!(&source[range], "€");
    assert!(matches!(
        analyze("bad", b"class A:\n"),
        Err(ProcessingError::Syntax { .. })
    ));
}
#[test]
fn unsupported_encodings_are_file_errors() {
    for s in [
        &b"\xff"[..],
        b"# coding: latin-1\na = 1",
        b"#!/usr/bin/python\n# coding=ascii",
        b"\xef\xbb\xbf# coding: koi8-r",
    ] {
        assert!(matches!(analyze("bad", s), Err(ProcessingError::File(_))));
    }
    for s in [
        "# coding: utf_8",
        "\u{feff}# coding=UTF8",
        "x = 0\n# coding=ascii",
        "# one\n# two\n# coding=ascii",
    ] {
        structure(s);
    }
}
#[test]
fn decorated_and_nested_byte_ranges() {
    for bom in ["", "\u{feff}"] {
        for newline in ["\n", "\r\n"] {
            let code = "@decorate(
    'été'
)
class Café:
    @classmethod
    async def créer(
        cls, x
    ):
        return x";
            let source = format!("{bom}{}{}", code.replace('\n', newline), newline);
            let root = structure(&source);
            let c = &root.elements[0];
            assert_eq!(root.range, 0..source.len());
            assert_eq!(&source[c.range.clone()], code.replace('\n', newline));
            assert_eq!(&source[c.diagnostic.clone()], "class Café");
            assert_eq!(root.classes[0].range, c.range);
            let f = &root.classes[0].elements[0];
            assert_eq!(
                &source[f.range.clone()],
                code.split_once("    @")
                    .map(|(_, s)| format!("@{s}"))
                    .unwrap()
                    .replace('\n', newline)
            );
            assert_eq!(&source[f.diagnostic.clone()], "async def créer");
        }
    }
}
#[test]
fn constants_type_aliases_and_ambiguous_assignments() {
    let s = structure(
        "import typing as t
from typing_extensions import Final as F, TypeAlias as TA
A = (-1,+2.0,b'x',...,True,None,{'key':[1,{2}]})
B: int = 2
small: F = factory()
other: t.Final[int] = call()
Alias: TA = list[str]
EMPTY: t.Final
TOTAL = 1 + 2
D = {**other}
E = [*other]
FSTRING = f'{other}'
A = B = 3
a,b = (1,2)
__all__: t.Final = []
R = build()
",
    );
    use M::*;
    assert_eq!(
        categories(&s),
        [
            Some(Imports),
            Some(Imports),
            Some(Constants),
            Some(Constants),
            Some(Constants),
            Some(Constants),
            Some(TypeAliases),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None
        ]
    );
}
#[test]
fn supported_schema_bases_and_dataclasses() {
    let s = structure(
        "import typing as t
from typing_extensions import TypedDict as TD
import pydantic as p
from pydantic import RootModel as R
from dataclasses import dataclass as dc
class A(t.TypedDict): pass
class B(TD, total=False): pass
class C(p.BaseModel): pass
class D(R[list[int]]): pass
@dc(frozen=True)
class Entity: pass
@dc
class Event(p.BaseModel): pass
class RequestDTO: pass
class UnknownResponse(Elsewhere): pass
@unknown
class NotSure: pass
",
    );
    assert_eq!(
        &categories(&s)[5..],
        &[
            Some(M::Schemas),
            Some(M::Schemas),
            Some(M::Schemas),
            Some(M::Schemas),
            Some(M::Classes),
            Some(M::Schemas),
            Some(M::Classes),
            None,
            None
        ]
    );
}
#[test]
fn exceptions_main_guard_and_special_names() {
    let s = structure(
        "from builtins import ValueError as V
class Failure(V): pass
class ValueError: pass
class Other(ValueError): pass
async def __getattr__(): pass
if '__main__' == __name__: pass
if __name__ != '__main__': pass
",
    );
    assert_eq!(
        categories(&s),
        [
            Some(M::Imports),
            Some(M::Exceptions),
            Some(M::Classes),
            None,
            None,
            Some(M::MainGuard),
            None
        ]
    );
}
#[test]
fn enum_base_spellings_and_functional_factory() {
    for base in ["Enum", "IntEnum", "StrEnum", "Flag", "IntFlag"] {
        for (import, expr) in [
            ("import enum".to_owned(), format!("enum.{base}")),
            ("import enum as e".into(), format!("e.{base}")),
            (format!("from enum import {base}"), base.into()),
            (format!("from enum import {base} as E"), "E".into()),
        ] {
            let s = structure(&format!(
                "{import}
class State({expr}):
    X = 1
    y = 2
FACTORY = {expr}('State','A B')
"
            ));
            assert_eq!(categories(&s), [Some(M::Imports), Some(M::Enums), None]);
            assert_eq!(categories(&s.classes[0]), [Some(C::EnumMembers); 2]);
        }
    }
}
#[test]
fn enum_exclusions_and_unknown_values() {
    let s = structure(
        "from enum import Enum, auto as a, nonmember as skip
class E(str,Enum):
    _ignore_ = 'temp, helper'
    temp = 1
    helper = 2
    __private = 'hi'
    _order_ = 'x'
    __doc__ = 'example'
    __slots__ = ()
    desc = property(f)
    ignore = skip(3)
    uncertain = call()
    missing: int
    x = a()
    _single = 1
class F(Enum):
    _ignore_ = ['temp']
    temp = 2
    yes = 3
class G(Enum):
    _ignore_ = compute()
    uncertain = 2
",
    );
    assert_eq!(
        categories(&s.classes[0]),
        [
            None,
            None,
            None,
            None,
            None,
            None,
            Some(C::Slots),
            None,
            None,
            None,
            None,
            Some(C::EnumMembers),
            Some(C::EnumMembers)
        ]
    );
    assert_eq!(
        categories(&s.classes[1]),
        [None, None, Some(C::EnumMembers)]
    );
    assert_eq!(categories(&s.classes[2]), [None, None]);
}
#[test]
fn shadowing_and_uncertain_imports() {
    let s = structure(
        "from enum import Enum as E
if condition:
    E = object
class A(E): pass
import enum as e
class B(e.Enum): pass
del e
class C(e.Enum): pass
from another import *
class D(Exception): pass
from enum import Enum as E
class F(E): pass
from .enum import Enum
class G(Enum): pass
",
    );
    assert_eq!(
        categories(&s),
        [
            Some(M::Imports),
            None,
            None,
            Some(M::Imports),
            Some(M::Enums),
            None,
            None,
            Some(M::Imports),
            None,
            Some(M::Imports),
            Some(M::Enums),
            Some(M::Imports),
            None
        ]
    );
}
#[test]
fn nested_lookup_and_traversal_boundaries() {
    let s = structure(
        "class Outer:
    from enum import Enum as E
    class Inner(E):
        A = 1
        class Deeper(E):
            VALUE = 1
    def run(self):
        class Hidden: pass
    if condition:
        class Hidden: pass
if condition:
    class Hidden: pass
",
    );
    let outer = &s.classes[0];
    assert_eq!(s.classes.len(), 1);
    assert_eq!(outer.classes.len(), 1);
    let inner = &outer.classes[0];
    assert_eq!(
        categories(inner),
        [Some(C::EnumMembers), Some(C::NestedClasses)]
    );
    assert_eq!(categories(&inner.classes[0]), [Some(C::Constants)]);
    assert_eq!(inner.classes[0].qualified_name, "Outer.Inner.Deeper");
}
#[test]
fn method_precedence_and_fields() {
    let s = structure(
        "from functools import cached_property as cached
class A:
    attr: str
    LIMIT: int = 1
    __slots__: tuple = ()
    def __post_init__(self): pass
    @property
    def item(self): pass
    @item.getter
    def item(self): pass
    @item.deleter
    def item(self): pass
    @cached
    def _value(self): pass
    @outer
    @staticmethod
    async def __init__(): pass
    @staticmethod
    @classmethod
    def mixed(): pass
    property = replacement
    @property
    def _shadow(self): pass
",
    );
    use C::*;
    assert_eq!(
        categories(&s.classes[0]),
        [
            Some(ClassVariables),
            Some(Constants),
            Some(Slots),
            Some(PostInitializers),
            Some(Properties),
            Some(Properties),
            Some(Properties),
            Some(Properties),
            Some(StaticMethods),
            None,
            Some(ClassVariables),
            Some(ProtectedMethods)
        ]
    );
}
#[test]
fn overload_groups_anchor_at_first_signature() {
    let source = "from typing import overload as ov
class A:
    @staticmethod
    def late(): pass
    @ov
    def run(self,x:int): ...
    @ov
    def run(self,x:str): ...
    def run(self,x): return x
    @ov
    @classmethod
    def mixed(cls): ...
    @ov
    @staticmethod
    def mixed(): ...
    @ov
    @classmethod
    def group(cls): ...
    @ov
    @classmethod
    def group(cls,x): ...
";
    let s = structure(source);
    let scope = &s.classes[0];
    assert_eq!(
        categories(scope),
        [
            Some(C::StaticMethods),
            Some(C::PublicMethods),
            None,
            Some(C::ClassMethods)
        ]
    );
    let group = &scope.elements[1];
    assert_eq!(&source[group.diagnostic.clone()], "def run");
    assert_eq!(group.constituents.len(), 3);
    assert_eq!(
        group.range,
        group.constituents[0].start..group.constituents[2].end
    );
    assert_eq!(validate(&s, &CanonicalOrder::default()).len(), 1);
}
#[test]
fn maximum_rank_survives_ties_and_unknown_statements() {
    let s = structure(
        "import os
def _first(): pass
def __second(): pass
log()
class C: pass
def run(): pass
X = 1
import sys
",
    );
    let order = CanonicalOrder::default();
    let result = validate(&s, &order);
    assert_eq!(result, validate(&s, &order));
    let pairs: Vec<_> = result
        .into_iter()
        .map(|v| {
            let Violation::PSC002(c) = v else {
                panic!("wrong rule")
            };
            (c.offending.name.as_deref(), c.preceding.name.as_deref())
        })
        .collect();
    assert_eq!(
        pairs,
        ["C", "run", "X", "sys"].map(|n| (Some(n), Some("_first")))
    );
}
#[test]
fn custom_module_order_is_independent() {
    let s = structure(
        "def run(): pass
class A:
    def _last(self): pass
    def first(self): pass
",
    );
    let order = CanonicalOrder {
        module: Order::<M>::from_groups(&[M::ALL]).unwrap(),
        ..Default::default()
    };
    assert!(
        matches!(&validate(&s,&order)[..],[Violation::PSC001(c)] if c.scope.qualified_name == "A")
    );
}
#[test]
fn invalid_orders_are_rejected() {
    assert!(matches!(
        Order::<M>::from_groups(&[&[]]),
        Err(OrderError::EmptyGroup)
    ));
    assert!(matches!(
        Order::<M>::from_groups(&[&[M::Imports], M::ALL]),
        Err(OrderError::Duplicate(M::Imports))
    ));
    assert!(matches!(
        Order::<C>::from_groups(&[&C::ALL[1..]]),
        Err(OrderError::Missing(C::ClassVariables))
    ));
}

#[test]
fn generic_class_parameters_shadow_imports_in_bases_and_bodies() {
    let scope = structure(
        "from enum import Enum
class Outer[Enum](Enum):
    class Inner:
        class Deep(Enum):
            X = 1
class After(Enum):
    X = 2
",
    );
    assert_eq!(categories(&scope), [Some(M::Imports), None, Some(M::Enums)]);
    let deep = &scope.classes[0].classes[0].classes[0];
    assert_eq!(categories(deep), [Some(C::Constants)]);
    assert_eq!(categories(&scope.classes[1]), [Some(C::EnumMembers)]);
}

#[test]
fn conditional_ignore_list_prevents_speculative_enum_members() {
    let scope = structure(
        "from enum import Enum
class State(Enum):
    if condition:
        _ignore_ = 'temporary'
    temporary = 1
    _ignore_ = ['other']
    ACTIVE = 2
",
    );
    assert_eq!(
        categories(&scope.classes[0]),
        [None, None, None, Some(C::EnumMembers)]
    );
}

#[test]
fn each_scope_uses_custom_class_order() {
    let scope = structure(
        "class Outer:
    class Inner:
        field = 1
        def run(self): pass
    def run(self): pass
",
    );
    assert!(validate(&scope, &CanonicalOrder::default()).is_empty());
    let rest: Vec<_> = C::ALL
        .iter()
        .copied()
        .filter(|c| *c != C::PublicMethods)
        .collect();
    let order = CanonicalOrder {
        class: Order::<C>::from_groups(&[&[C::PublicMethods], &rest]).unwrap(),
        ..Default::default()
    };
    let violations = validate(&scope, &order);
    let [Violation::PSC001(outer), Violation::PSC001(inner)] = &violations[..] else {
        panic!("expected two class violations")
    };
    assert_eq!(outer.scope.qualified_name, "Outer");
    assert_eq!(outer.preceding.category, Some(C::NestedClasses));
    assert_eq!(inner.scope.qualified_name, "Outer.Inner");
    assert_eq!(inner.preceding.category, Some(C::ClassVariables));
}

#[test]
fn parameter_defaults_invalidate_only_enclosing_bindings() {
    for (definition, expected) in [
        ("f = lambda x=(Base := object): x", None),
        ("f = lambda *, x=(Base := object): x", None),
        ("f = lambda x=(lambda y=(Base := object): y): x", None),
        ("def f(x=(Base := object)): pass", None),
        ("if flag:\n    f = lambda x=(Base := object): x", None),
        ("f = lambda: (Base := object)", Some(M::Enums)),
        ("f = lambda: (lambda x=(Base := object): x)", Some(M::Enums)),
        (
            "def f():\n    global Base\n    Base = object",
            Some(M::Enums),
        ),
        ("f = lambda Base: Base", Some(M::Enums)),
        (
            "class Inner:\n    f = lambda x=(Base := object): x",
            Some(M::Enums),
        ),
    ] {
        let scope = structure(&format!(
            "from enum import Enum as Base, IntEnum\n{definition}\nclass Other(Base): pass\nclass Ints(IntEnum): pass"
        ));
        assert_eq!(scope.elements[2].category, expected, "{definition}");
        assert_eq!(scope.elements[3].category, Some(M::Enums), "{definition}");
    }
}

#[test]
fn enum_member_decorators_resolve_in_the_declaring_class() {
    for (import, member, nonmember) in [
        ("import enum", "enum.member", "enum.nonmember"),
        ("import enum as e", "e.member", "e.nonmember"),
        ("from enum import member, nonmember", "member", "nonmember"),
        ("from enum import member as m, nonmember as n", "m", "n"),
    ] {
        let scope = structure(&format!(
            "from enum import Enum\n{import}
class Outer:
    class E(Enum):
        @{member}
        async def f(): pass
        A = 1
        @{nonmember}
        def _helper(self): pass
        @{member}
        def late(): pass
    @{member}
    def ordinary(self): pass"
        ));
        let nested = &scope.classes[0].classes[0];
        assert_eq!(
            categories(nested),
            [
                Some(C::EnumMembers),
                Some(C::EnumMembers),
                Some(C::ProtectedMethods),
                Some(C::EnumMembers),
            ]
        );
        assert_eq!(
            scope.classes[0].elements[1].category,
            Some(C::PublicMethods)
        );
        let hits = validate(&scope, &CanonicalOrder::default());
        let [Violation::PSC001(hit)] = hits.as_slice() else {
            panic!("expected one class conflict")
        };
        assert_eq!(hit.scope.qualified_name, "Outer.E");
        assert_eq!(hit.offending.name.as_deref(), Some("late"));
        assert_eq!(hit.preceding.name.as_deref(), Some("_helper"));
    }
}

#[test]
fn enum_member_decorator_precedence_and_exclusions() {
    let scope = structure(
        "from enum import Enum, member, nonmember
class E(Enum):
    _ignore_ = 'omit'
    @member
    def omit(): pass
    @member
    def __private(): pass
    @member
    def __repr__(): pass
    @member
    @staticmethod
    def forced(): pass
    @staticmethod
    @member
    def descriptor(): pass
    @wrapper
    @member
    def uncertain(): pass
    @nonmember
    @property
    def prop(self): pass
    @nonmember
    @member
    def wrapped(): pass
    @nonmember
    @nonmember
    def twice(): pass
    @member
    @nonmember
    def explicit(): pass
    member = replacement
    @member
    def ordinary(self): pass
from unrelated import member
class Other(Enum):
    @member
    def f(self): pass
",
    );
    assert_eq!(
        categories(&scope.classes[0]),
        [
            None,
            None,
            None,
            None,
            Some(C::EnumMembers),
            Some(C::StaticMethods),
            None,
            Some(C::Properties),
            None,
            None,
            Some(C::EnumMembers),
            None,
            Some(C::PublicMethods),
        ]
    );
    assert_eq!(categories(&scope.classes[1]), [Some(C::PublicMethods)]);
}

#[test]
fn encoding_cookies_follow_physical_lines_and_preserve_byte_ranges() {
    for first in ["\r", "\n", "\r\n"] {
        for second in ["\r", "\n", "\r\n"] {
            for bom in ["", "\u{feff}"] {
                for (line1, line2, valid) in [
                    ("# coding: latin-1", "pass", false),
                    ("# coding=UTF_8", "# coding: ascii", true),
                    ("#!/usr/bin/python", "# coding: latin-1", false),
                    (" \t", "# coding: utf8", true),
                    ("pass", "# coding: ascii", true),
                    ("# heading", "pass", true),
                ] {
                    let source = format!(
                        "{bom}{line1}{first}{line2}{second}# coding: latin-1\r# coding: ascii\rclass Café: pass"
                    );
                    let result = analyze("input.py", source.as_bytes());
                    if valid {
                        let scope = result.unwrap();
                        let header = "class Café";
                        let start = source.find(header).unwrap();
                        assert_eq!(
                            scope.elements.last().unwrap().diagnostic,
                            start..start + header.len()
                        );
                    } else {
                        assert!(
                            matches!(result, Err(ProcessingError::File(_))),
                            "{source:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn eager_class_headers_resolve_each_binding_at_its_use() {
    for (header, kind, method, field) in [
        (
            "class E(Enum, metaclass=(lambda _=(member := staticmethod): type(Enum))()):",
            Some(M::Enums),
            C::PublicMethods,
            C::EnumMembers,
        ),
        (
            "member = staticmethod\nclass E(Enum):",
            Some(M::Enums),
            C::PublicMethods,
            C::EnumMembers,
        ),
        (
            "class E(Enum, metaclass=type(Enum if (member := staticmethod) else Enum)):",
            Some(M::Enums),
            C::PublicMethods,
            C::EnumMembers,
        ),
        (
            "class E(Enum, metaclass=(Enum := type(Enum))):",
            Some(M::Enums),
            C::EnumMembers,
            C::EnumMembers,
        ),
        (
            "@dataclass(eq=bool(member := staticmethod))\nclass E(Enum):",
            Some(M::Enums),
            C::PublicMethods,
            C::EnumMembers,
        ),
        (
            "@dataclass(eq=bool(Enum := object))\nclass E(Enum):",
            None,
            C::PublicMethods,
            C::Constants,
        ),
        (
            "class E(Enum, metaclass=type(Enum) if (lambda: (member := staticmethod)) else type):",
            Some(M::Enums),
            C::EnumMembers,
            C::EnumMembers,
        ),
        ("class E:", Some(M::Classes), C::PublicMethods, C::Constants),
        (
            "class E(Enum):",
            Some(M::Enums),
            C::EnumMembers,
            C::EnumMembers,
        ),
    ] {
        let scope = structure(&format!(
            "from dataclasses import dataclass\nfrom enum import Enum, member, member as alias\n{header}\n    @member\n    def f(): pass\n    A = 1\n    @alias\n    def g(): pass"
        ));
        let alias = if kind == Some(M::Enums) {
            C::EnumMembers
        } else {
            C::PublicMethods
        };
        assert_eq!(scope.elements.last().unwrap().category, kind, "{header}");
        assert_eq!(
            categories(&scope.classes[0]),
            [Some(method), Some(field), Some(alias)],
            "{header}"
        );
    }
}

#[test]
fn base_expression_writes_affect_later_bases() {
    let scope = structure(
        "from pydantic import RootModel as R, BaseModel as B\nclass E(R[(B := object)], B): pass\nclass Later(B): pass",
    );
    assert_eq!(categories(&scope), [Some(M::Imports), None, None]);
}

#[test]
fn nested_headers_write_into_the_enclosing_class_only() {
    let scope = structure(
        "from enum import Enum, member
class Outer(Enum):
    class Inner(Enum, metaclass=type(Enum) if (member := staticmethod) else type):
        @member
        def inside(): pass
    @member
    def outside(): pass
class Later(Enum):
    @member
    def later(): pass",
    );
    let outer = &scope.classes[0];
    assert_eq!(
        categories(outer),
        [Some(C::NestedClasses), Some(C::PublicMethods)]
    );
    assert_eq!(categories(&outer.classes[0]), [Some(C::EnumMembers)]);
    assert_eq!(categories(&scope.classes[1]), [Some(C::EnumMembers)]);
}

#[test]
fn class_name_shadows_import_after_its_own_body() {
    let scope = structure(
        "import enum
from enum import Enum
class enum(enum.Enum):
    @enum.member
    def inside(): pass
class Later(Enum):
    @enum.member
    def later(): pass",
    );
    assert_eq!(scope.elements[2].category, Some(M::Enums));
    assert_eq!(categories(&scope.classes[0]), [Some(C::EnumMembers)]);
    assert_eq!(categories(&scope.classes[1]), [Some(C::PublicMethods)]);
}

#[test]
fn complexity_budget_follows_logical_lines() {
    let items = "    1,\n".repeat(130);
    let source = format!("ITEMS = [\n{items}]\n");
    assert!(analyze("items.py", source.as_bytes()).is_ok());
    let chain = format!("ITEM = (1{} )", "\n    + 1".repeat(130));
    assert!(matches!(
        analyze("chain.py", chain.as_bytes()),
        Err(ProcessingError::Limit(_))
    ));
    assert!(analyze("items.py", "ITEM = 1\n".repeat(130).as_bytes()).is_ok());
}

#[test]
fn expression_cost_includes_active_and_deferred_prefixes() {
    for n in [255, 256, 257] {
        let unary = format!("{}x", "-".repeat(n - 1));
        assert_eq!(analyze("x.py", unary.as_bytes()).is_ok(), n <= 256);
    }
    for n in [31, 32, 33] {
        let valid = format!("{}x{}", "(".repeat(n), ")".repeat(n));
        assert_eq!(analyze("x.py", valid.as_bytes()).is_ok(), n <= 32);
    }
    let siblings = "0,".repeat(130);
    for source in [
        format!("[{siblings}"),
        format!("[{siblings})"),
        format!("[{siblings}])"),
        format!("[{siblings}$]"),
        format!("[{siblings}lambda: {}0]", "-".repeat(256)),
        format!("[{siblings}[x for x in {}xs]]", "-".repeat(256)),
        format!("[{siblings}(x for x in {}xs)]", "-".repeat(256)),
        format!("[{siblings}f'{{{}x}}']", "-".repeat(256)),
        format!("[{siblings}t'{{{}x}}']", "-".repeat(256)),
        format!("[{siblings}lambda x, y]"),
        format!("{}[{},x]", "-".repeat(130), "-".repeat(130)),
        format!("x{}", " + \\\n x".repeat(130)),
    ] {
        assert!(
            matches!(
                analyze("x.py", source.as_bytes()),
                Err(ProcessingError::Limit(_))
            ),
            "{source}"
        );
    }
    for source in ["[)", "[1,", ")", "a =", "$", "[1, +]", "f'{x'", "t'{x'"] {
        assert!(
            matches!(
                analyze("x.py", source.as_bytes()),
                Err(ProcessingError::Syntax { .. })
            ),
            "{source}"
        );
    }
    for source in [
        "lambda x: x",
        "[x for x in y]",
        "(x for x in y)",
        "f'{x}'",
        "t'{x}'",
    ] {
        assert!(analyze("x.py", source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn wide_elements_have_independent_expression_costs() {
    let siblings = "0,\n".repeat(130);
    let interpolation = "f'{value}', ".repeat(65);
    let templates = "t'{value}', ".repeat(65);
    let dictionary: String = (0..100)
        .map(|n| format!("{n}: lambda x, y=1: x + y,\n"))
        .collect();
    let generators = "(item for item in values), ".repeat(65);
    for source in [
        format!("[{siblings}lambda: 0]"),
        format!("[{siblings}lambda x, y: x + y]"),
        format!("[{siblings}lambda fn=lambda x, y=0: x + y, z=2: fn(z)]"),
        format!("[{siblings}lambda x: lambda y, z: (x, y, z)]"),
        format!("{{{dictionary}}}"),
        format!("call({interpolation}{templates})"),
        format!("[{siblings}[x for x, y in values], 1, (x for x in y), 2]"),
        format!("call({generators})"),
        format!("call([({siblings}f'{{x}}')], \\\n[lambda x, y: x + y, {siblings}0])"),
        format!("{}[{siblings}lambda: 0]{}", "(".repeat(29), ")".repeat(29)),
    ] {
        assert!(analyze("wide.py", source.as_bytes()).is_ok(), "{source}");
    }
}

#[test]
fn separators_inside_lambda_headers_and_comprehension_targets_keep_their_cost() {
    let parameters: String = (0..130).map(|n| format!("p{n}=0,")).collect();
    let targets: String = (0..130).map(|n| format!("p{n},")).collect();
    let long_default = "0 + ".repeat(130);
    for source in [
        format!("[lambda {parameters}: 0, 1]"),
        format!("[lambda fn=lambda {parameters}: 0, z=2: fn(z), 1]"),
        format!("[lambda fn=lambda a, b: a, z={long_default}0: fn(z), 1]"),
        format!("[[0 for {targets} in rows], 1]"),
        format!("[(0 for {targets} in rows), 1]"),
        format!("call(0){}(f'{{x}}', 1)", ".f(0)".repeat(130)),
        format!("({})", ["[build(key=key) for key in keys]"; 24].join(" + ")),
        format!("{}[{},lambda: 0]", "-".repeat(130), "-".repeat(130)),
    ] {
        let Err(ProcessingError::Limit(message)) = analyze("cost.py", source.as_bytes()) else {
            panic!("expected expression limit for {source}");
        };
        assert!(
            message.contains("expression complexity limit of 256"),
            "{message}"
        );
    }
}

#[test]
fn from_import_reports_the_local_name_of_a_single_binding() {
    let scope = structure(
        "from math import sqrt
from math import sqrt as root
from math import sqrt, floor
",
    );

    let names: Vec<_> = scope.elements.iter().map(|e| e.name.as_deref()).collect();
    assert_eq!(names, [Some("sqrt"), Some("root"), None]);
}

#[test]
fn type_alias_diagnostic_highlights_the_declaration_name() {
    let source = "type Pair[T] = tuple[T, T]\n";
    let scope = structure(source);

    assert_eq!(&source[scope.elements[0].diagnostic.clone()], "type Pair");
}

#[test]
fn only_unary_plus_or_minus_on_numbers_count_as_literals() {
    let scope = structure(
        "SIGNED = -1
NEGATED_NAME = -other
INVERTED = ~1
",
    );

    assert_eq!(categories(&scope), [Some(M::Constants), None, None]);
}

#[test]
fn dictionary_constants_require_literal_keys_and_values_without_unpacking() {
    let scope = structure(
        "PLAIN = {'key': 1}
UNPACKED = {**{'key': 1}}
COMPUTED_KEY = {key: 1}
COMPUTED_VALUE = {'key': value}
",
    );

    assert_eq!(categories(&scope), [Some(M::Constants), None, None, None]);
}

#[test]
fn literal_constant_names_require_an_uppercase_letter_and_no_lowercase_letters() {
    let scope = structure(
        "MAX_2 = 1
Mixed = 2
lowercase = 3
_ = 4
",
    );

    assert_eq!(categories(&scope), [Some(M::Constants), None, None, None]);
}

#[test]
fn nested_enum_preserves_members_outside_a_literal_ignore_tuple() {
    let scope = structure(
        "from enum import Enum
class Outer:
    class State(Enum):
        _ignore_ = ('scratch', 'helper')
        scratch = 1
        helper = 2
        ACTIVE = 3
",
    );

    let nested_enum = &scope.classes[0].classes[0];
    assert_eq!(
        categories(nested_enum),
        [None, None, None, Some(C::EnumMembers)]
    );
}

#[test]
fn explicit_object_base_keeps_a_class_in_the_regular_category() {
    let scope = structure("class Plain(object): pass\n");

    assert_eq!(categories(&scope), [Some(M::Classes)]);
}

#[test]
fn agreeing_special_bases_are_recognized_and_conflicting_bases_are_ambiguous() {
    let scope = structure(
        "from enum import Enum, IntEnum
class SameKind(IntEnum, Enum):
    ACTIVE = 1
class Conflicting(ValueError, Enum):
    FAILURE = 'failure'
",
    );

    assert_eq!(categories(&scope), [Some(M::Imports), Some(M::Enums), None]);
}

#[test]
fn main_guard_requires_both_the_module_name_and_main_literal() {
    let scope = structure(
        "if __name__ == '__main__': pass
if __name__ == 'other': pass
if '__main__' == alias: pass
",
    );

    assert_eq!(categories(&scope), [Some(M::MainGuard), None, None]);
}

#[test]
fn binding_writes_preserve_uncertainty_without_entering_child_scopes() {
    let cases = [
        ("if enabled:\n    class Holder:\n        E = object\n", true),
        ("if enabled:\n    from other import Enum as E\n", false),
        ("E: object\n", true),
        ("E: object = object\n", false),
        ("values = [x for x in (E := values)]\n", false),
        (
            "try:\n    work()\nexcept Exception as E:\n    pass\n",
            false,
        ),
        ("match value:\n    case E:\n        pass\n", false),
        (
            "match value:\n    case {'tag': 1} as E:\n        pass\n",
            false,
        ),
        ("match value:\n    case [*E]:\n        pass\n", false),
        (
            "match value:\n    case {'tag': tag, **E}:\n        pass\n",
            false,
        ),
        ("values = [x for x in items if (E := value)]\n", false),
    ];
    for (writes, recognized) in cases {
        let source = format!(
            "from enum import Enum as E\ndef before(): pass\n{writes}class Result(E):\n    A = 1\n"
        );
        let scope = structure(&source);
        assert_eq!(
            scope.elements.last().unwrap().category,
            recognized.then_some(M::Enums),
            "{writes}"
        );
        assert_eq!(
            scope.classes.last().unwrap().elements[0].category,
            Some(if recognized {
                C::EnumMembers
            } else {
                C::Constants
            }),
            "{writes}"
        );
        let violations = validate(&scope, &CanonicalOrder::default());
        assert_eq!(violations.len(), usize::from(recognized), "{writes}");
    }
}

#[test]
fn source_size_limit_is_inclusive() {
    let documented_limit = 8 * 1024 * 1024;
    for size in [documented_limit - 1, documented_limit, documented_limit + 1] {
        let mut bytes = vec![b' '; size];
        bytes[0] = b'#';
        let result = analyze("comment.py", &bytes);
        if size <= documented_limit {
            assert!(result.unwrap().elements.is_empty());
        } else {
            assert!(
                matches!(result, Err(ProcessingError::Limit(message)) if message.contains("8 MiB"))
            );
        }
    }
}

#[test]
fn significant_token_budget_and_indentation_depth_are_inclusive() {
    for count in [65_535, 65_536, 65_537] {
        let source = "pass\n".repeat(count);
        assert_eq!(
            analyze("tokens.py", source.as_bytes()).is_ok(),
            count <= 65_536
        );
    }
    for depth in [31usize, 32, 33] {
        let mut source = String::new();
        for level in 0..depth {
            source.push_str(&format!("{}if enabled:\n", "    ".repeat(level)));
        }
        source.push_str(&format!("{}pass\n", "    ".repeat(depth)));
        assert_eq!(analyze("depth.py", source.as_bytes()).is_ok(), depth <= 32);
        if depth <= 32 {
            source.push_str(&source.clone());
            assert!(analyze("dedent.py", source.as_bytes()).is_ok());
        }
    }
}

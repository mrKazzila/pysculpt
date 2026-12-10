use crate::{ClassCategory, Element, ModuleCategory, Scope};
use std::{collections::HashMap, hash::Hash};

#[derive(Debug, Clone)]
pub struct Order<C>(HashMap<C, usize>);

#[derive(Debug, PartialEq, Eq)]
pub enum OrderError<C> {
    EmptyGroup,
    Duplicate(C),
    Missing(C),
}

fn compile<C: Copy + Eq + Hash>(groups: &[&[C]], all: &[C]) -> Result<Order<C>, OrderError<C>> {
    let mut ranks = HashMap::new();
    for (rank, group) in groups.iter().enumerate() {
        if group.is_empty() {
            return Err(OrderError::EmptyGroup);
        }
        for &category in *group {
            if ranks.insert(category, rank).is_some() {
                return Err(OrderError::Duplicate(category));
            }
        }
    }
    for category in all {
        if !ranks.contains_key(category) {
            return Err(OrderError::Missing(*category));
        }
    }
    Ok(Order(ranks))
}

macro_rules! canonical {
    ($category:ident; $([$($variant:ident),+]),+) => {
        impl Order<$category> {
            pub fn from_groups(groups: &[&[$category]]) -> Result<Self, OrderError<$category>> {
                compile(groups, $category::ALL)
            }
        }
        impl Default for Order<$category> {
            fn default() -> Self {
                use $category::*;
                Self::from_groups(&[$(&[$($variant),+]),+]).expect("complete built-in order")
            }
        }
    };
}
canonical!(ModuleCategory; [Imports], [Constants, TypeAliases, Exceptions], [Enums],
    [Schemas], [Classes], [PublicFunctions], [ProtectedFunctions, PrivateFunctions], [MainGuard]);
canonical!(ClassCategory; [ClassVariables, Constants, Slots, EnumMembers], [NestedClasses],
    [Initializers, PostInitializers], [DunderMethods], [Properties], [PublicMethods],
    [ProtectedMethods, PrivateMethods], [ClassMethods, StaticMethods]);

impl<C: Eq + Hash> Order<C> {
    pub fn priority(&self, category: C) -> usize {
        self.0[&category]
    }
}

#[derive(Default, Debug, Clone)]
pub struct CanonicalOrder {
    pub module: Order<ModuleCategory>,
    pub class: Order<ClassCategory>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Conflict<'a, C> {
    pub scope: &'a Scope<C>,
    pub offending: &'a Element<C>,
    pub preceding: &'a Element<C>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Violation<'a> {
    PSC001(Conflict<'a, ClassCategory>),
    PSC002(Conflict<'a, ModuleCategory>),
}

fn conflicts<'a, C: Copy + Eq + Hash>(
    scope: &'a Scope<C>,
    order: &Order<C>,
) -> impl Iterator<Item = Conflict<'a, C>> {
    let mut maximum = None;
    scope.elements.iter().filter_map(move |element| {
        let rank = order.priority(element.category?);
        match maximum {
            Some((prior, preceding)) if rank < prior => {
                return Some(Conflict {
                    scope,
                    offending: element,
                    preceding,
                });
            }
            Some((prior, _)) if rank == prior => (),
            _ => maximum = Some((rank, element)),
        }
        None
    })
}

pub fn validate<'a>(
    module: &'a Scope<ModuleCategory>,
    order: &CanonicalOrder,
) -> Vec<Violation<'a>> {
    fn classes<'a>(
        scopes: &'a [Scope<ClassCategory>],
        order: &Order<ClassCategory>,
        out: &mut Vec<Violation<'a>>,
    ) {
        for scope in scopes {
            out.extend(conflicts(scope, order).map(Violation::PSC001));
            classes(&scope.classes, order, out);
        }
    }
    let mut out = conflicts(module, &order.module)
        .map(Violation::PSC002)
        .collect();
    classes(&module.classes, &order.class, &mut out);
    out
}

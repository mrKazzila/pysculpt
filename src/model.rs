use std::ops::Range;

/// Half-open byte offsets into the original UTF-8 input (including its BOM).
pub type Span = Range<usize>;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Element<C> {
    pub category: Option<C>,
    pub name: Option<String>,
    pub range: Span,
    pub diagnostic: Span,
    /// Original declarations in an overload group, including its implementation.
    pub constituents: Vec<Span>,
}

/// Ownership is structural. Every element belongs to exactly one scope.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Scope<C> {
    pub qualified_name: String,
    pub range: Span,
    pub elements: Vec<Element<C>>,
    pub classes: Vec<Scope<ClassCategory>>,
}

macro_rules! categories {
    ($name:ident { $($variant:ident => $key:literal),+ $(,)? }) => {
        #[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn key(self) -> &'static str {
                match self { $(Self::$variant => $key),+ }
            }
        }
    };
}

categories!(ModuleCategory {
    Imports=>"imports", Constants=>"constants", TypeAliases=>"type-aliases",
    Exceptions=>"exceptions", Enums=>"enums", Schemas=>"schemas", Classes=>"classes",
    PublicFunctions=>"public-functions", ProtectedFunctions=>"protected-functions",
    PrivateFunctions=>"private-functions", MainGuard=>"main-guard",
});
categories!(ClassCategory {
    ClassVariables=>"class-variables", Constants=>"constants", Slots=>"slots",
    EnumMembers=>"enum-members", NestedClasses=>"nested-classes",
    Initializers=>"initializers", PostInitializers=>"post-initializers", DunderMethods=>"dunder-methods",
    Properties=>"properties", PublicMethods=>"public-methods", ProtectedMethods=>"protected-methods",
    PrivateMethods=>"private-methods", ClassMethods=>"classmethods", StaticMethods=>"staticmethods",
});

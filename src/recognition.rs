use crate::{ClassCategory as C, ModuleCategory as M, bindings::Bindings};
use ruff_python_ast::{
    self as ast, Expr, Stmt, StmtClassDef, StmtFunctionDef,
    helpers::{is_dunder, is_sunder},
    visitor::Visitor,
};
use std::collections::HashSet;

pub fn name(expr: &Expr) -> Option<&str> {
    expr.as_name_expr().map(|n| n.id.as_str())
}

pub fn literal(expr: &Expr) -> bool {
    match expr {
        Expr::NumberLiteral(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_) => true,
        Expr::UnaryOp(e) => {
            matches!(e.op, ast::UnaryOp::UAdd | ast::UnaryOp::USub)
                && e.operand.is_number_literal_expr()
        }
        Expr::Tuple(e) => e.elts.iter().all(literal),
        Expr::List(e) => e.elts.iter().all(literal),
        Expr::Set(e) => e.elts.iter().all(literal),
        Expr::Dict(e) => e
            .items
            .iter()
            .all(|i| i.key.as_ref().is_some_and(literal) && literal(&i.value)),
        _ => false,
    }
}

pub struct Assignment<'a> {
    pub name: &'a str,
    pub target: &'a Expr,
    pub value: Option<&'a Expr>,
    pub annotation: Option<&'a Expr>,
}
impl<'a> Assignment<'a> {
    pub fn from_stmt(stmt: &'a Stmt) -> Option<Self> {
        let (target, value, annotation) = match stmt {
            Stmt::Assign(s) => {
                let [target] = s.targets.as_slice() else {
                    return None;
                };
                (target, Some(s.value.as_ref()), None)
            }
            Stmt::AnnAssign(s) => (
                s.target.as_ref(),
                s.value.as_deref(),
                Some(s.annotation.as_ref()),
            ),
            _ => return None,
        };
        Some(Self {
            name: name(target)?,
            target,
            value,
            annotation,
        })
    }

    fn constant(&self, env: &Bindings) -> bool {
        let Some(value) = self.value else {
            return false;
        };
        let uppercase =
            self.name.chars().any(char::is_uppercase) && !self.name.chars().any(char::is_lowercase);
        (uppercase && literal(value))
            || matches!(
                self.annotation.and_then(|a| env.annotation(a)).as_deref(),
                Some("typing.Final" | "typing_extensions.Final")
            )
    }

    fn calls(&self, env: &Bindings, predicate: impl FnOnce(&str, &ast::Arguments) -> bool) -> bool {
        let Some(Expr::Call(call)) = self.value else {
            return false;
        };
        env.resolve(&call.func)
            .is_some_and(|path| predicate(&path, &call.arguments))
    }

    pub fn module(&self, env: &Bindings) -> Option<M> {
        if self.name == "__all__" || self.calls(env, |path, _| enum_base(path)) {
            return None;
        }
        if self.value.is_some()
            && matches!(
                self.annotation.and_then(|a| env.resolve(a)).as_deref(),
                Some("typing.TypeAlias" | "typing_extensions.TypeAlias")
            )
        {
            Some(M::TypeAliases)
        } else {
            self.constant(env).then_some(M::Constants)
        }
    }
    pub fn class(&self, env: &Bindings, ignored: Option<&Ignore>) -> Option<C> {
        if self.name == "__slots__" {
            return Some(C::Slots);
        }
        if let Some(ignored) = ignored {
            if !ignored.allows_member(self.name) {
                return None;
            }
            let member = self.value.is_some_and(literal)
                || self.calls(env, |path, args| path == "enum.auto" && args.is_empty());
            return member.then_some(C::EnumMembers);
        }
        Some(if self.constant(env) {
            C::Constants
        } else {
            C::ClassVariables
        })
    }
}

#[derive(Default)]
pub struct Ignore {
    names: HashSet<String>,
    dynamic: bool,
}
impl Ignore {
    fn allows_member(&self, name: &str) -> bool {
        !self.dynamic
            && !self.names.contains(name)
            && !is_dunder(name)
            && !is_sunder(name)
            && !name.starts_with("__")
    }
    pub fn update(&mut self, value: Option<&Expr>) {
        let names: Option<Vec<_>> = match value {
            Some(Expr::StringLiteral(s)) => Some(
                s.value
                    .to_str()
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .map(str::to_owned)
                    .collect(),
            ),
            Some(Expr::List(l)) => string_names(&l.elts),
            Some(Expr::Tuple(t)) => string_names(&t.elts),
            _ => None,
        };
        self.dynamic = names.is_none();
        self.names = names.into_iter().flatten().collect();
    }
}
fn string_names(elts: &[Expr]) -> Option<Vec<String>> {
    elts.iter()
        .map(|e| Some(e.as_string_literal_expr()?.value.to_str().to_owned()))
        .collect()
}

fn enum_base(path: &str) -> bool {
    matches!(
        path,
        "enum.Enum" | "enum.IntEnum" | "enum.StrEnum" | "enum.Flag" | "enum.IntFlag"
    )
}

/// Resolve each indicator before applying writes from the rest of its expression.
pub fn class_header(class: &StmtClassDef, env: &mut Bindings) -> Option<M> {
    let mut transparent = true;
    for decorator in &class.decorator_list {
        let e = &decorator.expression;
        let base = e.as_call_expr().map_or(e, |c| &c.func);
        transparent &= env.resolve(base).as_deref() == Some("dataclasses.dataclass");
        env.visit_expr(e);
    }
    let kind = if let Some(params) = class.type_params.as_deref() {
        class_arguments(class, &mut env.with_type_params(Some(params)))
    } else {
        class_arguments(class, env)
    };
    kind.filter(|_| transparent)
}

fn class_arguments(class: &StmtClassDef, env: &mut Bindings) -> Option<M> {
    let mut kind = Some(M::Classes);
    let mut mixin = false;
    for base in class.bases() {
        let path = env.annotation(base).map(std::borrow::Cow::into_owned);
        env.visit_expr(base);
        let category = match (path.as_deref(), base.is_subscript_expr()) {
            (
                Some(
                    "typing.TypedDict"
                    | "typing_extensions.TypedDict"
                    | "pydantic.BaseModel"
                    | "pydantic.RootModel",
                ),
                _,
            ) => M::Schemas,
            (Some(p), false) if enum_base(p) => M::Enums,
            (Some(p), false) if p.strip_prefix("builtins.").is_some_and(exception) => M::Exceptions,
            (Some("builtins.object"), false) => continue,
            (
                Some("builtins.int" | "builtins.str" | "builtins.float" | "builtins.bytes"),
                false,
            ) => {
                mixin = true;
                continue;
            }
            _ => {
                kind = None;
                continue;
            }
        };
        kind = match kind {
            Some(previous) if previous == M::Classes || previous == category => Some(category),
            _ => None,
        };
    }
    for keyword in class.keywords() {
        env.visit_expr(&keyword.value);
    }
    kind.filter(|k| !mixin || *k == M::Enums)
}

pub fn main_guard(stmt: &ast::StmtIf) -> bool {
    let Expr::Compare(cmp) = stmt.test.as_ref() else {
        return false;
    };
    let [a, b] = cmp.operands.as_ref() else {
        return false;
    };
    let matches = |a: &Expr, b: &Expr| {
        name(a) == Some("__name__")
            && b.as_string_literal_expr()
                .is_some_and(|s| s.value.to_str() == "__main__")
    };
    cmp.ops.as_ref() == [ast::CmpOp::Eq] && (matches(a, b) || matches(b, a))
}

pub fn module_function(n: &str) -> Option<M> {
    if is_dunder(n) {
        return None;
    }
    Some(if n.starts_with("__") {
        M::PrivateFunctions
    } else if n.starts_with('_') {
        M::ProtectedFunctions
    } else {
        M::PublicFunctions
    })
}

pub fn overloaded(f: &StmtFunctionDef, env: &Bindings) -> bool {
    f.decorator_list.iter().any(|d| {
        matches!(
            env.resolve(&d.expression).as_deref(),
            Some("typing.overload" | "typing_extensions.overload")
        )
    })
}

pub fn method(f: &StmtFunctionDef, env: &Bindings) -> Option<C> {
    let mut structural = None;
    for (depth, d) in f.decorator_list.iter().enumerate() {
        let category = match env.resolve(&d.expression).as_deref() {
            Some(marker @ ("enum.member" | "enum.nonmember"))
                if let Some(ignored) = &env.ignored =>
            {
                // Only the outermost wrapper is inserted into the Enum namespace.
                if depth != 0 {
                    return structural;
                }
                if !ignored.allows_member(f.name.as_str()) {
                    return None;
                }
                if marker == "enum.member" {
                    return Some(C::EnumMembers);
                }
                // Enum unwraps a nonmember once, exposing its function or descriptor.
                continue;
            }
            Some(
                "builtins.property"
                | "functools.cached_property"
                | "<property>.setter"
                | "<property>.getter"
                | "<property>.deleter",
            ) => C::Properties,
            Some("builtins.classmethod") => C::ClassMethods,
            Some("builtins.staticmethod") => C::StaticMethods,
            _ => continue,
        };
        if structural.is_some_and(|c| c != category) {
            return None;
        }
        structural = Some(category);
    }
    structural.or_else(|| {
        Some(match f.name.as_str() {
            "__init__" => C::Initializers,
            "__post_init__" => C::PostInitializers,
            n if is_dunder(n) => C::DunderMethods,
            n if n.starts_with("__") => C::PrivateMethods,
            n if n.starts_with('_') => C::ProtectedMethods,
            _ => C::PublicMethods,
        })
    })
}

fn exception(name: &str) -> bool {
    matches!(
        name,
        "ArithmeticError"
            | "AssertionError"
            | "AttributeError"
            | "BaseException"
            | "BaseExceptionGroup"
            | "BlockingIOError"
            | "BrokenPipeError"
            | "BufferError"
            | "BytesWarning"
            | "ChildProcessError"
            | "ConnectionAbortedError"
            | "ConnectionError"
            | "ConnectionRefusedError"
            | "ConnectionResetError"
            | "DeprecationWarning"
            | "EOFError"
            | "EncodingWarning"
            | "EnvironmentError"
            | "Exception"
            | "ExceptionGroup"
            | "FileExistsError"
            | "FileNotFoundError"
            | "FloatingPointError"
            | "FutureWarning"
            | "GeneratorExit"
            | "IOError"
            | "ImportCycleError"
            | "ImportError"
            | "ImportWarning"
            | "IndentationError"
            | "IndexError"
            | "InterruptedError"
            | "IsADirectoryError"
            | "KeyError"
            | "KeyboardInterrupt"
            | "LookupError"
            | "MemoryError"
            | "ModuleNotFoundError"
            | "NameError"
            | "NotADirectoryError"
            | "NotImplementedError"
            | "OSError"
            | "OverflowError"
            | "PendingDeprecationWarning"
            | "PermissionError"
            | "ProcessLookupError"
            | "PythonFinalizationError"
            | "RecursionError"
            | "ReferenceError"
            | "ResourceWarning"
            | "RuntimeError"
            | "RuntimeWarning"
            | "StopAsyncIteration"
            | "StopIteration"
            | "SyntaxError"
            | "SyntaxWarning"
            | "SystemError"
            | "SystemExit"
            | "TabError"
            | "TimeoutError"
            | "TypeError"
            | "UnboundLocalError"
            | "UnicodeDecodeError"
            | "UnicodeEncodeError"
            | "UnicodeError"
            | "UnicodeTranslateError"
            | "UnicodeWarning"
            | "UserWarning"
            | "ValueError"
            | "Warning"
            | "ZeroDivisionError"
    )
}

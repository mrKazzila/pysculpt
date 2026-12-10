use crate::{
    ClassCategory as C, Element, ModuleCategory as M, Scope, Span, bindings::Bindings,
    parser::span, recognition::*,
};
use ruff_python_ast::{
    self as ast, ModModule, Stmt, StmtClassDef,
    token::{TokenKind, Tokens},
};
use ruff_python_parser::Parsed;
use ruff_text_size::{Ranged, TextRange};

fn element<C>(stmt: &Stmt, category: Option<C>, tokens: &Tokens) -> Element<C> {
    let range = span(stmt.range());
    let declaration = match stmt {
        Stmt::ClassDef(c) => Some((&c.name, &c.decorator_list)),
        Stmt::FunctionDef(f) => Some((&f.name, &f.decorator_list)),
        _ => None,
    };
    let (name, diagnostic) = if let Some((id, decorators)) = declaration {
        let start = decorators.last().map_or(stmt.start(), |d| d.end());
        let header = TextRange::new(start, id.start());
        let keyword = tokens.in_range(header).iter().find(|t| {
            matches!(
                t.kind(),
                TokenKind::Async | TokenKind::Def | TokenKind::Class
            )
        });
        (
            Some(id.as_str()),
            keyword.map_or(start, |k| k.start()).to_usize()..id.end().to_usize(),
        )
    } else if let Some(a) = Assignment::from_stmt(stmt) {
        (Some(a.name), span(a.target.range()))
    } else {
        let name = match stmt {
            Stmt::TypeAlias(a) => name(&a.name),
            Stmt::Import(s) => import_name(&s.names),
            Stmt::ImportFrom(s) => import_name(&s.names),
            _ => None,
        };
        let diagnostic = match stmt {
            Stmt::TypeAlias(a) => range.start..a.name.end().to_usize(),
            Stmt::If(s) => range.start..s.test.end().to_usize(),
            _ => range.clone(),
        };
        (name, diagnostic)
    };
    Element {
        category,
        name: name.map(str::to_owned),
        range,
        diagnostic,
        constituents: Vec::new(),
    }
}
fn import_name(names: &[ast::Alias]) -> Option<&str> {
    let [alias] = names else { return None };
    Some(alias.asname.as_ref().unwrap_or(&alias.name).as_str())
}

struct Body<C> {
    scope: Scope<C>,
    pending_overload: bool,
}
impl<C: Copy + Eq> Body<C> {
    fn new(qualified_name: String, range: Span) -> Self {
        Self {
            scope: Scope {
                qualified_name,
                range,
                elements: Vec::new(),
                classes: Vec::new(),
            },
            pending_overload: false,
        }
    }
    fn push(&mut self, stmt: &Stmt, category: Option<C>, env: &Bindings, tokens: &Tokens) {
        let mut current = element(stmt, category, tokens);
        let function = stmt.as_function_def_stmt();
        let signature = function.is_some_and(|f| overloaded(f, env));
        if self.pending_overload
            && function.is_some()
            && let Some(previous) = self.scope.elements.last_mut()
            && current.name == previous.name
        {
            previous.constituents.push(current.range.clone());
            previous.range.end = current.range.end;
            if !signature {
                previous.category = category;
            } else if previous.category != category {
                previous.category = None;
            }
        } else {
            if signature {
                current.constituents.push(current.range.clone());
            }
            self.scope.elements.push(current);
        }
        self.pending_overload = signature;
    }
}

pub(crate) fn module(module_name: &str, len: usize, parsed: &Parsed<ModModule>) -> Scope<M> {
    let mut body = Body::new(module_name.into(), 0..len);
    let mut env = Bindings::default();
    let tokens = parsed.tokens();
    for stmt in &parsed.syntax().body {
        let category = match stmt {
            Stmt::ImportFrom(s) if s.is_future_import(ast::PythonVersion::latest()) => None,
            Stmt::Import(_) | Stmt::ImportFrom(_) => Some(M::Imports),
            Stmt::TypeAlias(_) => Some(M::TypeAliases),
            Stmt::ClassDef(c) => {
                let kind = class_header(c, &mut env);
                body.scope
                    .classes
                    .push(class_body(c, c.name.to_string(), kind, &env, tokens));
                kind
            }
            Stmt::FunctionDef(f) => module_function(f.name.as_str()),
            Stmt::If(s) if main_guard(s) => Some(M::MainGuard),
            _ => Assignment::from_stmt(stmt).and_then(|a| a.module(&env)),
        };
        body.push(stmt, category, &env, tokens);
        env.update(stmt, false);
    }
    body.scope
}

fn class_body(
    class: &StmtClassDef,
    qualified: String,
    kind: Option<M>,
    globals: &Bindings,
    tokens: &Tokens,
) -> Scope<C> {
    let mut body = Body::new(qualified, span(class.range()));
    let lexical = globals.with_type_params(class.type_params.as_deref());
    let mut env = Bindings::class_scope(&lexical, kind == Some(M::Enums));
    for stmt in &class.body {
        let category = match stmt {
            Stmt::ClassDef(c) => {
                let qualified = format!("{}.{}", body.scope.qualified_name, c.name);
                let kind = class_header(c, &mut env);
                body.scope
                    .classes
                    .push(class_body(c, qualified, kind, &lexical, tokens));
                Some(C::NestedClasses)
            }
            Stmt::FunctionDef(f) => method(f, &env),
            _ => Assignment::from_stmt(stmt).and_then(|a| a.class(&env, env.ignored.as_ref())),
        };
        body.push(stmt, category, &env, tokens);
        env.update(stmt, category == Some(C::Properties));
        if let Some(ignore) = &mut env.ignored
            && let Some(assignment) = Assignment::from_stmt(stmt)
            && assignment.name == "_ignore_"
            && assignment.value.is_some()
        {
            ignore.update(assignment.value);
        }
    }
    body.scope
}

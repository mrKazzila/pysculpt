use crate::recognition::Ignore;
use ruff_python_ast::{
    self as ast, Expr, Stmt,
    visitor::{self, Visitor},
};
use std::{borrow::Cow, collections::HashMap};

// None records a shadowed name. A star import also shadows untracked builtins.
#[derive(Default)]
pub(crate) struct Bindings<'a> {
    globals: Option<&'a Bindings<'a>>,
    pub ignored: Option<Ignore>,
    names: HashMap<String, Option<String>>,
    star: bool,
}

impl<'a> Bindings<'a> {
    pub fn class_scope(globals: &'a Bindings<'a>, is_enum: bool) -> Self {
        Self {
            globals: Some(globals),
            ignored: is_enum.then(Ignore::default),
            ..Self::default()
        }
    }

    pub fn with_type_params(&'a self, params: Option<&ast::TypeParams>) -> Self {
        let mut scope = Self::class_scope(self, false);
        if let Some(params) = params {
            for param in params {
                scope.bind(param.name().as_str(), None);
            }
        }
        scope
    }

    fn lookup(&self, name: &str) -> Option<Cow<'_, str>> {
        match self.names.get(name) {
            Some(path) => path.as_deref().map(Cow::Borrowed),
            None if self.star => None,
            None => match self.globals {
                Some(globals) => globals.lookup(name),
                None => Some(Cow::Owned(format!("builtins.{name}"))),
            },
        }
    }

    pub fn resolve(&self, expr: &Expr) -> Option<Cow<'_, str>> {
        let mut attributes = Vec::new();
        let mut base = expr;
        while let Expr::Attribute(attribute) = base {
            attributes.push(attribute.attr.as_str());
            base = &attribute.value;
        }
        let Expr::Name(name) = base else {
            return None;
        };
        let mut path = self.lookup(name.id.as_str())?;
        for attribute in attributes.into_iter().rev() {
            let qualified = path.to_mut();
            qualified.push('.');
            qualified.push_str(attribute);
        }
        Some(path)
    }

    pub fn annotation(&self, expr: &Expr) -> Option<Cow<'_, str>> {
        match expr {
            Expr::Subscript(s) => self.resolve(&s.value),
            _ => self.resolve(expr),
        }
    }

    fn bind(&mut self, name: &str, path: Option<String>) {
        if matches!(name, "_ignore_" | "*")
            && let Some(ignore) = &mut self.ignored
        {
            ignore.update(None);
        }
        if name == "*" {
            self.names.clear();
            self.star = true;
        } else {
            self.names.insert(name.to_owned(), path);
        }
    }

    fn imports(&mut self, stmt: &Stmt, definite: bool) -> bool {
        let (names, prefix) = match stmt {
            Stmt::Import(s) => (&s.names, None),
            Stmt::ImportFrom(s) => {
                if s.is_future_import(ast::PythonVersion::latest()) {
                    return true;
                }
                let module = s.module.as_ref().map_or("", |n| n.as_str());
                (&s.names, Some((module, s.level)))
            }
            _ => return false,
        };
        for alias in names {
            let full = alias.name.as_str();
            let root = full.split('.').next().unwrap_or(full);
            let name = alias.asname.as_ref().map_or(root, |n| n.as_str());
            let path = match prefix {
                Some((module, 0)) => Some(format!("{module}.{full}")),
                Some(_) => None,
                None => Some(if alias.asname.is_some() { full } else { root }.to_owned()),
            };
            self.bind(name, path.filter(|_| definite));
        }
        true
    }

    pub fn update(&mut self, stmt: &Stmt, property: bool) {
        if let Stmt::ClassDef(c) = stmt {
            // Direct class headers were visited before descending into the body.
            self.bind(c.name.as_str(), None);
        } else if !self.imports(stmt, true) {
            self.visit_stmt(stmt);
        }
        if property && let Stmt::FunctionDef(f) = stmt {
            self.bind(f.name.as_str(), Some("<property>".into()));
        }
    }
}

// Inspect potential writes, including conditional writes, without entering a child scope.
impl<'a> Visitor<'a> for Bindings<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(f) => {
                for d in &f.decorator_list {
                    self.visit_decorator(d);
                }
                self.visit_parameters(&f.parameters);
                self.bind(f.name.as_str(), None);
            }
            Stmt::ClassDef(c) => {
                for d in &c.decorator_list {
                    self.visit_decorator(d);
                }
                if let Some(args) = &c.arguments {
                    self.visit_arguments(args);
                }
                self.bind(c.name.as_str(), None);
            }
            Stmt::Import(_) | Stmt::ImportFrom(_) => {
                self.imports(stmt, false);
            }
            Stmt::AnnAssign(s) if s.value.is_none() => (),
            _ => visitor::walk_stmt(self, stmt),
        }
    }
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(n) if matches!(n.ctx, ast::ExprContext::Store | ast::ExprContext::Del) => {
                self.bind(n.id.as_str(), None)
            }
            Expr::Lambda(lambda) => {
                // Defaults run in the enclosing scope when the lambda is created.
                if let Some(parameters) = &lambda.parameters {
                    self.visit_parameters(parameters);
                }
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
    fn visit_comprehension(&mut self, comp: &'a ast::Comprehension) {
        self.visit_expr(&comp.iter);
        for condition in &comp.ifs {
            self.visit_expr(condition);
        }
    }
    fn visit_except_handler(&mut self, handler: &'a ast::ExceptHandler) {
        let ast::ExceptHandler::ExceptHandler(h) = handler;
        if let Some(n) = &h.name {
            self.bind(n.as_str(), None);
        }
        visitor::walk_except_handler(self, handler);
    }
    fn visit_pattern(&mut self, pattern: &'a ast::Pattern) {
        let name = match pattern {
            ast::Pattern::MatchAs(p) => &p.name,
            ast::Pattern::MatchStar(p) => &p.name,
            ast::Pattern::MatchMapping(p) => &p.rest,
            _ => &None,
        };
        if let Some(n) = name {
            self.bind(n.as_str(), None);
        }
        visitor::walk_pattern(self, pattern);
    }
}

use crate::{
    cli::Rule,
    runner::{Declaration, ErrorKind, Run},
};
use serde::Serialize;
use std::{
    io::{self, Write},
    path::Path,
};

#[derive(Serialize)]
struct Summary {
    discovered_files: usize,
    checked_files: usize,
    failed_files: usize,
    violation_count: usize,
    error_count: usize,
}

#[derive(Serialize)]
struct Element<'a> {
    name: Option<&'a str>,
    category: &'static str,
    range: &'a pysculpt::Span,
    line: usize,
    column: usize,
}

impl<'a> From<&'a Declaration> for Element<'a> {
    fn from(decl: &'a Declaration) -> Self {
        Self {
            name: decl.source_name.as_deref(),
            category: decl.category,
            range: &decl.range,
            line: decl.location.line,
            column: decl.location.column,
        }
    }
}

#[derive(Serialize)]
struct Violation<'a> {
    rule_id: &'static str,
    rule_name: &'static str,
    path: String,
    scope: Option<&'a str>,
    message: String,
    element: Element<'a>,
    preceding: Element<'a>,
}

#[derive(Serialize)]
struct Error<'a> {
    kind: &'static str,
    path: Option<String>,
    message: &'a str,
    range: Option<&'a pysculpt::Span>,
    line: Option<usize>,
    column: Option<usize>,
}

#[derive(Serialize)]
struct Report<'a> {
    schema_version: u32,
    summary: Summary,
    violations: Vec<Violation<'a>>,
    errors: Vec<Error<'a>>,
}

fn write(report: &Report<'_>) -> io::Result<()> {
    // Serialize before writing so serialization failures cannot leave a partial document.
    let bytes = serde_json::to_vec(report).map_err(io::Error::other)?;
    let mut out = io::stdout().lock();
    out.write_all(&bytes)?;
    writeln!(out)
}

pub fn failure(kind: &'static str, path: Option<&Path>, message: &str) -> io::Result<()> {
    write(&Report {
        schema_version: 1,
        summary: Summary {
            discovered_files: 0,
            checked_files: 0,
            failed_files: 0,
            violation_count: 0,
            error_count: 1,
        },
        violations: Vec::new(),
        errors: vec![Error {
            kind,
            path: path.map(|p| p.to_string_lossy().into_owned()),
            message,
            range: None,
            line: None,
            column: None,
        }],
    })
}

pub fn report(run: &Run) -> io::Result<()> {
    write(&Report {
        schema_version: 1,
        summary: Summary {
            discovered_files: run.discovered,
            checked_files: run.checked,
            failed_files: run.discovered - run.checked,
            violation_count: run.diagnostics.len(),
            error_count: run.errors.len(),
        },
        violations: run
            .diagnostics
            .iter()
            .map(|d| Violation {
                rule_id: d.rule,
                rule_name: Rule::parse(d.rule)
                    .expect("supported diagnostic rule")
                    .metadata()
                    .name,
                path: d.path.to_string_lossy().into_owned(),
                scope: d.scope.as_deref(),
                message: format!(
                    "'{}' ({}) must precede '{}' ({}, line {})",
                    d.offending.name,
                    d.offending.category.replace('-', " "),
                    d.preceding.name,
                    d.preceding.category.replace('-', " "),
                    d.preceding.location.line
                ),
                element: (&d.offending).into(),
                preceding: (&d.preceding).into(),
            })
            .collect(),
        errors: run
            .errors
            .iter()
            .map(|e| Error {
                kind: match e.kind {
                    ErrorKind::Discovery => "discovery",
                    ErrorKind::Read => "read",
                    ErrorKind::Encoding => "encoding",
                    ErrorKind::Parse => "parse",
                    ErrorKind::File => "file",
                },
                path: Some(e.path.to_string_lossy().into_owned()),
                message: &e.message,
                range: e.position.as_ref().map(|(range, _)| range),
                line: e.position.as_ref().map(|(_, location)| location.line),
                column: e.position.as_ref().map(|(_, location)| location.column),
            })
            .collect(),
    })
}

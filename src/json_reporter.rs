use crate::{
    cli::Rule,
    runner::{Declaration, ErrorKind, Run},
};
use serde::Serialize;
use std::{
    io::{self, BufWriter, Seek, Write},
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
            name: decl.named.then_some(decl.name.as_str()),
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
struct Report<V, E> {
    schema_version: u32,
    summary: Summary,
    violations: V,
    errors: E,
}

fn write(report: &impl Serialize) -> io::Result<()> {
    // Serialize before writing so serialization failures cannot leave a partial document.
    let mut spool = tempfile::tempfile()?;
    {
        let mut writer = BufWriter::new(&mut spool);
        serde_json::to_writer(&mut writer, report).map_err(io::Error::other)?;
        writer.flush()?;
    }
    spool.rewind()?;
    let mut out = io::stdout().lock();
    io::copy(&mut spool, &mut out)?;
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
        violations: Vec::<Violation>::new(),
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
        violations: Violations(&run.diagnostics),
        errors: Errors(&run.errors),
    })
}

struct Violations<'a>(&'a [crate::runner::Diagnostic]);
struct Errors<'a>(&'a [crate::runner::Failure]);

impl Serialize for Violations<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|d| {
            Violation {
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
            }
        }))
    }
}

impl Serialize for Errors<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|e| Error {
            kind: match e.kind {
                ErrorKind::Budget => "execution",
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
        }))
    }
}

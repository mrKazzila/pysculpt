use crate::{cli::Rule, config::EffectiveConfig, discovery::Discovery};
use pysculpt::{Conflict, Element, ProcessingError, Span, Violation, analyze, validate};
use ruff_source_file::UniversalNewlines;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Location {
    pub line: usize,
    pub column: usize,
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        let bytes = text.as_bytes();
        for (index, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' || (byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                starts.push(index + 1);
            }
        }
        Self { text, starts }
    }

    fn location(&self, offset: usize) -> Location {
        let line = self.starts.partition_point(|start| *start <= offset);
        let prefix = &self.text[self.starts[line - 1]..offset];
        let prefix = if line == 1 {
            prefix.trim_start_matches('\u{feff}')
        } else {
            prefix
        };
        Location {
            line,
            column: 1 + prefix.chars().count(),
        }
    }

    fn excerpt(&self, line: usize) -> Option<String> {
        let end = self.starts.get(line).copied().unwrap_or(self.text.len());
        let text = self.text[self.starts[line - 1]..end].trim_end_matches(['\r', '\n']);
        let text = if line == 1 {
            text.trim_start_matches('\u{feff}')
        } else {
            text
        };
        (text.len() <= 240 && text.chars().all(|c| !c.is_control() || c == '\t'))
            .then(|| text.to_owned())
    }

    fn declaration<C: Copy>(
        &self,
        element: &Element<C>,
        key: fn(C) -> &'static str,
    ) -> Declaration {
        let range = element.diagnostic.clone();
        let location = self.location(range.start);
        let category = key(element
            .category
            .expect("validator compares ranked declarations"));
        let name = element.name.clone().unwrap_or_else(|| {
            self.text[range.clone()]
                .universal_newlines()
                .next()
                .map(|line| line.as_str())
                .unwrap_or(category)
                .chars()
                .take(100)
                .collect()
        });
        Declaration {
            category,
            source_name: element.name.clone(),
            name,
            location,
            range,
        }
    }
}

pub struct Declaration {
    pub category: &'static str,
    pub name: String,
    pub source_name: Option<String>,
    pub location: Location,
    pub range: Span,
}

pub struct Diagnostic {
    pub path: PathBuf,
    pub rule: &'static str,
    pub scope: Option<String>,
    pub excerpt: Option<String>,
    pub offending: Declaration,
    pub preceding: Declaration,
}

impl Diagnostic {
    fn new<C: Copy>(
        path: &Path,
        rule: &'static str,
        class: bool,
        conflict: Conflict<'_, C>,
        lines: &Lines<'_>,
        key: fn(C) -> &'static str,
    ) -> Self {
        let offending = lines.declaration(conflict.offending, key);
        Self {
            excerpt: lines.excerpt(offending.location.line),
            path: path.into(),
            rule,
            scope: class.then(|| conflict.scope.qualified_name.clone()),
            offending,
            preceding: lines.declaration(conflict.preceding, key),
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum ErrorKind {
    Discovery,
    Read,
    Encoding,
    Parse,
    File,
}

pub struct Failure {
    pub path: PathBuf,
    pub kind: ErrorKind,
    pub message: String,
    pub position: Option<(Span, Location)>,
}

pub struct Run {
    pub discovered: usize,
    pub checked: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub errors: Vec<Failure>,
}

impl Run {
    pub fn exit_code(&self) -> u8 {
        if !self.errors.is_empty() {
            2
        } else {
            u8::from(!self.diagnostics.is_empty())
        }
    }
}

fn check_file(path: &Path, config: &EffectiveConfig) -> Result<Vec<Diagnostic>, Failure> {
    let fail = |kind, message, position| Failure {
        path: path.into(),
        kind,
        message,
        position,
    };
    let bytes = fs::read(path).map_err(|e| fail(ErrorKind::Read, e.to_string(), None))?;
    // M1 accepts only UTF-8. Both successful parses and syntax errors imply valid text.
    let lines = || Lines::new(std::str::from_utf8(&bytes).expect("parser accepted UTF-8"));
    let scope = analyze(&path.to_string_lossy(), &bytes).map_err(|error| match error {
        ProcessingError::File(message) => {
            let kind = if bytes.len() >= u32::MAX as usize {
                ErrorKind::File
            } else {
                ErrorKind::Encoding
            };
            fail(kind, message, None)
        }
        ProcessingError::Syntax { message, range } => {
            let location = lines().location(range.start);
            fail(ErrorKind::Parse, message, Some((range, location)))
        }
    })?;
    if config.rules.is_empty() {
        return Ok(Vec::new());
    }
    let conflicts = validate(&scope, &config.order);
    if conflicts.is_empty() {
        return Ok(Vec::new());
    }
    let lines = lines();
    let mut records: Vec<_> = conflicts
        .into_iter()
        .filter_map(|violation| match violation {
            Violation::PSC001(c) if config.rules.contains(&Rule::Psc001) => Some(Diagnostic::new(
                path,
                Rule::Psc001.metadata().id,
                true,
                c,
                &lines,
                pysculpt::ClassCategory::key,
            )),
            Violation::PSC002(c) if config.rules.contains(&Rule::Psc002) => Some(Diagnostic::new(
                path,
                Rule::Psc002.metadata().id,
                false,
                c,
                &lines,
                pysculpt::ModuleCategory::key,
            )),
            _ => None,
        })
        .collect();
    records.sort_by_key(|d| (d.offending.range.start, d.rule));
    Ok(records)
}

pub fn check(discovery: Discovery, config: &EffectiveConfig) -> Run {
    let mut run = Run {
        discovered: discovery.files.len(),
        checked: 0,
        diagnostics: Vec::new(),
        errors: discovery
            .errors
            .into_iter()
            .map(|(path, message)| Failure {
                path,
                kind: ErrorKind::Discovery,
                message,
                position: None,
            })
            .collect(),
    };
    for path in discovery.files {
        match check_file(&path, config) {
            Ok(records) => {
                run.checked += 1;
                run.diagnostics.extend(records);
            }
            Err(error) => run.errors.push(error),
        }
    }
    run.errors
        .sort_by(|a, b| (&a.path, &a.kind, &a.message).cmp(&(&b.path, &b.kind, &b.message)));
    run
}

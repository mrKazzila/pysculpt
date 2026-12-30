use crate::{
    cache::{Cache, Hit},
    cli::Rule,
    config::EffectiveConfig,
    discovery::{Discovery, SourceFile},
    reporter::TextOutput,
    worker::Parser,
};
use pysculpt::{Conflict, Element, MAX_SOURCE_BYTES, ProcessingError, Span, Violation, validate};
use ruff_source_file::UniversalNewlines;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    time::Instant,
};

pub struct Location {
    pub line: usize,
    pub column: usize,
}

pub(crate) struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
    // Number of Unicode scalar starts before each byte block, including split code points.
    scalar_prefixes: Vec<usize>,
    bom_end: usize,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        let bytes = text.as_bytes();
        let mut scalar_prefixes = Vec::with_capacity(bytes.len() / 256 + 1);
        let mut scalars = 0;
        for (index, &byte) in bytes.iter().enumerate() {
            if index % 256 == 0 {
                scalar_prefixes.push(scalars);
            }
            scalars += usize::from(byte & 0xc0 != 0x80);
            if byte == b'\n' || (byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                starts.push(index + 1);
            }
        }
        if bytes.len().is_multiple_of(256) {
            scalar_prefixes.push(scalars);
        }
        Self {
            text,
            starts,
            scalar_prefixes,
            bom_end: text.len() - text.trim_start_matches('\u{feff}').len(),
        }
    }

    fn scalar_offset(&self, offset: usize) -> usize {
        let block = offset / 256;
        self.scalar_prefixes[block]
            + self.text.as_bytes()[block * 256..offset]
                .iter()
                .filter(|&&byte| byte & 0xc0 != 0x80)
                .count()
    }

    fn line_number(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }

    fn location(&self, offset: usize) -> Location {
        let line = self.line_number(offset);
        let start = self.starts[line - 1].max(self.bom_end.min(offset));
        Location {
            line,
            column: 1 + self.scalar_offset(offset) - self.scalar_offset(start),
        }
    }

    fn excerpt(&self, line: usize) -> Option<&str> {
        let end = self.starts.get(line).copied().unwrap_or(self.text.len());
        let text = self.text[self.starts[line - 1]..end].trim_end_matches(['\r', '\n']);
        let text = if line == 1 {
            text.trim_start_matches('\u{feff}')
        } else {
            text
        };
        (text.len() <= 240 && text.chars().all(|c| !c.is_control() || c == '\t')).then_some(text)
    }

    fn declaration<C: Copy>(
        &self,
        element: &Element<C>,
        key: fn(C) -> &'static str,
    ) -> Declaration {
        let category = key(element
            .category
            .expect("validator compares ranked declarations"));
        self.declaration_at(category, element.name.clone(), element.diagnostic.clone())
    }

    pub(crate) fn declaration_at(
        &self,
        category: &'static str,
        name: Option<String>,
        range: Span,
    ) -> Declaration {
        let location = self.location(range.start);
        let named = name.is_some();
        let name = name.unwrap_or_else(|| {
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
            named,
            name,
            location,
            range,
        }
    }
}

pub struct Declaration {
    pub category: &'static str,
    pub name: String,
    pub named: bool,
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
            excerpt: None,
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
    Budget,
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

impl Failure {
    fn budget(path: PathBuf, message: &str) -> Self {
        Self {
            path,
            kind: ErrorKind::Budget,
            message: message.into(),
            position: None,
        }
    }
}

pub struct Run {
    pub violation_count: usize,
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
            u8::from(self.violation_count > 0)
        }
    }
}

struct CheckContext<'a> {
    cwd: &'a Path,
    config: &'a EffectiveConfig,
    cache: Option<&'a Cache>,
    deadline: Instant,
    include_excerpts: bool,
}

fn check_file(
    source: &SourceFile,
    context: &CheckContext<'_>,
    parser: &mut Parser,
    records: &mut Vec<Diagnostic>,
    remaining: &mut usize,
) -> Result<(), Failure> {
    let CheckContext {
        config,
        cache,
        deadline,
        ..
    } = *context;
    let path = source.path.as_path();
    let fail = |kind, message, position| Failure {
        path: path.into(),
        kind,
        message,
        position,
    };
    let read_error = |e: std::io::Error| fail(ErrorKind::Read, e.to_string(), None);
    let file = source.open().map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(fail(
            ErrorKind::File,
            "Source exceeds the 8 MiB parser size limit".into(),
            None,
        ));
    }
    let ignored = config.file_ignores(context.cwd, path);
    // The worker protocol also caps the module-name field.
    let key = cache
        .filter(|_| path.to_string_lossy().len() <= 128 * 1024)
        .map(|cache| cache.key(path, &bytes, ignored));
    if let Some((cache, key)) = cache.zip(key)
        && let Some(cached) = cache.load(key, &bytes, config)
    {
        if Instant::now() >= deadline {
            return Err(fail(
                ErrorKind::Budget,
                "Incomplete report: run time limit reached".into(),
                None,
            ));
        }
        if let Hit::Violations {
            records: cached,
            lines,
        } = cached
        {
            let start = records.len();
            append_records(
                context,
                records,
                remaining,
                &lines,
                cached.into_iter().map(|mut record| {
                    record.path = path.into();
                    record
                }),
            )?;
            records[start..].sort_by_key(|d| (d.offending.range.start, d.rule));
        }
        return Ok(());
    }
    let (analysis, bytes) = parser
        .analyze(path, bytes)
        .map_err(|error| fail(ErrorKind::File, error.to_string(), None))?;
    // Both successful parses and syntax errors imply valid UTF-8.
    let lines = || Lines::new(std::str::from_utf8(&bytes).expect("parser accepted UTF-8"));
    let (scope, suppressions) = analysis.map_err(|error| match error {
        ProcessingError::File(message) => fail(ErrorKind::Encoding, message, None),
        ProcessingError::Limit(message) => fail(ErrorKind::File, message, None),
        ProcessingError::Syntax { message, range } => {
            let location = lines().location(range.start);
            fail(ErrorKind::Parse, message, Some((range, location)))
        }
    })?;
    if Instant::now() >= deadline {
        return Err(fail(
            ErrorKind::Budget,
            "Incomplete report: run time limit reached".into(),
            None,
        ));
    }
    let conflicts = if config.rules.is_empty() {
        Vec::new()
    } else {
        validate(&scope, &config.order)
    };
    if conflicts.is_empty() {
        if let Some((cache, key)) = cache.zip(key) {
            cache.store(key, &[]);
        }
        return Ok(());
    }
    let lines = lines();
    let start = records.len();
    let visible = |rule: Rule, offset| {
        config.rules.contains(&rule)
            && !ignored[rule.index()]
            && !suppressions.hides(rule, || lines.starts[lines.line_number(offset) - 1])
    };
    let diagnostics = conflicts
        .into_iter()
        .filter_map(|violation| match violation {
            Violation::PSC001(c) if visible(Rule::Psc001, c.offending.diagnostic.start) => {
                Some(Diagnostic::new(
                    path,
                    Rule::Psc001.metadata().id,
                    true,
                    c,
                    &lines,
                    pysculpt::ClassCategory::key,
                ))
            }
            Violation::PSC002(c) if visible(Rule::Psc002, c.offending.diagnostic.start) => {
                Some(Diagnostic::new(
                    path,
                    Rule::Psc002.metadata().id,
                    false,
                    c,
                    &lines,
                    pysculpt::ModuleCategory::key,
                ))
            }
            _ => None,
        });
    append_records(context, records, remaining, &lines, diagnostics)?;
    if let Some((cache, key)) = cache.zip(key) {
        cache.store(key, &records[start..]);
    }
    records[start..].sort_by_key(|d| (d.offending.range.start, d.rule));
    Ok(())
}

fn append_records(
    context: &CheckContext<'_>,
    records: &mut Vec<Diagnostic>,
    remaining: &mut usize,
    lines: &Lines<'_>,
    diagnostics: impl IntoIterator<Item = Diagnostic>,
) -> Result<(), Failure> {
    let start = records.len();
    for mut record in diagnostics {
        // Charge names by their exact allocated size in both fresh and restored records.
        record.scope = record
            .scope
            .map(|scope| scope.into_boxed_str().into_string());
        record.offending.name = record.offending.name.into_boxed_str().into_string();
        record.preceding.name = record.preceding.name.into_boxed_str().into_string();
        // Charge every format the same diagnostic budget, even when it omits excerpts.
        let excerpt = lines.excerpt(record.offending.location.line);
        let cost = std::mem::size_of::<Diagnostic>()
            + record.path.as_os_str().len()
            + record.scope.as_ref().map_or(0, String::capacity)
            + excerpt.map_or(0, str::len)
            + record.offending.name.capacity()
            + record.preceding.name.capacity();
        if cost > *remaining || Instant::now() >= context.deadline {
            records[start..].sort_by_key(|d| (d.offending.range.start, d.rule));
            return Err(Failure::budget(
                record.path,
                "Incomplete report: diagnostic or time limit reached",
            ));
        }
        *remaining -= cost;
        if context.include_excerpts {
            record.excerpt = excerpt.map(str::to_owned);
        }
        records.push(record);
    }
    Ok(())
}

pub fn check(
    cwd: &Path,
    discovery: Discovery,
    config: &EffectiveConfig,
    cache: Option<&Cache>,
    deadline: Instant,
    text: Option<TextOutput>,
) -> io::Result<Run> {
    let context = CheckContext {
        cwd,
        config,
        cache,
        deadline,
        include_excerpts: text.is_none_or(|options| !options.quiet),
    };
    let mut remaining = crate::discovery::REPORT_BYTES - discovery.errors.bytes;
    let mut run = Run {
        violation_count: 0,
        discovered: discovery.files.len(),
        checked: 0,
        diagnostics: Vec::new(),
        errors: discovery
            .errors
            .entries
            .into_iter()
            .map(|(path, message)| Failure {
                path,
                kind: ErrorKind::Discovery,
                message,
                position: None,
            })
            .collect(),
    };
    let mut parser = Parser::default();
    for source in discovery.files {
        if Instant::now() >= deadline {
            run.errors.push(Failure::budget(
                source.path,
                "Incomplete report: run time limit reached",
            ));
            break;
        }
        let start = run.diagnostics.len();
        let result = check_file(
            &source,
            &context,
            &mut parser,
            &mut run.diagnostics,
            &mut remaining,
        );
        run.violation_count += run.diagnostics.len() - start;
        if let Some(options) = text {
            crate::reporter::diagnostics(&run.diagnostics, options)?;
            run.diagnostics.clear();
        }
        match result {
            Ok(()) => {
                run.checked += 1;
            }
            Err(error) => {
                if error.kind == ErrorKind::Budget {
                    run.errors.push(error);
                    break;
                }
                let cost = error.message.capacity()
                    + error.path.capacity()
                    + std::mem::size_of::<Failure>();
                if cost > remaining {
                    run.errors.push(Failure::budget(
                        source.path,
                        "Incomplete report: diagnostic limit reached",
                    ));
                    break;
                }
                remaining -= cost;
                run.errors.push(error);
            }
        }
    }
    run.errors
        .sort_by(|a, b| (&a.path, &a.kind, &a.message).cmp(&(&b.path, &b.kind, &b.message)));
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::Lines;

    #[test]
    fn columns_preserve_unicode_across_block_boundaries() {
        let first = format!("\u{feff}{}界", "a".repeat(252));
        let text = format!("{first}\r\nαβ\rx");
        let lines = Lines::new(&text);
        assert_eq!(lines.location(first.len()).column, 254);
        let x = lines.location(text.len() - 1);
        assert_eq!((x.line, x.column), (3, 1));
    }

    #[test]
    fn diagnostic_budget_charges_each_record_and_accepts_exact_capacity() {
        use super::*;
        let base = tempfile::tempdir().unwrap();
        let config = crate::config::resolve(base.path(), None, None, None)
            .ok()
            .unwrap();
        let text = "def before(): pass\nimport os\n";
        let lines = Lines::new(text);
        for scope in [None, Some("Container.Nested")] {
            for include_excerpts in [false, true] {
                let context = CheckContext {
                    cwd: base.path(),
                    config: &config,
                    cache: None,
                    deadline: Instant::now() + std::time::Duration::from_secs(60),
                    include_excerpts,
                };
                let record = || Diagnostic {
                    path: PathBuf::from("case.py"),
                    rule: "PSC002",
                    scope: scope.map(str::to_owned),
                    excerpt: None,
                    preceding: lines.declaration_at(
                        "public-functions",
                        Some("before".into()),
                        0..10,
                    ),
                    offending: lines.declaration_at("imports", Some("os".into()), 19..28),
                };
                let cost = std::mem::size_of::<Diagnostic>()
                    + "case.py".len()
                    + scope.map_or(0, str::len)
                    + "before".len()
                    + "os".len()
                    + "import os".len();
                for available in [cost - 1, cost, cost + 1, cost * 2] {
                    let mut remaining = available;
                    let mut records = Vec::new();
                    let result = append_records(
                        &context,
                        &mut records,
                        &mut remaining,
                        &lines,
                        [record(), record()],
                    );
                    assert_eq!(records.len(), (available / cost).min(2));
                    assert_eq!(remaining, available % cost);
                    assert_eq!(result.is_ok(), available >= 2 * cost);
                }
                let expired = CheckContext {
                    deadline: Instant::now(),
                    ..context
                };
                let mut unlimited = usize::MAX;
                assert!(
                    append_records(
                        &expired,
                        &mut Vec::new(),
                        &mut unlimited,
                        &lines,
                        [record()]
                    )
                    .is_err()
                );
            }
        }
    }
}

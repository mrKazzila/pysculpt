use crate::Span;
use ruff_python_ast::{
    ModModule, PySourceType, PythonVersion, Stmt,
    statement_visitor::{self, StatementVisitor},
};
use ruff_python_parser::{ParseOptions, Parsed};
use ruff_source_file::UniversalNewlines;
use ruff_text_size::TextRange;

#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Eq)]
pub enum ProcessingError {
    File(String),
    Limit(String),
    Syntax { message: String, range: Span },
}

impl std::fmt::Display for ProcessingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(message) | Self::Limit(message) | Self::Syntax { message, .. } => {
                f.write_str(message)
            }
        }
    }
}
impl std::error::Error for ProcessingError {}

pub(crate) fn span(range: TextRange) -> Span {
    range.start().to_usize()..range.end().to_usize()
}

// Python encoding cookies are recognized only in a comment on the first or second line.
fn encoding(line: &str) -> Option<&str> {
    let comment = line
        .trim_start_matches([' ', '\t', '\x0c'])
        .strip_prefix('#')?;
    comment.match_indices("coding").find_map(|(i, _)| {
        let value = comment[i + 6..]
            .strip_prefix([':', '='])?
            .trim_start_matches([' ', '\t']);
        let end = value
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || b"-_.".contains(b))
            .count();
        (end > 0).then(|| &value[..end])
    })
}

/// Maximum source size accepted by the library and CLI, in bytes.
pub const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;

const MAX_DEPTH: usize = 32;
const MAX_EXPRESSION_COST: usize = 256;
const MAX_TOTAL_TOKENS: usize = 65_536;

fn limit_at(source: &str, offset: usize, limit: &str) -> ProcessingError {
    let source = &source[..offset];
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut line = 1;
    let mut column = 1;
    for part in source.universal_newlines() {
        if part.as_full_str().len() == part.as_str().len() {
            column = part.as_str().chars().count() + 1;
        } else {
            line += 1;
        }
    }
    ProcessingError::Limit(format!(
        "Source exceeds {limit} at line {line}, column {column}"
    ))
}

fn check_complexity(
    source: &str,
    mut comment: impl FnMut(&str, Span, bool),
) -> Result<(), ProcessingError> {
    use ruff_python_ast::token::TokenKind::{self, *};
    use ruff_python_parser::{Mode, lexer::lex};

    #[derive(Clone, Copy)]
    struct Frame {
        closer: TokenKind,
        prefix: usize,
        largest_sibling: usize,
        lambda_headers: usize,
        comprehension: bool,
    }

    let mut remaining = MAX_TOTAL_TOKENS;
    let mut lexer = lex(source, Mode::Module);
    let mut indent = 0usize;
    let mut depth = 0usize;
    // Prefix includes the costs that must be paid even when a nested list is wide.
    let mut frames = [Frame {
        closer: Rpar,
        prefix: 0,
        largest_sibling: 0,
        lambda_headers: 0,
        comprehension: false,
    }; MAX_DEPTH];
    let mut prefix = 0;
    let mut cost = 0;
    let mut statement_tokens = 0;
    let mut uncertain = false;
    loop {
        let kind = lexer.next_token();
        let limit = |name: &str| limit_at(source, lexer.current_range().start().to_usize(), name);
        let expression_limit = || {
            limit(&format!(
                "the expression complexity limit of {MAX_EXPRESSION_COST} cost units"
            ))
        };
        let nesting_limit = || {
            limit(&format!(
                "the combined nesting and indentation limit of {MAX_DEPTH} levels"
            ))
        };
        match kind {
            EndOfFile => {
                if depth > 0 && statement_tokens > MAX_EXPRESSION_COST {
                    return Err(expression_limit());
                }
                return Ok(());
            }
            Comment => {
                // In valid Python, the first significant token starts the first statement.
                comment(
                    source,
                    span(lexer.current_range()),
                    remaining == MAX_TOTAL_TOKENS,
                );
                continue;
            }
            NonLogicalNewline => continue,
            Indent => indent += 1,
            Dedent => indent = indent.saturating_sub(1),
            Newline if depth == 0 => {
                cost = 0;
                statement_tokens = 0;
                uncertain = false;
            }
            Newline => uncertain = true,
            _ => {
                remaining = remaining.checked_sub(1).ok_or_else(|| {
                    limit(&format!(
                        "the total work limit of {MAX_TOTAL_TOKENS} significant tokens per file"
                    ))
                })?;
                statement_tokens += 1;
                match kind {
                    Lpar | Lbrace | Lsqb | FStringStart | TStringStart => {
                        if depth + indent >= MAX_DEPTH {
                            return Err(nesting_limit());
                        }
                        let closer = match kind {
                            Lpar => Rpar,
                            Lbrace => Rbrace,
                            Lsqb => Rsqb,
                            FStringStart => FStringEnd,
                            _ => TStringEnd,
                        };
                        prefix += cost + 1;
                        frames[depth] = Frame {
                            closer,
                            prefix,
                            largest_sibling: 0,
                            lambda_headers: 0,
                            comprehension: false,
                        };
                        depth += 1;
                        cost = 0;
                    }
                    Rpar | Rbrace | Rsqb | FStringEnd | TStringEnd if depth > 0 => {
                        depth -= 1;
                        let frame = frames[depth];
                        uncertain |= frame.closer != kind || frame.lambda_headers != 0;
                        prefix = if depth == 0 {
                            0
                        } else {
                            frames[depth - 1].prefix
                        };
                        cost = frame.prefix - prefix + cost.max(frame.largest_sibling) + 1;
                    }
                    Lambda if depth > 0 => {
                        frames[depth - 1].lambda_headers += 1;
                        cost += 1;
                    }
                    Colon if depth > 0 => {
                        let frame = &mut frames[depth - 1];
                        // Defaults can contain another lambda at this same delimiter depth.
                        frame.lambda_headers = frame.lambda_headers.saturating_sub(1);
                        cost += 1;
                    }
                    For if depth > 0 => {
                        // Commas within comprehension clauses can join targets in one expression.
                        frames[depth - 1].comprehension = true;
                        cost += 1;
                    }
                    Comma if depth > 0 => {
                        let frame = &mut frames[depth - 1];
                        cost += 1;
                        if prefix + cost > MAX_EXPRESSION_COST {
                            return Err(expression_limit());
                        }
                        if frame.lambda_headers == 0 && !frame.comprehension {
                            uncertain |= cost == 1;
                            frame.largest_sibling = frame.largest_sibling.max(cost);
                            cost = 0;
                        }
                    }
                    _ => {
                        uncertain |= matches!(
                            kind,
                            Unknown | Rpar | Rbrace | Rsqb | FStringEnd | TStringEnd
                        );
                        cost += 1;
                    }
                }
            }
        }
        if indent + depth > MAX_DEPTH {
            return Err(nesting_limit());
        }
        if prefix + cost > MAX_EXPRESSION_COST
            || (uncertain && statement_tokens > MAX_EXPRESSION_COST)
        {
            return Err(expression_limit());
        }
    }
}

// Binding and classification walks intentionally skip some statement bodies.
// Syntax validation must cover them too, without inspecting expressions or
// introducing unrelated compiler-only semantic checks.
#[derive(Default)]
struct LazyFutureImport(Option<TextRange>);

impl<'a> StatementVisitor<'a> for LazyFutureImport {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if self.0.is_some() {
            return;
        }
        if let Stmt::ImportFrom(import) = stmt
            && import.is_lazy
            && import.is_future_import(PythonVersion::latest())
        {
            self.0 = Some(import.range);
        } else {
            statement_visitor::walk_stmt(self, stmt);
        }
    }
}

pub(crate) fn parse(
    bytes: &[u8],
    comment: impl FnMut(&str, Span, bool),
) -> Result<Parsed<ModModule>, ProcessingError> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(ProcessingError::Limit(
            "Source exceeds the 8 MiB parser size limit".into(),
        ));
    }
    let source = std::str::from_utf8(bytes).map_err(|e| ProcessingError::File(e.to_string()))?;
    let mut lines = source
        .strip_prefix('\u{feff}')
        .unwrap_or(source)
        .universal_newlines()
        .map(|line| line.as_str());
    let first = lines.next().unwrap_or_default();
    let cookie = encoding(first).or_else(|| {
        let first = first.trim_start_matches([' ', '\t', '\x0c']);
        if first.is_empty() || first.starts_with('#') {
            lines.next().and_then(encoding)
        } else {
            None
        }
    });
    if let Some(name) = cookie
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "utf8" | "utf-8" | "utf_8"
        )
    {
        return Err(ProcessingError::File(format!(
            "Unsupported source encoding: {name}"
        )));
    }
    check_complexity(source, comment)?;
    let options =
        ParseOptions::from(PySourceType::Python).with_target_version(PythonVersion::latest());
    let parsed =
        ruff_python_parser::parse(source, options).map_err(|e| ProcessingError::Syntax {
            range: span(e.location),
            message: e.error.to_string(),
        })?;
    if let Some(e) = parsed.unsupported_syntax_errors().first() {
        return Err(ProcessingError::Syntax {
            range: span(e.range),
            message: e.to_string(),
        });
    }
    let parsed = parsed.try_into_module().expect("module parse mode");
    let mut lazy_future = LazyFutureImport::default();
    lazy_future.visit_body(parsed.suite());
    if let Some(range) = lazy_future.0 {
        return Err(ProcessingError::Syntax {
            message: "lazy from __future__ import is not allowed".into(),
            range: span(range),
        });
    }
    Ok(parsed)
}

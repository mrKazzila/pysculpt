use crate::Span;
use ruff_python_ast::{ModModule, PySourceType, PythonVersion};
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

fn check_complexity(source: &str) -> Result<(), ProcessingError> {
    use ruff_python_ast::token::TokenKind::*;
    use ruff_python_parser::{Mode, lexer::lex};

    const DEPTH: usize = 32;
    const COST: usize = 256;
    const TOTAL_TOKENS: usize = 65_536;
    let mut remaining = TOTAL_TOKENS;
    let limit = || ProcessingError::Limit("Source exceeds the parser complexity limit".into());
    let mut lexer = lex(source, Mode::Module);
    let mut indent = 0usize;
    let mut depth = 0usize;
    // Each frame holds its expected closer, the external prefix, and the most
    // expensive completed sibling. Prefix is cumulative across active frames.
    let mut frames = [(Rpar, 0usize, 0usize); DEPTH];
    let mut prefix = 0;
    let mut cost = 0;
    let mut raw = 0;
    let mut conservative = false;
    loop {
        let kind = lexer.next_token();
        match kind {
            EndOfFile => {
                if depth > 0 && raw > COST {
                    return Err(limit());
                }
                return Ok(());
            }
            Comment | NonLogicalNewline => continue,
            Indent => indent += 1,
            Dedent => indent = indent.saturating_sub(1),
            Newline if depth == 0 => {
                cost = 0;
                raw = 0;
                conservative = false;
            }
            Newline => conservative = true,
            _ => {
                remaining = remaining.checked_sub(1).ok_or_else(|| {
                    ProcessingError::Limit(format!(
                        "Source exceeds the total work limit of {TOTAL_TOKENS} significant tokens per file; split the module"
                    ))
                })?;
                raw += 1;
                conservative |= matches!(
                    kind,
                    Unknown
                        | Lambda
                        | For
                        | FStringStart
                        | TStringStart
                        | From
                        | Import
                        | With
                        | Del
                        | Match
                        | Case
                );
                match kind {
                    Lpar | Lbrace | Lsqb | FStringStart | TStringStart => {
                        if depth + indent >= DEPTH {
                            return Err(limit());
                        }
                        let close = match kind {
                            Lpar => Rpar,
                            Lbrace => Rbrace,
                            Lsqb => Rsqb,
                            FStringStart => FStringEnd,
                            _ => TStringEnd,
                        };
                        prefix += cost + 1;
                        frames[depth] = (close, prefix, 0);
                        depth += 1;
                        cost = 0;
                    }
                    Rpar | Rbrace | Rsqb | FStringEnd | TStringEnd if depth > 0 => {
                        depth -= 1;
                        let (close, outer, largest) = frames[depth];
                        conservative |= close != kind;
                        prefix = if depth == 0 { 0 } else { frames[depth - 1].1 };
                        cost = outer - prefix + cost.max(largest) + 1;
                    }
                    Comma if depth > 0 => {
                        conservative |= cost == 0;
                        if prefix + cost + 1 > COST {
                            return Err(limit());
                        }
                        let largest = &mut frames[depth - 1].2;
                        *largest = (*largest).max(cost + 1);
                        cost = 0;
                    }
                    _ => {
                        conservative |=
                            matches!(kind, Rpar | Rbrace | Rsqb | FStringEnd | TStringEnd);
                        cost += 1;
                    }
                }
            }
        }
        if indent + depth > DEPTH || prefix + cost > COST || (conservative && raw > COST) {
            return Err(limit());
        }
    }
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Parsed<ModModule>, ProcessingError> {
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
    check_complexity(source)?;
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
    Ok(parsed.try_into_module().expect("module parse mode"))
}

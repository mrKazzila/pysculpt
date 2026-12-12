use crate::Span;
use ruff_python_ast::{ModModule, PySourceType, PythonVersion};
use ruff_python_parser::{ParseOptions, Parsed};
use ruff_source_file::UniversalNewlines;
use ruff_text_size::TextRange;

#[derive(Debug, PartialEq, Eq)]
pub enum ProcessingError {
    File(String),
    Syntax { message: String, range: Span },
}

impl std::fmt::Display for ProcessingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(message) | Self::Syntax { message, .. } => f.write_str(message),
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

pub(crate) fn parse(bytes: &[u8]) -> Result<Parsed<ModModule>, ProcessingError> {
    if bytes.len() >= u32::MAX as usize {
        return Err(ProcessingError::File(
            "Source exceeds the parser size limit".into(),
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

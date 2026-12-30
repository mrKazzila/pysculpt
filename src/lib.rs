//! Read-only structural classification and order checking for Python modules.
mod bindings;
mod classify;
mod model;
mod order;
mod parser;
mod recognition;
pub use model::*;
pub use order::*;
pub use parser::{MAX_SOURCE_BYTES, ProcessingError};

/// Parse and classify a complete file. Use the path or another stable identifier as the module name.
///
/// Analysis runs in the caller’s process. Source and complexity limits apply, but
/// integrations requiring memory or time limits must enforce them externally.
pub fn analyze(module_name: &str, source: &[u8]) -> Result<Scope<ModuleCategory>, ProcessingError> {
    analyze_with_comments(module_name, source, |_, _, _| {})
}

/// Internal parser-worker bridge. Reports comment tokens with their original byte
/// span and whether they appear before the first Python statement.
#[doc(hidden)]
pub fn analyze_with_comments(
    module_name: &str,
    source: &[u8],
    comment: impl FnMut(&str, Span, bool),
) -> Result<Scope<ModuleCategory>, ProcessingError> {
    let parsed = parser::parse(source, comment)?;
    Ok(classify::module(module_name, source.len(), &parsed))
}
